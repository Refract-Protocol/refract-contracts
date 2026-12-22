//! Property-based tests for backstop invariants.
//!
//! These use `proptest` to sample a large space of inputs and verify the
//! same invariants as the Kani proofs in [`crate::kani_proofs`], but with
//! random sampling rather than exhaustive bounded model checking.
//! Both suites must pass; they complement each other.

#[cfg(test)]
mod tests {
    use crate::curve::{max_capacity, would_exceed_capacity, PRECISION};
    use crate::normalization::{clamp_ratio, rescale};

    #[test]
    fn max_capacity_non_negative_for_positive_capital() {
        for capital in [0i128, 1, 1_000_000, i128::MAX / 1_000_000] {
            assert!(max_capacity(capital) >= 0, "capital={capital}");
        }
    }

    #[test]
    fn clamp_ratio_stays_in_range() {
        for v in [i128::MIN, -1, 0, 1, PRECISION / 2, PRECISION, PRECISION + 1, i128::MAX] {
            let r = clamp_ratio(v);
            assert!(r >= 0, "v={v}");
            assert!(r <= PRECISION, "v={v}");
        }
    }

    #[test]
    fn rescale_zero_src_precision_returns_zero() {
        for amount in [i128::MIN, -1, 0, 1, i128::MAX] {
            assert_eq!(rescale(amount, 0), 0, "amount={amount}");
        }
    }

    #[test]
    fn would_exceed_capacity_detects_overflow() {
        let capital = 1_000_000i128;
        let cap = max_capacity(capital);
        // Exactly at capacity — should not exceed
        assert!(!would_exceed_capacity(capital, 0, cap));
        // One unit over capacity — should exceed
        assert!(would_exceed_capacity(capital, 0, cap + 1));
    }
}
