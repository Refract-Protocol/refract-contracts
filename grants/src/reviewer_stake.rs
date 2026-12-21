use refract_interfaces::errors::GrantsError;
use soroban_sdk::{Address, Env};

use crate::storage::DataKey;

pub fn deposit_stake(env: &Env, reviewer: Address, amount: i128) -> Result<(), GrantsError> {
    if amount <= 0 {
        return Err(GrantsError::InvalidInput);
    }
    let current: i128 = env
        .storage()
        .persistent()
        .get(&DataKey::ReviewerStake(reviewer.clone()))
        .unwrap_or(0);
    env.storage()
        .persistent()
        .set(&DataKey::ReviewerStake(reviewer), &(current + amount));
    Ok(())
}

pub fn unstake(env: &Env, reviewer: Address, amount: i128) -> Result<(), GrantsError> {
    if amount <= 0 {
        return Err(GrantsError::InvalidInput);
    }
    let current: i128 = env
        .storage()
        .persistent()
        .get(&DataKey::ReviewerStake(reviewer.clone()))
        .unwrap_or(0);
    // Issue #751 fix: guard against underflow before mutating storage.
    if amount > current {
        return Err(GrantsError::InsufficientStake);
    }
    env.storage()
        .persistent()
        .set(&DataKey::ReviewerStake(reviewer), &(current - amount));
    Ok(())
}

pub fn get_stake(env: &Env, reviewer: Address) -> i128 {
    env.storage()
        .persistent()
        .get(&DataKey::ReviewerStake(reviewer))
        .unwrap_or(0)
}
