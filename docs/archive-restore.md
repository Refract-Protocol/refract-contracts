# Archive Restore

This guide walks an operator through restoring ledger state from an archive
snapshot. Follow the steps in order.

1. Stop the indexer and confirm no writes are in flight.
2. Download the archive bundle for the target ledger sequence and verify its
   checksum against the published manifest.
3. Load the ledger snapshot into the restore environment.
4. Replay the archive entries on top of the restored snapshot.
5. Restart the indexer and confirm it catches up to the current ledger.
6. Spot-check balances and contract storage against the pre-incident export.

## Snapshot fixture

When loading the snapshot in step 3, `snapshot_harness` also requires the
fixture file `snapshot_harness/fixtures/testnet-ledger.json`. The fixture is a
JSON document (`SnapshotFile`) containing `schema`, `version`, `network`,
`ledger_sequence`, `close_time`, `hash`, and an `entries` array of
`{contract, key, value, xdr}` records. The harness locates it by that path and
validates it on load: `schema` must equal `1`, `version` must equal `"1"`, the
`hash` must match the SHA-256 of the canonicalized entries, and every `xdr`
field must be valid base64. Any mismatch fails the load.

See [`snapshot_harness/fixtures/README.md`](../snapshot_harness/fixtures/README.md)
for how the fixture is generated and maintained.

After the restore completes, verify the fixture loaded cleanly by running the
harness against it:

```
cargo test -p snapshot_harness
```

A passing run confirms the fixture's schema, version, hash, and XDR entries
all validate against the restored snapshot.
