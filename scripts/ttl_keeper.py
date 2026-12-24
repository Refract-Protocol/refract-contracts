#!/usr/bin/env python3
"""Query contract TTLs over Stellar RPC and invoke configured bump commands."""

import argparse
import base64
import json
import re
import struct
import subprocess
import sys
import time
import tomllib
import urllib.error
import urllib.request
from pathlib import Path


DEFAULT_CONFIG = Path(__file__).with_name("ttl_keeper.toml")


class RPCUnreachableError(Exception):
    """Raised when the RPC endpoint cannot be contacted."""


def rpc_call(rpc_url, method, params):
    payload = json.dumps(
        {"jsonrpc": "2.0", "id": 1, "method": method, "params": params}
    ).encode()
    request = urllib.request.Request(
        rpc_url,
        data=payload,
        headers={"Content-Type": "application/json"},
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            result = json.load(response)
    except (urllib.error.URLError, OSError) as exc:
        raise RPCUnreachableError(
            f"RPC endpoint unreachable: {rpc_url} ({exc})"
        ) from exc
    if "error" in result:
        raise RuntimeError(f"{method}: {result['error']}")
    return result["result"]


def ttl_from_entry(entry):
    if entry is None:
        return 0
    if "liveUntilLedgerSeq" in entry:
        return int(entry["liveUntilLedgerSeq"])
    xdr = base64.b64decode(entry["xdr"], validate=True)
    if len(xdr) < 44 or struct.unpack_from(">I", xdr, 4)[0] != 9:
        raise ValueError("RPC entry is not a TTL ledger entry")
    return struct.unpack_from(">I", xdr, 40)[0]


def query_contract_ttl(rpc_url, contract, ledger=None):
    keys = contract.get("ttl_keys", [])
    if not contract.get("id") or not keys:
        return {
            "contract": contract["name"],
            "configured": False,
            "remaining_ttl": None,
        }

    if ledger is None:
        ledger = int(rpc_call(rpc_url, "getLatestLedger", {})["sequence"])
    result = rpc_call(rpc_url, "getLedgerEntries", {"keys": keys})
    entries = result.get("entries", [])
    if len(entries) != len(keys):
        raise ValueError(f"{contract['name']}: unexpected RPC entry count")
    remaining = [max(ttl_from_entry(entry) - ledger, 0) for entry in entries]
    return {
        "contract": contract["name"],
        "configured": True,
        "ledger": ledger,
        "remaining_ttl": min(remaining, default=0),
        "entries": remaining,
    }


def parse_bump_response(proc):
    """Extract ``(tx_hash, success, reason)`` from a bump CLI invocation.

    The Stellar CLI may emit a JSON object, a bare hash, or only a human
    message. Prefer explicit JSON fields, then fall back to scanning the
    output, and treat a non-zero exit status as a failure even when the
    output happens to contain a hash.
    """
    stdout = (proc.stdout or "").strip()
    stderr = (proc.stderr or "").strip()
    tx_hash = None
    success = proc.returncode == 0
    reason = None

    candidates = [stdout, *reversed(stdout.splitlines())]
    for candidate in candidates:
        if not candidate:
            continue
        try:
            data = json.loads(candidate)
        except (json.JSONDecodeError, TypeError):
            continue
        if not isinstance(data, dict):
            continue
        tx_hash = (
            data.get("tx_hash")
            or data.get("transaction_hash")
            or data.get("hash")
            or data.get("id")
        )
        if "status" in data:
            ok = str(data["status"]).lower() in ("success", "ok", "completed", "confirmed")
            success = success and ok
            if not ok:
                reason = data.get("reason") or data.get("error") or data["status"]
        elif "success" in data:
            success = success and bool(data["success"])
            if not data["success"]:
                reason = data.get("reason") or data.get("error") or "bump reported failure"
        elif "error" in data:
            success = False
            reason = data["error"]
        break

    if tx_hash is None:
        match = re.search(r"(?:tx_?hash|hash)\s*[:=]\s*([A-Za-z0-9]{32,})", stdout, re.I)
        if match:
            tx_hash = match.group(1)

    if not success and reason is None:
        reason = stderr or stdout or f"exit status {proc.returncode}"
    return str(tx_hash or "-"), success, None if reason is None else str(reason)


def log_bump_result(key, tx_hash, status, reason=None):
    """Emit one machine-readable line per bump attempt on stderr."""
    level = "info" if status in ("success", "dry_run") else "error"
    line = f"level={level} key={key} tx_hash={tx_hash or '-'} status={status}"
    if reason is not None:
        line += f" reason={json.dumps(str(reason))}"
    print(line, file=sys.stderr, flush=True)


def log_bump_warning(key, attempt, max_retries, reason):
    """Emit a warning line for a failed bump attempt that will be retried."""
    line = (
        f"level=warning key={key} attempt={attempt}/{max_retries} "
        f"status=retry reason={json.dumps(str(reason))}"
    )
    print(line, file=sys.stderr, flush=True)


def invoke_bump(keeper, contract, extend_to):
    template = contract.get("bump_command", [])
    if not template:
        raise ValueError(f"{contract['name']}: bump_command is not configured")
    values = {
        "{stellar_cli}": keeper["stellar_cli"],
        "{contract_id}": contract["id"],
        "{source_account}": keeper["source_account"],
        "{network}": keeper["network"],
        "{extend_to}": str(extend_to),
    }
    command = []
    for part in template:
        for key, value in values.items():
            part = part.replace(key, value)
        command.append(part)
    proc = subprocess.run(command, capture_output=True, text=True, timeout=120)
    return parse_bump_response(proc)


def load_snapshot(path):
    """Load the ledger snapshot once and return ``(entries, mtime)``.

    The snapshot is a JSON mapping of contract name to a list of TTL entries
    (or a list of ``{"contract": ..., "entries": [...]}`` records). The
    returned ``mtime`` is used to detect changes between ticks so the keeper
    can reload incrementally instead of re-parsing on every tick.
    """
    if path is None:
        return {}, None
    try:
        stat = path.stat()
    except FileNotFoundError:
        return {}, None
    with path.open("rb") as snapshot_file:
        data = json.load(snapshot_file)
    entries = {}
    if isinstance(data, dict):
        for name, value in data.items():
            if isinstance(value, dict) and "entries" in value:
                entries[name] = list(value["entries"])
            elif isinstance(value, list):
                entries[name] = list(value)
    elif isinstance(data, list):
        for record in data:
            if isinstance(record, dict) and "contract" in record:
                entries[record["contract"]] = list(record.get("entries", []))
    return entries, stat.st_mtime


def refresh_snapshot(path, entries, mtime):
    """Reload the snapshot only when the file's mtime has changed."""
    if path is None:
        return entries, mtime
    try:
        current = path.stat().st_mtime
    except FileNotFoundError:
        return entries, mtime
    if mtime is None or current != mtime:
        return load_snapshot(path)
    return entries, mtime


def main(argv):
    parser = argparse.ArgumentParser(description="Refract contract TTL keeper")
    parser.add_argument("action", choices=("status", "bump"))
    parser.add_argument("--config", type=Path, default=DEFAULT_CONFIG)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)

    try:
        with args.config.open("rb") as config_file:
            config = tomllib.load(config_file)
        keeper = config["keeper"]
        threshold = int(keeper["threshold"])
        extend_to = int(keeper["extend_to"])
        rpc_url = keeper["rpc_url"]
        snapshot_path = keeper.get("snapshot_path")
        if snapshot_path is not None:
            snapshot_path = Path(snapshot_path)
        snapshot_entries, snapshot_mtime = load_snapshot(snapshot_path)
        max_retries = int(keeper.get("max_retries", 3))
        backoff_seconds = float(keeper.get("backoff_seconds", 5))
        report = []
        failed = False
        first_tick = True
        retry_state = {}
        skipped = set()
        for contract in config.get("contracts", []):
            name = contract["name"]
            if name in skipped:
                report.append(
                    {
                        "contract": name,
                        "configured": True,
                        "remaining_ttl": None,
                        "needs_bump": False,
                        "action": "skipped",
                        "status": "skipped",
                    }
                )
                continue
            try:
                snapshot_entries, snapshot_mtime = refresh_snapshot(
                    snapshot_path, snapshot_entries, snapshot_mtime
                )
                result = query_contract_ttl(rpc_url, contract)
                first_tick = False
                needs_bump = (
                    result["configured"]
                    and result["remaining_ttl"] < threshold
                )
                result["needs_bump"] = needs_bump
                result["action"] = "noop"
                if needs_bump and args.action == "bump":
                    if args.dry_run:
                        result["would_extend"] = keys_below_threshold(
                            contract, result, threshold
                        )
                        result["action"] = "dry_run_bump"
                        result["status"] = "dry_run"
                        log_bump_result(name, "-", "dry_run")
                    else:
                        attempts = retry_state.get(name, 0)
                        tx_hash, success, reason = invoke_bump(
                            keeper, contract, extend_to
                        )
                        if success:
                            retry_state.pop(name, None)
                            result["status"] = "success"
                            result["tx_hash"] = tx_hash
                            result["action"] = "bumped"
                            log_bump_result(name, tx_hash, "success", reason)
                        else:
                            attempts += 1
                            retry_state[name] = attempts
                            result["status"] = "failure"
                            result["tx_hash"] = tx_hash
                            result["action"] = "failed"
                            log_bump_result(name, tx_hash, "failure", reason)
                            if attempts >= max_retries:
                                skipped.add(name)
                                result["action"] = "skipped"
                                result["status"] = "skipped"
                                print(
                                    f"level=warning key={name} status=skipped "
                                    f"reason={json.dumps('retry cap reached')}",
                                    file=sys.stderr,
                                    flush=True,
                                )
                            else:
                                log_bump_warning(
                                    name, attempts, max_retries, reason
                                )
                                if backoff_seconds > 0:
                                    time.sleep(backoff_seconds * attempts)
                            failed = True
                report.append(result)
            except RPCUnreachableError as error:
                if first_tick:
                    print(str(error), file=sys.stderr)
                    return 1
                tick = len(report) + 1
                print(
                    f"tick {tick}: RPC unreachable ({rpc_url}): {error}"
                )
                failed = True
report.append(
                    {
                        "contract": contract["name"],
                        "configured": bool(contract.get("id")),
                        "remaining_ttl": None,
                        "needs_bump": False,
                        "action": "rpc_unreachable",
                        "status": "failure",
                    }
                )
        print(json.dumps(report, indent=2))
        return 1 if failed else 0
except (OSError, KeyError, ValueError, RuntimeError) as error:
        print(f"ttl_keeper: {error}", file=sys.stderr)
        return 1


def keys_below_threshold(contract, result, threshold):
    entries = result.get("entries", [])
    keys = contract.get("ttl_keys", [])
    return [
        key
        for key, remaining in zip(keys, entries)
        if remaining < threshold
    ]


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
