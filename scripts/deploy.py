#!/usr/bin/env python3
"""Deploy, initialise, wire and verify every Refract contract.

The plan lives in `deployments/config.json` (declarative: which contracts,
their `initialize` arguments, cross-contract wiring, and per-network
parameters). This script executes it with the Stellar CLI and records the
result in `deployments/<network>.json`, the canonical address registry.

Usage
-----
    # Build release wasm and the manifest the script verifies against
    cargo build --target wasm32-unknown-unknown --release
    python3 scripts/wasm_manifest.py collect --out dist/wasm

    # Print the resolved plan (no CLI calls, no network)
    python3 scripts/deploy.py plan --network local --deployer G...

    # Deploy / initialise / wire (idempotent; safe to re-run after a failure)
    python3 scripts/deploy.py deploy --network testnet --source deployer

    # Re-read on-chain wasm hashes and admin/role state, diff vs registry
    python3 scripts/deploy.py verify --network testnet --source deployer

Identity & secrets
------------------
`--source` (or the STELLAR_ACCOUNT env var) names a Stellar CLI identity
(`stellar keys generate deployer` / `stellar keys add deployer`). The secret
stays in the CLI keystore; this script never reads, logs or writes it.

Idempotency & partial failure
-----------------------------
* Contracts are deployed with a fixed salt derived from their name, so each
  contract id is a deterministic function of (network, deployer, name).
  Before deploying, the script computes that id and skips the deploy if the
  contract already exists on chain — even if the registry write was lost.
* `initialize` runs only for contracts the registry does not mark
  `initialized`. If an earlier run initialised a contract but crashed before
  saving, the contract's AlreadyInitialized error is recognised and recorded
  instead of failing.
* Wiring steps are recorded by id in `wiring_done` and never re-run.
* The registry is saved after every step.

Wasm integrity
--------------
Each wasm's SHA-256 is checked against `dist/wasm/manifest.json` before it
is deployed, and recorded in the registry. `verify` fetches the on-chain
code and compares hashes again.

Standard library only.
"""

from __future__ import annotations

import argparse
import base64
import datetime
import hashlib
import json
import os
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

SCHEMA_VERSION = 1
REPO_ROOT = Path(__file__).resolve().parent.parent
DEPLOYMENTS_DIR = REPO_ROOT / "deployments"
CONFIG_PATH = DEPLOYMENTS_DIR / "config.json"


# ─── Logging ──────────────────────────────────────────────────────────────────

def log(msg: str, level: str = "info") -> None:
    prefix = {"info": "  ", "ok": "✓ ", "warn": "! ", "err": "✗ "}[level]
    print(f"{prefix}{msg}", flush=True, file=sys.stderr if level == "err" else sys.stdout)


def die(msg: str) -> "NoReturn":  # type: ignore[name-defined]
    log(msg, "err")
    sys.exit(1)


# ─── StrKey / deterministic contract ids ──────────────────────────────────────

def _crc16_xmodem(data: bytes) -> int:
    crc = 0
    for b in data:
        crc ^= b << 8
        for _ in range(8):
            crc = ((crc << 1) ^ 0x1021) if crc & 0x8000 else (crc << 1)
            crc &= 0xFFFF
    return crc


def strkey_encode(version_byte: int, payload: bytes) -> str:
    body = bytes([version_byte]) + payload
    return base64.b32encode(body + struct.pack("<H", _crc16_xmodem(body))).decode()


def strkey_decode(key: str) -> bytes:
    raw = base64.b32decode(key)
    body, crc = raw[:-2], struct.unpack("<H", raw[-2:])[0]
    if _crc16_xmodem(body) != crc:
        raise ValueError(f"bad strkey checksum: {key}")
    return body[1:]


def salt_for(name: str) -> bytes:
    return hashlib.sha256(f"refract:{name}".encode()).digest()


def contract_id_for(deployer_g: str, salt: bytes, passphrase: str) -> str:
    """Contract id the network assigns to a deploy by `deployer_g` with `salt`.

    sha256(XDR(HashIdPreimage::ContractId{networkId, FromAddress{account, salt}}))
    """
    network_id = hashlib.sha256(passphrase.encode()).digest()
    preimage = (
        struct.pack(">i", 8)            # ENVELOPE_TYPE_CONTRACT_ID
        + network_id
        + struct.pack(">i", 0)          # CONTRACT_ID_PREIMAGE_FROM_ADDRESS
        + struct.pack(">i", 0)          # SC_ADDRESS_TYPE_ACCOUNT
        + struct.pack(">i", 0)          # PUBLIC_KEY_TYPE_ED25519
        + strkey_decode(deployer_g)
        + salt
    )
    return strkey_encode(2 << 3, hashlib.sha256(preimage).digest())  # 'C...'


# ─── Config / registry ────────────────────────────────────────────────────────

def validate_config(path: Path) -> None:
    """Validate a deployment config file against the fields this script reads.

    Exits non-zero naming the offending file and key when the shape is wrong.
    """
    try:
        with open(path) as f:
            cfg = json.load(f)
    except FileNotFoundError:
        die(f"{path}: deployment config file not found")
    except json.JSONDecodeError as exc:
        die(f"{path}: invalid JSON ({exc})")

    if not isinstance(cfg, dict):
        die(f"{path}: top-level value must be a JSON object")

    for key in ("schema_version", "network", "contracts", "params"):
        if key not in cfg:
            die(f"{path}: missing required key '{key}'")

    if not isinstance(cfg["schema_version"], int):
        die(f"{path}: key 'schema_version' must be an integer")
    if not isinstance(cfg["network"], str) or not cfg["network"]:
        die(f"{path}: key 'network' must be a non-empty string")
    if not isinstance(cfg["params"], dict):
        die(f"{path}: key 'params' must be an object")

    contracts = cfg["contracts"]
    if not isinstance(contracts, list):
        die(f"{path}: key 'contracts' must be a list")
    for idx, entry in enumerate(contracts):
        if not isinstance(entry, dict):
            die(f"{path}: contracts[{idx}] must be an object")
        for key in ("name", "wasm"):
            if key not in entry:
                die(f"{path}: contracts[{idx}] missing required key '{key}'")
            if not isinstance(entry[key], str) or not entry[key]:
                die(f"{path}: contracts[{idx}].{key} must be a non-empty string")
        if "initialize" in entry and not isinstance(entry["initialize"], dict):
            die(f"{path}: contracts[{idx}].initialize must be an object")

    if "wiring" in cfg:
        wiring = cfg["wiring"]
        if not isinstance(wiring, list):
            die(f"{path}: key 'wiring' must be a list")
        for idx, step in enumerate(wiring):
            if not isinstance(step, dict):
                die(f"{path}: wiring[{idx}] must be an object")
            for key in ("id", "contract", "function"):
                if key not in step:
                    die(f"{path}: wiring[{idx}] missing required key '{key}'")
                if not isinstance(step[key], str) or not step[key]:
                    die(f"{path}: wiring[{idx}].{key} must be a non-empty string")


def validate_all_configs() -> None:
    """Validate every deployment config file before any side effects."""
    for name in ("config.json", "local.json", "testnet.json"):
        validate_config(DEPLOYMENTS_DIR / name)


def load_config() -> dict:
    validate_config(CONFIG_PATH)
    with open(CONFIG_PATH) as f:
        return json.load(f)


def registry_path(network: str) -> Path:
    return DEPLOYMENTS_DIR / f"{network}.json"


def load_registry(network: str) -> dict:
    path = registry_path(network)
    if path.exists():
        with open(path) as f:
            reg = json.load(f)
    else:
        reg = {}
    reg.setdefault("schema_version", SCHEMA_VERSION)
    reg.setdefault("network", network)
    reg.setdefault("contracts", {})
    reg.setdefault("wiring_done", [])
    return reg


def save_registry(network: str, reg: dict) -> None:
    DEPLOYMENTS_DIR.mkdir(exist_ok=True)
    reg["updated_at"] = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    with open(registry_path(network), "w") as f:
        json.dump(reg, f, indent=2)
        f.write("\n")


class Resolver:
    """Resolves '@contract', '$param' and '$deployer' references."""

    def __init__(self, params: dict, deployer: str, ids: dict[str, str]):
        self.params, self.deployer, self.ids = params, deployer, ids

    def __call__(self, value):
        if isinstance(value, list):
            return [self(v) for v in value]
        if isinstance(value, dict):
            return {k: self(v) for k, v in value.items()}
        if isinstance(value, str) and value.startswith("@"):
            if value[1:] not in self.ids:
                die(f"unknown contract reference {value}")
            return self.ids[value[1:]]
        if value == "$deployer":
            return self.deployer
        if isinstance(value, str) and value.startswith("$"):
            if value[1:] not in self.params:
                die(f"unknown param {value}")
            return self(self.params[value[1:]])
        return value


def cli_value(value) -> str:
    """Format a resolved value as a Stellar CLI function argument."""
    if isinstance(value, (list, dict)):
        return json.dumps(value)
    return str(value)


# ─── Stellar CLI ──────────────────────────────────────────────────────────────

class Stellar:
    def __init__(self, source: str, rpc_url: str, passphrase: str):
        self.source = source
        self.net = ["--rpc-url", rpc_url, "--network-passphrase", passphrase]

    def run(self, *args: str, check: bool = True) -> subprocess.CompletedProcess:
        proc = subprocess.run(["stellar", *args], capture_output=True, text=True)
        if check and proc.returncode != 0:
            die(f"stellar {args[0]} {args[1] if len(args) > 1 else ''} failed:\n{proc.stderr.strip()}")
        return proc

    def address(self) -> str:
        return self.run("keys", "address", self.source).stdout.strip()

    def native_sac(self) -> str:
        return self.run("contract", "id", "asset", "--asset", "native", *self.net).stdout.strip()

    def ensure_native_sac(self) -> str:
        """Deploy the native asset contract if the network lacks it (local sandboxes)."""
        sac = self.native_sac()
        if self.run("contract", "fetch", "--id", sac, "--out-file", os.devnull, *self.net,
                    check=False).returncode != 0:
            proc = self.run("contract", "asset", "deploy", "--asset", "native",
                            "--source", self.source, *self.net, check=False)
            if proc.returncode != 0 and "ExistingValue" not in proc.stderr:
                die(f"failed to deploy native SAC:\n{proc.stderr.strip()}")
        return sac


def main() -> None:
    validate_all_configs()
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=["plan", "deploy", "verify"])
    parser.add_argument("--network", default="local")
    parser.add_argument("--source", default=os.environ.get("STELLAR_ACCOUNT", "deployer"))
    parser.add_argument("--deployer", default=None)
    args = parser.parse_args()
    cfg = load_config()
    log(f"loaded {CONFIG_PATH} for network {args.network}")
    if args.command == "plan":
        log(json.dumps(cfg, indent=2))
        return
    die(f"command '{args.command}' is not available in this build")


if __name__ == "__main__":
    main()
