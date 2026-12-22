# Contract State Snapshots

Snapshot tests capture a known ledger state and assert that contract functions produce the same outputs against it on every run.  They complement unit tests (which use a fresh, synthetic environment) by catching regressions that only appear against realistic on-chain state.

---

## Why snapshots exist

A fresh `soroban_sdk::Env` is fully controlled by the test author but does not reflect the accumulated state of a live deployment.  Snapshot tests:

- Pin a real ledger state so that changes to contract logic cannot silently change outputs for existing on-chain users.
- Provide a reproducible baseline for debugging issues reported against a specific ledger sequence.
- Guard serialisation compatibility: if a storage-key rename or type change breaks deserialisation, the snapshot test fails immediately.

---

## Harness API

The harness is in the `refract-snapshot-harness` crate.  Its public API is defined in [`snapshot_harness/src/lib.rs`](../snapshot_harness/src/lib.rs).

### Loading a fixture

```rust
// Bundle the fixture at compile time (works in no_std / WASM test targets)
const FIXTURE: &[u8] = include_bytes!("../fixtures/testnet-ledger.json");
let snapshot = refract_snapshot_harness::load_snapshot_from_bytes(FIXTURE);
```

`load_snapshot_from_bytes` returns a [`LedgerSnapshot`] with three fields:

| Field | Type | Description |
|---|---|---|
| `raw` | `Vec<u8>` | Raw JSON bytes of the fixture |
| `name` | `String` | Value of the `"name"` field in the fixture |
| `sequence` | `u32` | Ledger sequence number from the fixture |

### Restoring the environment

```rust
let env = refract_snapshot_harness::SnapshotEnv::from_snapshot(&snapshot);

// Inspect metadata
assert_eq!(env.sequence(), 12345);
assert_eq!(env.fixture_name(), "testnet-ledger");
```

`SnapshotEnv` has two accessors:

| Method | Returns | Description |
|---|---|---|
| `sequence()` | `u32` | Ledger sequence of the restored snapshot |
| `fixture_name()` | `&str` | Human-readable fixture label |

---

## Fixture files

Fixtures live in `snapshot_harness/fixtures/`.  See [`snapshot_harness/fixtures/README.md`](../snapshot_harness/fixtures/README.md) for the JSON schema and the full list of available snapshots.

The baseline fixture for regression tests is `snapshot_harness/fixtures/testnet-ledger.json`.

---

## Writing a snapshot test

```rust
#[cfg(test)]
mod snapshot_tests {
    const FIXTURE: &[u8] = include_bytes!("../../snapshot_harness/fixtures/testnet-ledger.json");

    #[test]
    fn baseline_sequence_is_correct() {
        let snapshot = refract_snapshot_harness::load_snapshot_from_bytes(FIXTURE);
        assert_eq!(snapshot.sequence, 12345);
        assert_eq!(snapshot.name, "testnet-ledger");
    }

    #[test]
    fn snapshot_env_exposes_fixture_metadata() {
        let snapshot = refract_snapshot_harness::load_snapshot_from_bytes(FIXTURE);
        let env = refract_snapshot_harness::SnapshotEnv::from_snapshot(&snapshot);
        assert_eq!(env.sequence(), 12345);
        assert_eq!(env.fixture_name(), "testnet-ledger");
    }
}
```

---

## Adding a new fixture

See [`snapshot_harness/fixtures/README.md`](../snapshot_harness/fixtures/README.md) for instructions on exporting a ledger snapshot and registering it.

---

*Closes #765*
