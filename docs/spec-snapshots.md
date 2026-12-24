# Contract Interface & Spec Snapshots

To prevent unintentional contract ABI drift, discriminant renumbering, or structural breakage across the Refract Protocol contracts (`pool`, `policy`, `oracle`), spec snapshot tests are maintained.

## Coverage
- **Error Discriminants**: Explicitly verifies `PoolError`, `RegistryError`, and `OracleError` `u32` discriminants.
- **Enums & Structs**: Pins `CoverageType`, `PoolConfig`, `PoolStats`, `PolicyRegistration`, and `OracleReading`.
- **Mirrored Types**: Pins the pool's local `RegistryCoverageType` and `PolicyRegistration` against the upstream `refract-policy` canonical definitions.

## Spec Dump Format
`scripts/contract_specs.py` writes a deterministic Markdown dump. The output begins with a top-level summary listing the contracts included and the total count, followed by one `#` heading per contract naming that contract, with its spec data beneath. The same input always produces byte-identical output so `docs/spec-snapshots.md` remains reproducible.

## Verification
Snapshot assertions are executed during regular unit testing:
```bash
cargo test --all
```
