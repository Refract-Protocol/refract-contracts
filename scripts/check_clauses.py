#!/usr/bin/env python3
"""Check that every SPEC.md clause maps to a test that exists.

Reads tests/conformance/clauses.toml, which lists, for each clause id, the
tests that check it. Exits non-zero when a clause has no test, or when a
listed test is not defined (as `fn <name>(`) in the named file. Also fails
when a clause id in the mapping does not appear in SPEC.md.

Usage: python3 scripts/check_clauses.py
"""

import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MAPPING = ROOT / "tests" / "conformance" / "clauses.toml"
SPEC = ROOT / "SPEC.md"


def _load_clauses_with_lines(path: Path) -> tuple[list[dict], dict[str, int]]:
    """Return (clauses list, mapping of clause id -> 1-based line number in the TOML file)."""
    with path.open("rb") as handle:
        clauses = tomllib.load(handle).get("clause", [])

    # Walk the raw text to find the 1-based line number for each [[clause]] entry
    # so that failure messages can reference where in the file the clause is defined.
    id_lines: dict[str, int] = {}
    text_lines = path.read_text(encoding="utf-8").splitlines()
    current_id: str | None = None
    current_start: int = 0
    for lineno, line in enumerate(text_lines, start=1):
        stripped = line.strip()
        if stripped == "[[clause]]":
            current_id = None
            current_start = lineno
        elif current_id is None:
            m = re.match(r'^id\s*=\s*"([^"]+)"', stripped)
            if m:
                current_id = m.group(1)
                id_lines[current_id] = current_start if current_start else lineno

    return clauses, id_lines


def main() -> int:
    clauses, id_lines = _load_clauses_with_lines(MAPPING)
    spec_text = SPEC.read_text(encoding="utf-8")
    mapping_rel = MAPPING.relative_to(ROOT)

    errors: list[str] = []
    for clause in clauses:
        clause_id = clause.get("id", "<missing id>")
        line = id_lines.get(clause_id, 0)
        location = f"{mapping_rel}:{line}: " if line else ""
        tests = clause.get("tests", [])
        if not tests:
            errors.append(f"{location}{clause_id}: no tests mapped")
        if f"### {clause_id} " not in spec_text:
            errors.append(f"{location}{clause_id}: not found as a heading in SPEC.md")
        for test in tests:
            source = ROOT / test["file"]
            if not source.is_file():
                errors.append(f"{location}{clause_id}: file {test['file']} does not exist")
                continue
            pattern = rf"\bfn\s+{re.escape(test['name'])}\s*\("
            if not re.search(pattern, source.read_text(encoding="utf-8")):
                errors.append(
                    f"{location}{clause_id}: test {test['name']} not found in {test['file']}"
                )

    if errors:
        print(f"Clause conformance check failed: {len(errors)} problem(s) found")
        for error in errors:
            print(f"  - {error}")
        return 1
    # A bare "all mapped" cannot be told apart from a run that matched nothing,
    # so say how many clauses were read and which document they came from.
    print(
        f"Checked {len(clauses)} clauses from {SPEC.relative_to(ROOT)} "
        f"(mapping {mapping_rel}): all mapped to existing tests."
    )
    return 0


# ---------------------------------------------------------------------------
# Inline self-check (issue #767): verify that failure output includes the
# file path and a 1-based line number.  Run with:  python3 scripts/check_clauses.py --self-test
# ---------------------------------------------------------------------------

def _self_test() -> int:
    import io
    import tempfile
    import contextlib

    # Build a minimal TOML mapping with one clause that has no tests.
    toml_text = '[clause]\n[[clause]]\nid = "CL-SELFTEST-1"\ntests = []\n'

    with tempfile.TemporaryDirectory() as tmp:
        mapping_path = Path(tmp) / "clauses.toml"
        mapping_path.write_text(toml_text, encoding="utf-8")

        # Patch the global ROOT / MAPPING / SPEC just for this call.
        import types
        fake_spec = Path(tmp) / "SPEC.md"
        fake_spec.write_text("# No headings here\n", encoding="utf-8")

        # Monkeypatch globals temporarily.
        orig_mapping = globals()["MAPPING"]
        orig_spec = globals()["SPEC"]
        orig_root = globals()["ROOT"]
        globals()["MAPPING"] = mapping_path
        globals()["SPEC"] = fake_spec
        globals()["ROOT"] = Path(tmp)
        try:
            buf = io.StringIO()
            with contextlib.redirect_stdout(buf):
                rc = main()
            output = buf.getvalue()
        finally:
            globals()["MAPPING"] = orig_mapping
            globals()["SPEC"] = orig_spec
            globals()["ROOT"] = orig_root

    # The output must mention the mapping file path and a line number (digit:digit pattern).
    mapping_name = str(mapping_path)
    assert rc != 0, "self-test: expected non-zero exit for a clause with no tests"
    assert "clauses.toml:" in output, (
        f"self-test FAILED: file path not found in output.\nOutput was:\n{output}"
    )
    assert re.search(r"clauses\.toml:\d+:", output), (
        f"self-test FAILED: 1-based line number not found in output.\nOutput was:\n{output}"
    )
    print("check_clauses.py self-test PASSED: file path and line number present in failure output.")
    return 0


if __name__ == "__main__":
    if len(sys.argv) == 2 and sys.argv[1] == "--self-test":
        sys.exit(_self_test())
    sys.exit(main())
