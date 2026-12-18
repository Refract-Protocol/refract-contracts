#!/usr/bin/env python3
"""Off-chain tooling for RefractTreasury Merkle disbursement batches (issue #278).

The leaf and node encodings match `treasury/src/lib.rs` and SPEC.md §9:

    leaf = sha256(0x00 || xdr(recipient) || xdr(asset) || be_i128(amount) || salt[32])
    node = sha256(0x01 || min(a, b) || max(a, b))

`xdr(addr)` is the XDR of the address as an ScVal (what `Address::to_xdr`
returns on-chain). Leaves are sorted by hash before the tree is built, an odd
node at the end of a level is carried up unchanged, and a proof is the list of
sibling hashes from the leaf to the root.

Subcommands
-----------
build        Build a batch file (root, total, per-leaf salts and proofs) from a
             JSON list of {"recipient": "G...|C...", "amount": <int>} entries.
             Missing salts are generated randomly and written to the output.
             Rejects zero/negative amounts and duplicate leaves.
verify       Recompute the root and every proof in a batch file and check that
             the leaves sum to --total. Exit code 1 on any mismatch.
proof        Print the claim arguments (amount, salt, proof) for a recipient.
publish-cmd  Run `verify`, then print the `stellar contract invoke` command an
             operator submits through the timelock to publish the batch.
inspect      Summarise a batch file (leaf count, total, root, depth).
selftest     Check the golden test vector shared with the Rust tests.

A lost proof is recoverable only by re-running `proof` against the saved batch
file before the batch expires; after `sweep_unclaimed` the funds are gone from
the batch. Keep the batch file (it contains the salts) until expiry.

Only the standard library is used.
"""

import argparse
import base64
import hashlib
import json
import secrets
import sys

SCV_ADDRESS = 18
SC_ADDRESS_TYPE_ACCOUNT = 0
SC_ADDRESS_TYPE_CONTRACT = 1
PUBLIC_KEY_TYPE_ED25519 = 0
VERSION_ACCOUNT = 6 << 3   # 'G'
VERSION_CONTRACT = 2 << 3  # 'C'

I128_MIN = -(1 << 127)
I128_MAX = (1 << 127) - 1


# ---------------------------------------------------------------------------
# Strkey and XDR
# ---------------------------------------------------------------------------

def crc16_xmodem(data: bytes) -> int:
    crc = 0
    for byte in data:
        crc ^= byte << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else (crc << 1)
            crc &= 0xFFFF
    return crc


def encode_strkey(version: int, payload: bytes) -> str:
    body = bytes([version]) + payload
    checksum = crc16_xmodem(body).to_bytes(2, "little")
    return base64.b32encode(body + checksum).decode().rstrip("=")


def decode_strkey(strkey: str) -> tuple:
    padded = strkey + "=" * (-len(strkey) % 8)
    raw = base64.b32decode(padded)
    if len(raw) != 35:
        raise ValueError(f"unsupported strkey length: {strkey}")
    body, checksum = raw[:-2], raw[-2:]
    if crc16_xmodem(body).to_bytes(2, "little") != checksum:
        raise ValueError(f"bad strkey checksum: {strkey}")
    return body[0], body[1:]


def address_xdr(strkey: str) -> bytes:
    """XDR of `ScVal::Address(addr)`, identical to `Address::to_xdr`."""
    version, key = decode_strkey(strkey)
    out = SCV_ADDRESS.to_bytes(4, "big")
    if version == VERSION_ACCOUNT:
        out += SC_ADDRESS_TYPE_ACCOUNT.to_bytes(4, "big")
        out += PUBLIC_KEY_TYPE_ED25519.to_bytes(4, "big") + key
    elif version == VERSION_CONTRACT:
        out += SC_ADDRESS_TYPE_CONTRACT.to_bytes(4, "big") + key
    else:
        raise ValueError(f"not an account or contract address: {strkey}")
    return out


# ---------------------------------------------------------------------------
# Hashing and tree
# ---------------------------------------------------------------------------

def leaf_hash(recipient: str, asset: str, amount: int, salt: bytes) -> bytes:
    if not I128_MIN <= amount <= I128_MAX:
        raise ValueError("amount does not fit in i128")
    if len(salt) != 32:
        raise ValueError("salt must be 32 bytes")
    data = (
        b"\x00"
        + address_xdr(recipient)
        + address_xdr(asset)
        + amount.to_bytes(16, "big", signed=True)
        + salt
    )
    return hashlib.sha256(data).digest()


def node_hash(a: bytes, b: bytes) -> bytes:
    lo, hi = (a, b) if a <= b else (b, a)
    return hashlib.sha256(b"\x01" + lo + hi).digest()


def build_tree(leaves: list) -> list:
    """Return the list of levels, leaves first (sorted), root last.""""
    if not leaves:
        raise ValueError("a batch needs at least one leaf")
    levels = [sorted(leaves)]
    while len(levels[-1]) > 1:
        cur = levels[-1]
        nxt = [node_hash(cur[i], cur[i + 1]) for i in range(0, len(cur) - 1, 2)]
        if len(cur) % 2 == 1:
            nxt.append(cur[-1])
        levels.append(nxt)
    return levels


def proof_for(levels: list, leaf: bytes) -> list:
    idx = levels[0].index(leaf)
    proof = []
    for level in levels[:-1]:
        sibling = idx ^ 1
        if sibling < len(level):
            proof.append(level[sibling])
        idx //= 2
    return proof


def proofs_for(levels: list) -> dict:
    """Derive every leaf's proof from a single built tree.

    Returns a mapping of leaf hash -> proof (list of sibling hashes).
    """
    proofs = {}
    for idx, leaf in enumerate(levels[0]):
        proof = []
        pos = idx
        for level in levels[:-1]:
            sibling = pos ^ 1
            if sibling < len(level):
                proof.append(level[sibling])
            pos //= 2
        proofs[leaf] = proof
    return proofs


def verify_proof(root: bytes, leaf: bytes, proof: list) -> bool:
    cur = leaf
    for sibling in proof:
        cur = node_hash(cur, sibling)
    return cur == root


# ---------------------------------------------------------------------------
# Batch files
# ---------------------------------------------------------------------------

def build_batch(asset: str, entries: list, progress_every: int = 0) -> dict:
    """Builds a batch. With `progress_every` > 0, reports every that many leaves.

    Progress goes to stderr so stdout stays a clean machine-readable summary.
    """
    decode_strkey(asset)
    leaves = []
    seen = set()
    total = len(entries)
    for i, entry in enumerate(entries):
        if progress_every and i and i % progress_every == 0:
            print(f"  hashed {i}/{total} leaves", file=sys.stderr)
        recipient = entry["recipient"]
        amount = int(entry["amount"])
        if amount <= 0:
            raise ValueError(f"entry {i}: leaf amount must be positive")
        salt = bytes.fromhex(entry["salt"]) if "salt" in entry else secrets.token_bytes(32)
        h = leaf_hash(recipient, asset, amount, salt)
        if h in seen:
            raise ValueError(f"entry {i}: duplicate leaf for {recipient}")
        seen.add(h)
        leaves.append({"recipient": recipient, "amount": amount, "salt": salt.hex(), "leaf": h})

    if progress_every:
        print(f"  hashed {total}/{total} leaves, building the tree", file=sys.stderr)
    levels = build_tree([l["leaf"] for l in leaves])
    root = levels[-1][0]
    if progress_every:
        print(f"  tree built, depth {len(levels) - 1}, writing proofs", file=sys.stderr)
    proofs = proofs_for(levels)
    for l in leaves:
        l["proof"] = [p.hex() for p in proofs[l["leaf"]]]
        l["leaf"] = l["leaf"].hex()
    return {
        "version": 1,
        "asset": asset,
        "root": root.hex(),
        "total_amount": sum(l["amount"] for l in leaves),
        "depth": len(levels) - 1,
        "leaves": leaves,
    }


def verify_batch(batch: dict, expected_total: int) -> list:
    errors = []
    asset = batch["asset"]
    root = bytes.fromhex(batch["root"])
    seen = set()
    total = 0
    for i, l in enumerate(batch["leaves"]):
        amount = int(l["amount"])
        if amount <= 0:
            errors.append(f"leaf {i}: non-positive amount")
        h = leaf_hash(l["recipient"], asset, amount, bytes.fromhex(l["salt"]))
        if h.hex() != l["leaf"]:
            errors.append(f"leaf {i}: stored leaf hash does not match its fields")
        if h in seen:
            errors.append(f"leaf {i}: duplicate leaf")
        seen.add(h)
        if not verify_proof(root, h, [bytes.fromhex(p) for p in l["proof"]]):
            errors.append(f"leaf {i}: proof does not reach the root")
        total += amount
    if batch.get("total_amount") != total:
        errors.append(f"batch file total {batch.get('total_amount')} does not match leaf sum {total}")
    if total != expected_total:
        errors.append(f"leaf sum {total} does not match expected total {expected_total}")
    return errors
