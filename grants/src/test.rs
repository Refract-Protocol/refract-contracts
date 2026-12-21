#![cfg(test)]

use soroban_sdk::{testutils::Address as _, Address, Env};

use crate::{
    compensation::SCALE, contract::GrantsContract, DataKey, GrantsError,
};

// ── #747: self-delegation ─────────────────────────────────────────────────────

#[test]
fn self_delegation_is_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, GrantsContract);

    let delegator = Address::generate(&env);

    let result = env.as_contract(&contract_id, || {
        crate::delegation::delegate(&env, delegator.clone(), delegator.clone())
    });
    assert_eq!(result, Err(GrantsError::InvalidDelegation));

    // No delegation must have been written.
    let stored: Option<Address> = env.as_contract(&contract_id, || {
        env.storage()
            .persistent()
            .get(&DataKey::Delegation(delegator.clone()))
    });
    assert!(stored.is_none());
}

// ── #749: sub-threshold compensation ─────────────────────────────────────────

#[test]
fn sub_threshold_claim_returns_error() {
    let env = Env::default();
    env.mock_all_auths();
    let contract_id = env.register_contract(None, GrantsContract);

    let claimant = Address::generate(&env);
    // raw_amount is one below SCALE, so raw_amount / SCALE == 0.
    let raw_amount = SCALE - 1;

    let result = env.as_contract(&contract_id, || {
        crate::compensation::claim_compensation(&env, claimant.clone(), raw_amount)
    });
    assert_eq!(result, Err(GrantsError::ZeroCompensation));

    // No settlement must have been written.
    let stored: Option<i128> = env.as_contract(&contract_id, || {
        env.storage()
            .persistent()
            .get(&DataKey::Settlement(claimant.clone()))
    });
    assert!(stored.is_none());
}
