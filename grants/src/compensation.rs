use soroban_sdk::{Address, Env};

use crate::{DataKey, GrantsError};

/// Fixed-point scale (1e7). All amounts are integers; no floats.
pub const SCALE: i128 = 10_000_000;

/// Claim compensation for `claimant` with the given `raw_amount`.
///
/// `raw_amount` is divided by `SCALE` to produce the settlement value.
/// Returns `Err(GrantsError::ZeroCompensation)` if the scaled result is zero,
/// checked before any state is written.
pub fn claim_compensation(
    env: &Env,
    claimant: Address,
    raw_amount: i128,
) -> Result<(), GrantsError> {
    let scaled = raw_amount / SCALE;
    if scaled == 0 {
        return Err(GrantsError::ZeroCompensation);
    }
    env.storage()
        .persistent()
        .set(&DataKey::Settlement(claimant), &scaled);
    Ok(())
}
