# Contributing

Thanks for your interest in contributing! This guide covers the local development loop and the expectations for pull requests.

## Getting started

1. Fork the repository and clone your fork.
2. Install the Rust toolchain (stable) and `cargo`.
3. Run the test suite:

```
cargo test
```

`cargo test` should pass on a clean checkout. If a test depends on a generated fixture that is not committed, the test will skip with a message pointing at the relevant `README.md` describing how to regenerate it.

## Snapshot harness fixture

The `snapshot_harness` crate loads a ledger fixture from `snapshot_harness/fixtures/`. If the fixture is missing, `cargo test -p snapshot_harness` will report the missing path and point you at `snapshot_harness/fixtures/README.md`, which documents the exact command to regenerate it.

## Pull requests

- Keep changes focused and scoped to the issue being addressed.
- Include `Closes #<issue_id>` in the PR description.
- Make sure `cargo test --all` passes before requesting review.
