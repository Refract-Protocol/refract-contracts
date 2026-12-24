# Contributing

Thanks for your interest in contributing! This guide covers the local development loop and the expectations for pull requests.

## Getting started

1. Fork the repository and clone your fork.
2. Install the Rust toolchain (stable) and `cargo`.
3. Run the test suite:

## Getting set up

```bash
rustup target add wasm32-unknown-unknown
# Snapshot tests require the fixture at snapshot_harness/fixtures/testnet-ledger.json;
# see snapshot_harness/fixtures/README.md for how it is produced.
cargo test          # quick local loop; should pass on a clean checkout
```
```
cargo test
```

`cargo test` should pass on a clean checkout. If a test depends on a generated fixture that is not committed, the test will skip with a message pointing at the relevant `README.md` describing how to regenerate it.

## Development workflow

1. Fork and create a branch: `git checkout -b feat/short-description`.
2. Make your change, with tests alongside it (see `*/src/test.rs`).
3. Run the full local gate — CI runs exactly this:
   ```bash
   cargo fmt --all --check
   cargo clippy --all-targets --all-features -- -D warnings
   cargo test --all
   cargo build --target wasm32-unknown-unknown --release
   ```
   `cargo test` is the quick loop while iterating; `cargo test --all` is the
   real CI gate and must pass before you open a PR. The clippy invocation above
   matches the lints configured in `clippy.toml`.
4. When adding or updating dependencies, run the supply-chain and license checks locally:
   ```bash
   cargo install cargo-deny cargo-audit
   cargo deny check
   python3 scripts/audit.py
   ```
   `cargo deny check` reads `deny.toml`, which enforces our MIT-compatible
   license allow-list, crates.io-only source policy, yanked-crate ban, and
   wildcard-version ban across the entire workspace (including `backstop`,
   `bounty`, `grants`, and `treasury`). `audit.toml` tracks any time-bounded
   RustSec advisory exceptions (enforced by `scripts/audit.py`).
5. Open a PR against `main` and fill in the template at
   [`.github/PULL_REQUEST_TEMPLATE.md`](./.github/PULL_REQUEST_TEMPLATE.md).

## Lint and dependency configuration

Two config files at the repository root change how the local gate behaves:

- [`clippy.toml`](./clippy.toml) — configures the lint thresholds used by the
  clippy invocation in CI. If a clippy failure looks like it comes from a
  threshold rather than your code, check this file.
- [`deny.toml`](./deny.toml) — configures the supply-chain and licence checks
  that must be run when dependencies change. If `cargo deny check` fails on a
  licence, source, or version policy, this is the file to look at.

## Coding standards

- Code is `#![no_std]`; **never** introduce floating-point arithmetic. Use 1e7
  fixed-point integers (`i128`) consistently.
- Prefer typed `#[contracterror]` returns over `panic!` for recoverable errors
  on the pool's public surface. (The registry/oracle currently panic on
  misuse — converging these is a welcome contribution.)
- Authorize every state-changing entrypoint with `require_auth()` and verify the
  authorized principal.
- Emit an event for every state transition.
- Keep storage keys in the `DataKey` enum; document the value type in a comment.

## What we'd love help with

## Snapshot harness fixture

The `snapshot_harness` crate loads a ledger fixture from `snapshot_harness/fixtures/`. If the fixture is missing, `cargo test -p snapshot_harness` will report the missing path and point you at `snapshot_harness/fixtures/README.md`, which documents the exact command to regenerate it.

## Pull requests

- Keep changes focused and scoped to the issue being addressed.
- Include `Closes #<issue_id>` in the PR description.
- Make sure `cargo test --all` passes before requesting review.
