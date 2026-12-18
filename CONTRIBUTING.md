# Contributing to Refract Contracts

Thanks for your interest in improving Refract! This repo holds the Soroban
contracts, so contributions here touch protocol-critical code — we keep the bar
high, but we'll help you get there.

## Ground rules

- Be respectful. We follow the [Code of Conduct](./CODE_OF_CONDUCT.md).
- Discuss non-trivial changes in an issue **before** opening a PR.
- Every behavioural change needs a test.
- Security-sensitive findings go to the process in [`SECURITY.md`](./SECURITY.md), **not** a public issue.

## Getting set up

```bash
rustup target add wasm32-unknown-unknown
cargo test          # quick local loop; should pass on a clean checkout
```

## Development workflow

1. Fork and create a branch: `git checkout -b feat/short-description`.
2. Make your change, with tests alongside it (see `*/src/test.rs`).
3. Run the full local gate — CI runs exactly this:
   ```bash
   cargo fmt --all --check
   cargo clippy --all-targets -- -D warnings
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

See the issue tracker and [`ROADMAP`](https://github.com/refract-protocol) for
open items. Good first contributions:

- Property/fuzz tests for premium and share-price math.
- Converting registry/oracle `panic!`s to typed errors.
- Wiring `RefractPool.buy_policy` to call `RefractPolicyRegistry.register_policy`.
- An `expire_policy` sweep that frees coverage from lapsed policies.

## Commit & PR conventions

- Use [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `test:`, `docs:`, `refactor:`, `chore:`.
- Keep PRs focused and reasonably small. Reference the issue they close.
