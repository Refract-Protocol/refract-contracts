#!/usr/bin/env python3
"""Claimant fee-bump relay.

Wraps a claimant's inner transaction in a fee-bump envelope after verifying
that the inner transaction was not tampered with and that the sponsor policy
allows the fee. No network access is performed here; submission is delegated
through ``submit`` so callers/tests can inject a transport.
"""

import argparse
import hashlib
import json
import sys
from pathlib import Path


class RelayError(Exception):
    """Raised when the relay refuses to build or submit a fee-bump."""


def commitment(destination, amount, memo):
    payload = f"{destination}|{amount}|{memo}".encode("utf-8")
    return hashlib.sha256(payload).hexdigest()


def check_unmodified(source):
    operations = source.get("operations") or []
    if not operations:
        raise RelayError("inner transaction has no operations")
    for op in operations:
        if op.get("type") != "claim":
            continue
        expected = commitment(op.get("destination"), op.get("amount"), op.get("memo"))
        if source.get("commitment") != expected:
            raise RelayError("inner transaction commitment mismatch")
        if op.get("destination") != source.get("destination"):
            raise RelayError("inner transaction destination tampered")
        if op.get("amount") != source.get("amount"):
            raise RelayError("inner transaction amount tampered")
        if op.get("memo") != source.get("memo"):
            raise RelayError("inner transaction memo tampered")


def check_policy(policy, fee):
    if policy.get("revoked"):
        raise RelayError("sponsor is revoked")
    ceiling = policy.get("ceiling", 0)
    spent = policy.get("spent", 0)
    if spent + fee > ceiling:
        raise RelayError("sponsor ceiling exceeded")


def fee_bump(source, sponsor, fee):
    return {
        "sponsor": sponsor,
        "fee": fee,
        "inner": source,
    }


def transaction_hash(envelope):
    encoded = json.dumps(envelope, sort_keys=True).encode("utf-8")
    return hashlib.sha256(encoded).hexdigest()


def log_rejection(envelope, result, log=None):
    """Log the transaction and operation result codes for a rejected fee-bump."""
    log = log or (lambda message: print(message, file=sys.stderr))
    tx_hash = transaction_hash(envelope)
    tx_code = result.get("tx_result_code", "unknown")
    op_codes = result.get("op_result_codes") or []
    log(
        f"fee-bump rejected: tx_hash={tx_hash} "
        f"tx_result_code={tx_code} op_result_codes={op_codes}"
    )


def submit(envelope, transport):
    """Submit an envelope and log diagnostics when it is rejected."""
    result = transport(envelope)
    if not result.get("successful", False):
        log_rejection(envelope, result)
    return result


def main(argv=None):
    parser = argparse.ArgumentParser(description="Claimant fee-bump relay")
    parser.add_argument("--inner", required=True)
    parser.add_argument("--policy", required=True)
    parser.add_argument("--sponsor", default="GMULTISIG")
    parser.add_argument("--fee", type=int, default=100)
    parser.add_argument("--dry-run", action="store_true")
    args = parser.parse_args(argv)

    source = json.loads(Path(args.inner).read_text(encoding="utf-8"))
    policy = json.loads(Path(args.policy).read_text(encoding="utf-8"))

    check_unmodified(source)
    check_policy(policy, args.fee)
    envelope = fee_bump(source, args.sponsor, args.fee)

    if args.dry_run:
        print(json.dumps({"fee": envelope["fee"], "sponsor": envelope["sponsor"]}))
        return 0

    print(json.dumps(envelope))
    return 0


if __name__ == "__main__":
    sys.exit(main())
