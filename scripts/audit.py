#!/usr/bin/env python3
"""Run `cargo audit` and `cargo deny` on Cargo.lock and apply this repo's advisory & supply-chain policy.

    python3 scripts/audit.py            # needs cargo-audit (and optionally cargo-deny) on PATH

CI runs exactly this command (.github/workflows/audit.yml), and so can
anyone locally. The policy is described in SECURITY.md, under
"Dependency advisories", and in `deny.toml` (#236). In short:

* Every crate in Cargo.lock gets one of three scopes:
    runtime  compiled into a deployed contract wasm: reached from a
             workspace contract over normal (non-dev) dependency edges,
             not counting proc-macros, for wasm32-unknown-unknown.
    build    runs on the build host: proc-macros and build-dependencies
             of the above. A proc-macro generates contract code, so this
             scope gets the same severity as runtime.
    dev      only compiled for tests, e.g. proptest and soroban-sdk's
             `testutils` graph.
* Vulnerabilities in runtime or build crates fail the job. Vulnerabilities
  in dev-only crates are reported as warnings and don't fail it.
* Informational advisories (unmaintained / unsound / yanked) are reported
  as warnings in every scope.
* Findings accepted in audit.toml are reported but don't fail the job,
  until the entry's `expires` date. After that, the entry itself fails
  the job.
* `deny.toml` enforces our MIT-compatible license allow-list, crates.io-only
  source policy, yanked-crate ban, and wildcard-version ban across the
  workspace (including `backstop`, `bounty`, `grants`, and `treasury`).

Exit codes: 0 = policy satisfied, 1 = policy violation (unaccepted
advisory, expired or malformed acceptance, or deny.toml violation), 2 =
tooling failure (cargo audit or cargo tree could not run or gave
unparsable output). The workflow uses the difference between 1 and 2 so
that an infrastructure flake doesn't look like an advisory.
"""

import datetime
import json
import os
import shutil
import subprocess
import sys
import tomllib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
POLICY_FILE = os.path.join(ROOT, "audit.toml")
DENY_FILE = os.path.join(ROOT, "deny.toml")
CARGO_TOML = os.path.join(ROOT, "Cargo.toml")
WASM_TARGET = "wasm32-unknown-unknown"
FAILING_SCOPES = ("runtime", "build")
REQUIRED_FIELDS = ("id", "crate", "justification", "expires")
MAX_ACCEPTANCE_DAYS = 90
GOVERNANCE_CRATES = ("backstop", "bounty", "grants", "treasury")


class ToolingError(Exception):
    pass


def gh(level, msg):
    """Print a GitHub Actions annotation (shown as plain text elsewhere)."""
    print(f"::{level}::{msg}" if os.environ.get("GITHUB_ACTIONS") else f"{level.upper()}: {msg}")


def run(cmd):
    try:
        res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True)
    except FileNotFoundError as e:
        raise ToolingError(f"`{cmd[0]}` not found: {e}") from e
    return res


def cargo_tree_set(*args):
    cmd = ["cargo", "tree", "--workspace", "--locked", "--prefix", "none", "-f", "{p}", *args]
    res = run(cmd)
    if res.returncode != 0:
        raise ToolingError(f"`{' '.join(cmd)}` failed:\n{res.stderr}")
    pkgs = set()
    for line in res.stdout.splitlines():
        # "name vX.Y.Z (path or annotations)" -> (name, X.Y.Z)
        parts = line.split()
        if len(parts) >= 2 and parts[1].startswith("v"):
            pkgs.add((parts[0], parts[1][1:]))
    return pkgs


def classify():
    runtime = cargo_tree_set("-e", "normal,no-proc-macro", "--target", WASM_TARGET)
    host = cargo_tree_set("-e", "normal,build", "--target", "all")
    if not runtime:
        raise ToolingError("cargo tree returned an empty runtime dependency set")

    def scope(name, version):
        if (name, version) in runtime:
            return "runtime"
        if (name, version) in host:
            return "build"
        return "dev"

    return scope


def load_policy(today):
    """Return (active acceptances by id, list of policy errors)."""
    with open(POLICY_FILE, "rb") as f:
        data = tomllib.load(f)
    errors, active = [], {}
    for i, entry in enumerate(data.get("accepted", [])):
        missing = [k for k in REQUIRED_FIELDS if not entry.get(k)]
        if missing:
            errors.append(f"audit.toml entry #{i + 1} is missing {', '.join(missing)}")
            continue
        expires = entry["expires"]
        if not isinstance(expires, datetime.date) or isinstance(expires, datetime.datetime):
            errors.append(f"audit.toml {entry['id']}: `expires` must be a bare TOML date like 2026-12-31")
            continue
        if expires < today:
            errors.append(
                f"audit.toml {entry['id']} ({entry['crate']}) expired on {expires}. "
                "Re-triage it: fix, or renew with a fresh justification and date."
            )
            continue
        if expires > today + datetime.timedelta(days=MAX_ACCEPTANCE_DAYS):
            errors.append(
                f"audit.toml {entry['id']}: expires {expires} is more than "
                f"{MAX_ACCEPTANCE_DAYS} days out; pick an earlier date"
            )
            continue
        active[entry["id"]] = entry
    return active, errors


def validate_deny_policy():
    """Validate `deny.toml` policy structure, workspace crate coverage, and run `cargo deny` if installed."""
    errors = []
    if not os.path.exists(DENY_FILE):
        return ["deny.toml is missing"]
    try:
        with open(DENY_FILE, "rb") as f:
            deny = tomllib.load(f)
        with open(CARGO_TOML, "rb") as f:
            ws = tomllib.load(f)
    except (OSError, tomllib.TOMLDecodeError) as e:
        return [f"cannot read deny.toml or Cargo.toml: {e}"]

    members = set(ws.get("workspace", {}).get("members", []))
    excludes = set(ws.get("workspace", {}).get("exclude", []))
    for crate in GOVERNANCE_CRATES:
        if crate not in members or crate in excludes:
            errors.append(f"governance-adjacent crate `{crate}` must be an active member of [workspace].members")

    if deny.get("advisories", {}).get("yanked") != "deny":
        errors.append("deny.toml [advisories].yanked must be 'deny'")
    if deny.get("bans", {}).get("wildcards") != "deny":
        errors.append("deny.toml [bans].wildcards must be 'deny'")
    sources = deny.get("sources", {})
    if sources.get("unknown-registry") != "deny" or sources.get("unknown-git") != "deny":
        errors.append("deny.toml [sources] must deny unknown-registry and unknown-git")

    if shutil.which("cargo-deny") is not None:
        res = run(["cargo", "deny", "--workspace", "check", "advisories", "licenses", "bans", "sources"])
        if res.returncode != 0:
            errors.append(f"`cargo deny --workspace check` failed:\n{res.stderr or res.stdout}")
    return errors


def cargo_audit():
    if shutil.which("cargo-audit") is None:
        raise ToolingError("`cargo-audit` is not installed (run `cargo install cargo-audit --locked`); nothing was audited")
    res = run(["cargo", "audit", "--json"])
    # cargo audit exits 1 both when it finds vulnerabilities and when it
    # breaks (e.g. the advisory DB fetch failed). A parsable report with
    # the expected keys is how we tell the two apart.
    try:
        report = json.loads(res.stdout)
        report["vulnerabilities"]["list"]
        report["warnings"]
    except (json.JSONDecodeError, KeyError, TypeError) as e:
        raise ToolingError(f"cargo audit produced no usable report ({e}):\n{res.stderr}") from e
    return report


def findings(report, scope):
    out = []
    for v in report["vulnerabilities"]["list"]:
        out.append(("vulnerability", v["advisory"], v["package"]))
    for kind, items in report["warnings"].items():
        for w in items:
            out.append((w.get("kind", kind), w.get("advisory"), w["package"]))
    rows = []
    for kind, adv, pkg in out:
        rows.append(
            {
                "kind": kind,
                # Yanked crates have no advisory, so there's nothing to link.
                "id": adv["id"] if adv else "(no advisory)",
                "title": adv["title"] if adv else f"{pkg['name']} {pkg['version']} is {kind}",
                "url": f"https://rustsec.org/advisories/{adv['id']}" if adv else "",
                "crate": pkg["name"],
                "version": pkg["version"],
                "scope": scope(pkg["name"], pkg["version"]),
            }
        )
    return rows


def main():
    today = datetime.datetime.now(datetime.timezone.utc).date()
    try:
        active, policy_errors = load_policy(today)
    except (OSError, tomllib.TOMLDecodeError) as e:
        gh("error", f"cannot read audit.toml: {e}")
        return 1
    policy_errors.extend(validate_deny_policy())
    try:
        scope = classify()
        report = cargo_audit()
    except ToolingError as e:
        gh("error", f"tooling failure, advisory status unknown: {e}")
        return 2

    rows = findings(report, scope)
    matched = set()
    fail = bool(policy_errors)
    for msg in policy_errors:
        gh("error", msg)

    for r in rows:
        acc = active.get(r["id"])
        label = f"{r['id']} in {r['crate']} {r['version']} [{r['scope']}]: {r['title']}"
        if acc:
            matched.add(r["id"])
            r["status"] = f"accepted until {acc['expires']}"
            gh("notice", f"{label} (accepted until {acc['expires']}: {acc['justification']})")
        elif r["kind"] == "vulnerability" and r["scope"] in FAILING_SCOPES:
            r["status"] = "FAIL"
            fail = True
            gh("error", label)
        else:
            r["status"] = "warning"
            gh("warning", label)

    for acc_id in sorted(set(active) - matched):
        gh("warning", f"audit.toml {acc_id} no longer matches any finding; remove it")

    write_summary(report, rows, policy_errors, sorted(set(active) - matched), today)
    if fail:
        return 1
    db = report.get("database") or {}
    lock = report.get("lockfile") or {}
    count = lock.get("dependency-count", "?")
    source = db.get("source") or db.get("url") or "RustSec advisory database"
    updated = db.get("last-updated", "unknown")
    print(
        f"AUDIT OK: checked {count} packages using advisory database "
        f"{source} (updated {updated})"
    )
    return 0


def write_summary(report, rows, policy_errors, stale, today):
    db = report.get("database", {})
    lock = report.get("lockfile", {})
    lines = [
        "### Dependency advisories (cargo audit)",
        "",
        f"{lock.get('dependency-count', '?')} crates in Cargo.lock · "
        f"{db.get('advisory-count', '?')} advisories in the RustSec DB "
        f"(updated {db.get('last-updated', '?')}) · run on {today}",
        "",
    ]
    total_findings = 0
    for title, sc in (
        ("Runtime: compiled into the deployed wasm", "runtime"),
        ("Build-time: proc-macros / build scripts", "build"),
        ("Dev-only: tests, never deployed", "dev"),
    ):
        mine = [r for r in rows if r["scope"] == sc]
        lines.append(f"#### {title}")
        if not mine:
            lines += ["", "No findings.", ""]
            continue
        total_findings += len(mine)
        lines += ["", "| Advisory | Crate | Kind | Status |", "|---|---|---|---|"]
        for r in mine:
            link = f"[{r['id']}]({r['url']})" if r["url"] else r["id"]
            lines.append(f"| {link} {r['title']} | `{r['crate']} {r['version']}` | {r['kind']} | {r['status']} |")
        lines.append("")
    if policy_errors or stale:
        lines.append("#### audit.toml")
        lines += [f"- X {m}" for m in policy_errors]
        lines += [f"- WARN `{s}` is stale (matches nothing)" for s in stale]
        total_findings += len(policy_errors) + len(stale)
        lines.append("")
    lines.append(f"Total findings: {total_findings}")

    text = "\n".join(lines)
    # Sanity check: the summary line must be present.
    assert "Total findings:" in text, (
        "audit.py write_summary: summary line missing from report (this is a bug)"
    )
    print(text)
    path = os.environ.get("GITHUB_STEP_SUMMARY")
    if path:
        with open(path, "a") as f:
            f.write(text + "\n")


if __name__ == "__main__":
    if len(sys.argv) == 2 and sys.argv[1] == "--self-test":
        sys.exit(_self_test_audit())
    sys.exit(main())
# Inline self-check (issue #769): verify that write_summary always emits a
# summary line.  Run with:  python3 scripts/audit.py --self-test
# ---------------------------------------------------------------------------

def _self_test_audit() -> int:
    import io
    import contextlib

    # Minimal synthetic report with one dev finding.
    fake_report = {
        "database": {"advisory-count": 1, "last-updated": "2024-01-01", "source": "test"},
        "lockfile": {"dependency-count": 5},
        "vulnerabilities": {"list": []},
        "warnings": {
            "unmaintained": [
                {
                    "kind": "unmaintained",
                    "advisory": {
                        "id": "RUSTSEC-0000-0001",
                        "title": "Test advisory",
                        "url": "https://rustsec.org/advisories/RUSTSEC-0000-0001",
                    },
                    "package": {"name": "test-crate", "version": "1.0.0"},
                }
            ]
        },
    }

    def fake_scope(name, version):
        return "dev"

    rows = findings(fake_report, fake_scope)
    for r in rows:
        r["status"] = "warning"

    buf = io.StringIO()
    with contextlib.redirect_stdout(buf):
        write_summary(fake_report, rows, [], [], datetime.date(2024, 1, 1))
    output = buf.getvalue()

    assert "Total findings:" in output, (
        f"audit.py self-test FAILED: summary line not found in output.\nOutput was:\n{output}"
    )
    assert "#### Runtime:" in output or "#### Runtime" in output or "Runtime: compiled" in output, (
        f"audit.py self-test FAILED: scope heading not found in output.\nOutput was:\n{output}"
    )
    print("audit.py self-test PASSED: summary line and section headings present.")
    return 0
