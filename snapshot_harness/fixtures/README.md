# Snapshot Fixtures

This directory contains ledger snapshot files used by the `refract-snapshot-harness` test harness.

## Format

Each fixture is a JSON file with the following top-level fields:

```json
{
  "name": "testnet-ledger",
  "sequence": 12345,
  "ledger_hash": "abc123...",
  "entries": [ ... ]
}
```

| Field | Type | Description |
|---|---|---|
| `name` | string | Human-readable identifier used by `load_snapshot_from_bytes` |
| `sequence` | number | Ledger sequence number at snapshot time |
| `ledger_hash` | string | Hash of the ledger header (for integrity checking) |
| `entries` | array | Serialised ledger entries (contract storage, accounts, etc.) |

## Available snapshots

| File | Network | Sequence | Description |
|---|---|---|---|
| `testnet-ledger.json` | Testnet | 12345 | Baseline snapshot used for contract state regression tests |

## Adding a new snapshot

1. Export a ledger snapshot from your Soroban RPC node or test environment.
2. Place the JSON file in this directory.
3. Update the table above.
4. Add a `load_snapshot_from_bytes(include_bytes!("../fixtures/<your-file>.json"))` call in your test.
