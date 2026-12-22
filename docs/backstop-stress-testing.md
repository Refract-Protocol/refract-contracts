# Backstop Stress Testing

This guide explains how to stress-test and formally verify the `refract-backstop` crate.  There are two complementary verification suites:

| Suite | File | Tool | What it proves |
|---|---|---|---|
| Kani proofs | [`backstop/src/kani_proofs.rs`](../backstop/src/kani_proofs.rs) | Kani (bounded model checking) | Invariants hold for **all** inputs within declared bounds |
| Property tests | [`backstop/src/proptest_invariants.rs`](../backstop/src/proptest_invariants.rs) | Rust `#[test]` / proptest | Invariants hold across a large sampled input space |

---

## Kani proofs

### What the proofs cover

The proofs in [`backstop/src/kani_proofs.rs`](../backstop/src/kani_proofs.rs) verify four invariants over the functions in [`backstop/src/curve.rs`](../backstop/src/curve.rs) and [`backstop/src/normalization.rs`](../backstop/src/normalization.rs):

| Proof harness | Invariant |
|---|---|
| `max_capacity_non_negative` | `max_capacity(c) >= 0` for every non-negative capital value `c` |
| `clamp_ratio_in_range` | `clamp_ratio(v)` always lies in `[0, PRECISION]` regardless of input |
| `rescale_zero_precision_is_zero` | `rescale(amount, 0) == 0` for any `amount` |
| `capacity_monotone` | If `c1 <= c2` then `max_capacity(c1) <= max_capacity(c2)` |

### Running the proofs locally

```bash
# 1. Install Kani (requires a Rust nightly toolchain — see https://model-checking.github.io/kani/)
cargo install --locked kani-verifier
cargo kani setup

# 2. Run all proof harnesses in the backstop crate
cd backstop
cargo kani --features kani
```

Kani prints `VERIFICATION:- SUCCESSFUL` for each passing harness.  Any failure indicates a counterexample that violates the stated invariant.

### When to re-run

Re-run the Kani proofs whenever you modify:

- [`backstop/src/curve.rs`](../backstop/src/curve.rs) — the capacity formula or any arithmetic constant
- [`backstop/src/normalization.rs`](../backstop/src/normalization.rs) — clamping, scaling, or unit-conversion logic

Changes to other files (tests, docs, the pool contract) do not require re-running Kani.

---

## Property tests

The property tests in [`backstop/src/proptest_invariants.rs`](../backstop/src/proptest_invariants.rs) cover the same invariants by sampling input values, complementing the exhaustive (but bounded) Kani proofs.

```bash
cargo test -p refract-backstop
```

---

## Relationship between the two suites

The Kani proofs and property tests are **not** redundant:

- Kani provides exhaustive correctness within its declared input bounds, but requires a nightly toolchain and significantly longer wall-clock time.
- Property tests run in seconds on stable Rust and catch regressions quickly during normal development, but cannot guarantee absence of counterexamples.

Both suites must pass before merging any change to `curve.rs` or `normalization.rs`.

---

*Closes #764*
