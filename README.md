# Refract Contracts

> Soroban smart contracts for [Refract](https://github.com/refract-protocol) — trustless, oracle-triggered parametric insurance on Stellar.

This repository holds the three on-chain contracts that make up Refract's settlement layer. For the protocol overview, backend, and web app see the sibling repositories:

| Repo | Role |
|---|---|
| **refract-contracts** (this repo) | Soroban contracts: pool, policy registry, oracle |
| `refract-backend` | Oracle monitoring, claim processing, REST/WebSocket API |
| `refract-frontend` | Next.js web app for policyholders & capital providers |

## Contracts

| Crate | Contract | Responsibility |
|---|---|---|
| `pool/` | `RefractPool` | Holds USDC risk capital, prices & sells policies, settles claims against oracle data |
| `policy/` | `RefractPolicyRegistry` | Queryable on-chain index of policies per holder (sidecar to the pool) |
| `oracle/` | `RefractOracle` | Permissioned price/event feed with staleness enforcement and trigger evaluation |
| `backstop/` | `RefractBackstop` | Second-loss staked capital; pays the pool's exact shortfall on a claim, losses shared pro rata |
| `bounty/` | `RefractBounty` | Bug-bounty escrow; approver-gated payouts recorded by report hash |
| `grants/` | `RefractGrants` | Milestone-based grants; funds released per confirmed milestone |
| `treasury/` | `RefractTreasury` | Token custody with approver-gated withdrawals |
| `vetoken/` | `RefractVeToken` | Vote-escrowed weight plus backstop-stake weight (SPEC.md §8) and fee sharing |
| `interfaces/` | — (library) | Typed cross-contract clients, shared types, `RefractError`, and shared role-based access control |

All amounts use **1e7 fixed-point** (the Stellar USDC convention). The contracts are `#![no_std]` and never touch floating point.

## Documentation

- [`docs/SHARED_FEE.md`](./docs/SHARED_FEE.md) — reference for the `shared::fee` helpers (arguments and return units)
- [`docs/accounting-and-guardians.md`](./docs/accounting-and-guardians.md) — accounting and guardian model

## Prerequisites

- [Rust](https://rustup.rs/) (stable) with the `wasm32-unknown-unknown` target:
  ```bash
  rustup target add wasm32-unknown-unknown
  ```
- [Stellar CLI](https://developers.stellar.org/docs/tools/developer-tools) for deployment (`stellar`)

## Build & test

Before running the test suite on a clean checkout, set up the snapshot fixture at `snapshot_harness/fixtures/testnet-ledger.json` — see [`snapshot_harness/fixtures/README.md`](snapshot_harness/fixtures/README.md) for how it is produced. Without it, the snapshot tests fail.

```bash
cargo test --all                                    # run the unit-test suite (matches CI)
cargo fmt --all --check                             # formatting
cargo clippy --all-targets -- -D warnings           # lints
cargo build --target wasm32-unknown-unknown --release   # optimized wasm
```

The release `.wasm` artifacts land in `target/wasm32-unknown-unknown/release/`.

If you add or change a dependency, also run the supply-chain and license check configured in [`deny.toml`](./deny.toml) (`cargo deny check`).

### Coverage

CI's `coverage` job measures line and branch coverage per crate with [`cargo-llvm-cov`](https://github.com/taiki-e/cargo-llvm-cov). It fails if any crate drops below its floor in [`coverage-floor.toml`](./coverage-floor.toml). The job summary shows the per-crate table, the delta against the base branch (on PRs), a per-file breakdown, and a list of uncovered `pub fn` entrypoints and error paths. The HTML report is uploaded as the `coverage-<sha>` artefact and kept for 14 days.

- **Host-run tests only.** The numbers come from `cargo test --all` on the host. The wasm32 build isn't instrumented.
- **Test modules are excluded** from the denominator: `*/src/test.rs` and `pool/src/pricing_proptest.rs`.
- **Branch coverage needs nightly**, so the job pins a nightly toolchain. The release profile isn't used.
- **Floors can only go down on purpose.** A PR that lowers a value in `coverage-floor.toml` fails unless it has the `coverage-floor-lowered` label. Please raise a floor whenever coverage goes up.

Run it locally:

```bash
rustup toolchain install nightly-2026-09-20 --component llvm-tools-preview
cargo install cargo-llvm-cov
RUSTUP_TOOLCHAIN=nightly-2026-09-20 python3 scripts/coverage.py run   # writes target/coverage/
python3 scripts/coverage.py report                                     # summary + floor check
```

### Contract interface specs

The Soroban spec of every contract is committed under [`specs/`](specs/README.md), and the backend and frontend generate their clients from it. After changing a contract's interface, bump its `refract_iface` version and regenerate:

```bash
python3 scripts/contract_specs.py generate   # build release wasm, write specs/*.json
python3 scripts/contract_specs.py check      # what CI runs
```

### Build artefacts and manifest

Every CI run uploads the three release contracts as a workflow artefact named `refract-wasm-<commit sha>`. It holds `refract_pool.wasm`, `refract_policy.wasm`, `refract_oracle.wasm`, a `manifest.json` and a `SHA256SUMS` file. The checksums also appear in the run's job summary, so you can read them without downloading anything. Artefacts from pushes to `main` are kept for **90 days**, and artefacts from pull requests for **14 days**. On a pull request, the recorded commit is the merge commit GitHub built (`GITHUB_SHA`).

CI produces these files with a committed script, so you can reproduce them locally:

```bash
cargo build --target wasm32-unknown-unknown --release
python3 scripts/wasm_manifest.py collect --out dist/wasm   # copy, hash, write manifest
python3 scripts/wasm_manifest.py verify dist/wasm          # re-check files against manifest
```

If you rebuild the same commit with the same toolchain (see `toolchain.rustc` in the manifest), you get identical SHA-256 values. You can compare them with a deployed contract's wasm hash.

`manifest.json` (`schema_version: 1`) is the shared format for the wasm-size gate, the reproducible-build check and the release workflow:

```jsonc
{
  "schema_version": 1,
  "git_commit": "<40-char sha>",
  "git_dirty": false,               // true if built from a modified tree
  "toolchain": {
    "rustc": "rustc 1.x.y (...)", "rustc_commit_hash": "...", "llvm_version": "...",
    "host": "x86_64-unknown-linux-gnu", "cargo": "cargo 1.x.y (...)",
    "target": "wasm32-unknown-unknown", "profile": "release"
  },
  "contracts": [
    { "file": "refract_pool.wasm", "package": "refract-pool", "version": "0.1.0",
      "cargo_toml": "pool/Cargo.toml", "size_bytes": 55971, "sha256": "<hex>" }
    // one entry per contract, sorted by file name
  ]
}
```

## Deploy (testnet)

Deploy in dependency order — the oracle first, then the pool, then the registry:

```bash
stellar contract deploy \
  --wasm target/wasm32-unknown-unknown/release/refract_oracle.wasm \
  --source alice --network testnet

stellar contract deploy \
  --wasm target/wasm32-unknown-unknown/release/refract_pool.wasm \
  --source alice --network testnet

stellar contract deploy \
  --wasm target/wasm32-unknown-unknown/release/refract_policy.wasm \
  --source alice --network testnet
```

Then `initialize` each contract (admin, USDC token address, and pool↔registry wiring).

## Operator CLI (`cargo xtask`)

Routine administration and inspection of the four governance-adjacent contracts (`refract_backstop`, `refract_bounty`, `refract_grants`, and `refract_treasury`) is available via `cargo xtask`. Contract IDs, RPC URLs, and network passphrases are resolved automatically from `deployments/<network>.json` (with fallback to `deployments/config.json`).

### Safety rules
- **Fixed-point (`1e7`) scaling**: Pass human-readable decimal amounts (e.g. `250.5`); `xtask` converts them to `1e7` stroops (`2505000000`) using checked integer math.
- **No raw secret keys**: `--source` accepts only a named Stellar CLI identity (`stellar keys add <name>`) or public address (`G...`) and rejects `S...` secret seeds on the command line.
- **Mainnet confirmation gate**: Any state-mutating operation on `--network mainnet` requires `--confirm-mainnet`.
- **Dry-run preview**: Pass `--dry-run` (and optionally `--json`) to inspect the exact `stellar contract invoke` command before broadcasting.

### Examples

```bash
# Backstop: stake, unstake, and inspect pool/staker status
cargo xtask backstop stake --network local --source alice --tranche senior --amount 250.5 --

/* … truncated 6552 chars — edit only what you need near the top … */

## Handsoff notes

<!-- handsoff-issue-118 -->
- #118: [High] Build a generic governance-executed calldata forwarder with an allowlist of callable contracts

<!-- handsoff-issue-273 -->
- #273: Implement a Guardian-Based Admin Key Recovery Path for the Four Contracts

<!-- handsoff-issue-194 -->
- #194: Compensation Request: 9 Upstream Merged PRs for Wave 9 (@OrderStream)

<!-- handsoff-issue-514 -->
- #514: Oracle price feed treats a stale timestamp as fresh

<!-- handsoff-issue-656 -->
- #656: `grants::amounts` accepts a compensation amount of zero and records it as a valid request

<!-- handsoff-issue-669 -->
- #669: `grants::rate_limit` lets a window boundary slip through when timestamps are equal

<!-- handsoff-issue-720 -->
- #720: `scripts/deploy.py` accepts a network name that is not in `deployments/`

<!-- handsoff-issue-686 -->
- #686: `pool::pricing` recomputes the curve parameters on every quote

<!-- handsoff-issue-709 -->
- #709: `pool::pricing` returns a quote for a deposit of zero tokens

<!-- handsoff-issue-693 -->
- #693: SPEC.md still describes the pre-consolidation storage layout

<!-- handsoff-issue-717 -->
- #717: `cargo xtask` has no discoverable entry point for new contributors

<!-- handsoff-issue-674 -->
- #674: `oracle` price feed swallows the stale-timestamp error and returns the last value

<!-- handsoff-issue-695 -->
- #695: `docs/INVARIANTS.md` lists invariants that no longer have a matching assertion

<!-- handsoff-issue-736 -->
- #736: `docs/contract-registry.md` still points at the old `registry` crate path
<!-- handsoff-issue-514 -->
- #514: Oracle price feed treats a stale timestamp as fresh

<!-- handsoff-issue-725 -->
- #725: `pool::pricing` recomputes the fee split on every quote in a batch
