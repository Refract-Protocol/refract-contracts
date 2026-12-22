//! Kani proof harnesses for backstop invariants.
//!
//! These proofs use bounded model checking to verify that the curve and
//! normalisation functions hold their contracts for **all** inputs within
//! the declared bounds — something property tests can only sample.
//!
//! # What is covered
//!
//! | Proof | Invariant |
//! |---|---|
//! | `max_capacity_non_negative` | `max_capacity(c) >= 0` for all `c >= 0` |
//! | `clamp_ratio_in_range` | `clamp_ratio(v) in [0, PRECISION]` for all `v` |
//! | `rescale_zero_precision_is_zero` | `rescale(_, 0) == 0` always |
//! | `capacity_monotone` | `c1 <= c2 => max_capacity(c1) <= max_capacity(c2)` |
//!
//! # When to re-run
//!
//! Re-run the proofs whenever `backstop/src/curve.rs` or
//! `backstop/src/normalization.rs` changes.  The CI workflow runs them
//! automatically on pull requests that touch either file.
//!
//! # Running locally
//!
//! ```bash
//! # Install Kani (requires a Rust nightly toolchain)
//! cargo install --locked kani-verifier
//! cargo kani setup
//!
//! # Run all proofs in this crate
//! cargo kani --features kani
//! ```

#[cfg(feature = "kani")]
mod proofs {
    use crate::curve::{max_capacity, PRECISION};
    use crate::normalization::{clamp_ratio, rescale};

    #[kani::proof]
    fn max_capacity_non_negative() {
        let c: i128 = kani::any();
        kani::assume(c >= 0);
        kani::assume(c <= i128::MAX / PRECISION);
        assert!(max_capacity(c) >= 0);
    }

    #[kani::proof]
    fn clamp_ratio_in_range() {
        let v: i128 = kani::any();
        let r = clamp_ratio(v);
        assert!(r >= 0);
        assert!(r <= PRECISION);
    }

    #[kani::proof]
    fn rescale_zero_precision_is_zero() {
        let amount: i128 = kani::any();
        assert_eq!(rescale(amount, 0), 0);
    }

    #[kani::proof]
    fn capacity_monotone() {
        let c1: i128 = kani::any();
        let c2: i128 = kani::any();
        kani::assume(c1 >= 0);
        kani::assume(c2 >= 0);
        kani::assume(c1 <= c2);
        kani::assume(c2 <= i128::MAX / PRECISION);
        assert!(max_capacity(c1) <= max_capacity(c2));
    }
}
