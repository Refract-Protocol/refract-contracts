use soroban_sdk::{contract, contractimpl, Address, Env};

use crate::GrantsError;

#[contract]
pub struct GrantsContract;

#[contractimpl]
impl GrantsContract {
    /// Record a delegation from `delegator` to `delegate`.
    pub fn delegate(env: Env, delegator: Address, delegate: Address) -> Result<(), GrantsError> {
        crate::delegation::delegate(&env, delegator, delegate)
    }

    /// Remove the delegation from `delegator`.
    pub fn revoke(env: Env, delegator: Address) -> Result<(), GrantsError> {
        crate::delegation::revoke(&env, delegator)
    }

    /// Claim compensation for `claimant`.
    pub fn claim_compensation(
        env: Env,
        claimant: Address,
        raw_amount: i128,
    ) -> Result<(), GrantsError> {
        crate::compensation::claim_compensation(&env, claimant, raw_amount)
    }

    /// Create a licence for `holder` valid from `start` to `expiry`.
    pub fn create_licence(
        env: Env,
        holder: Address,
        start: u64,
        expiry: u64,
    ) -> Result<(), GrantsError> {
        crate::licensing::create_licence(&env, holder, start, expiry)
    }
}
