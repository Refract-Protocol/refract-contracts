//! Backstop curve arithmetic.
//!
//! Computes the piecewise-linear backstop curve that determines how much
//! coverage the backstop can absorb given total capital `c` and outstanding
//! exposure `e`.  All values are integers scaled by `PRECISION`.

pub const PRECISION: i128 = 1_000_000;

/// Returns the maximum backstop capacity for a given capital amount.
///
/// The curve is linear: capacity = `capital * CAPACITY_RATIO / PRECISION`.
pub fn max_capacity(capital: i128) -> i128 {
    const CAPACITY_RATIO: i128 = 800_000; // 80 %
    capital * CAPACITY_RATIO / PRECISION
}

/// Returns `true` if adding `additional_exposure` to `current_exposure`
/// would exceed the backstop's capacity for `capital`.
pub fn would_exceed_capacity(capital: i128, current_exposure: i128, additional_exposure: i128) -> bool {
    current_exposure + additional_exposure > max_capacity(capital)
}
