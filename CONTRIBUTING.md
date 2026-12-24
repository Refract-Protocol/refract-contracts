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

## Static analysis gates

Two configuration files at the repo root enforce code-quality and supply-chain policies in CI and locally.

**`clippy.toml`** configures `cargo clippy`. It sets a cognitive-complexity ceiling for contract functions and bans `unwrap()` / `expect()` in production contract code (use typed `Result<T, E>` returns instead). Run the same check locally with:

```bash
cargo clippy --all-targets -- -D warnings
```

**`deny.toml`** configures [`cargo-deny`](https://embarkstudios.github.io/cargo-deny/). It enforces:
- MIT-compatible license allow-list across the entire workspace.
- crates.io-only source policy (no unverified git dependencies or alternate registries).
- Yanked-crate ban and wildcard-version ban.
- Advisory database checks (via RustSec).

Run it locally with:

```bash
cargo install cargo-deny   # one-time
cargo deny --workspace check advisories licenses bans sources
```

For the full supply-chain workflow, including how `soroban-sdk` upgrades are handled and how time-bounded advisory exceptions are tracked in `audit.toml`, see [`docs/dependency-updates.md`](./docs/dependency-updates.md).

## Commit & PR conventions

- Use [Conventional Commits](https://www.conventionalcommits.org/): `feat:`, `fix:`, `test:`, `docs:`, `refactor:`, `chore:`.
- Keep PRs focused and reasonably small. Reference the issue they close.
