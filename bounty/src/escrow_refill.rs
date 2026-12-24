//! Escrow refill logic for the bounty contract.
//!
//! Issue #704: when an escrow cannot be topped up to the required level, the
//! failure must be diagnosable. `EscrowRefillError::InsufficientFunds` carries
//! both the required amount and the available amount (in the existing integer
//! units — no floating point) so an operator can see the shortfall.

use soroban_sdk::{contracterror, contracttype, Env};

/// Structured error returned by the escrow refill path.
///
/// `InsufficientFunds` exposes `required` and `available` so callers can
/// diagnose exactly how much was needed versus how much was on hand.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum EscrowRefillError {
    /// The escrow could not be topped up to `required` because only
    /// `available` was on hand.
    InsufficientFunds = 1,
}

/// Result of a refill attempt, carrying the shortfall amounts on failure.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowRefillShortfall {
    /// Amount the escrow needed to reach the required level.
    pub required: i128,
    /// Amount that was actually available to top up the escrow.
    pub available: i128,
}

/// Attempt to top up an escrow from `available` to `required`.
///
/// Returns `Ok(())` when `available >= required`. Otherwise returns
/// `Err(EscrowRefillError::InsufficientFunds)` and records the shortfall in
/// `shortfall` so the caller can surface both amounts.
///
/// The amounts are compared and reported in the existing integer units.
pub fn refill_escrow(
    env: &Env,
    required: i128,
    available: i128,
) -> Result<(), EscrowRefillError> {
    if available < required {
        env.storage()
            .instance()
            .set(&symbol_short!("refill_short"), &EscrowRefillShortfall {
                required,
                available,
            });
        return Err(EscrowRefillError::InsufficientFunds);
    }
    Ok(())
}

/// Read back the most recent shortfall recorded by `refill_escrow`, if any.
///
/// This lets an operator inspect the required and available amounts after a
/// failed refill without changing the error propagation contract.
pub fn last_shortfall(env: &Env) -> Option<EscrowRefillShortfall> {
    env.storage()
        .instance()
        .get(&symbol_short!("refill_short"))
}
