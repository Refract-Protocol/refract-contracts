use soroban_sdk::{Address, Env};

use crate::{DataKey, GrantsError};

/// Record a delegation from `delegator` to `delegate`.
///
/// Returns `Err(GrantsError::InvalidDelegation)` if `delegator == delegate`
/// (self-delegation), checked before any state is written.
pub fn delegate(env: &Env, delegator: Address, delegate: Address) -> Result<(), GrantsError> {
    if delegator == delegate {
        return Err(GrantsError::InvalidDelegation);
    }
    env.storage()
        .persistent()
        .set(&DataKey::Delegation(delegator), &delegate);
    Ok(())
}

/// Remove any existing delegation from `delegator`.
pub fn revoke(env: &Env, delegator: Address) -> Result<(), GrantsError> {
    env.storage()
        .persistent()
        .remove(&DataKey::Delegation(delegator));
    Ok(())
}
