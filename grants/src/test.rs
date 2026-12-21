#![cfg(test)]

use soroban_sdk::{testutils::Address as _, Address, Env};

use crate::{contract::GrantsContract, DataKey, GrantsError};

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
