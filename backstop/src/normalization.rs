//! Value normalisation helpers for backstop inputs.
//!
//! Oracle values and coverage amounts arrive in different units; these
//! helpers bring them onto a common `PRECISION`-scaled integer basis before
//! they are fed into the curve arithmetic.

use crate::curve::PRECISION;

/// Clamp `value` into `[0, PRECISION]`, representing a fraction in [0, 1].
pub fn clamp_ratio(value: i128) -> i128 {
    value.max(0).min(PRECISION)
}

/// Scale an amount expressed in `src_precision` to `PRECISION`.
pub fn rescale(amount: i128, src_precision: i128) -> i128 {
    if src_precision == 0 {
        return 0;
    }
    amount * PRECISION / src_precision
}
