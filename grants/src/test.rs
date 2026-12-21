#![cfg(test)]

use soroban_sdk::{Env, String};

use refract_interfaces::errors::GrantsError;

use crate::{consistency, programs, reviewer_stake, storage::DataKey};

fn make_env() -> Env {
    Env::default()
}

// ── #750: reject empty and whitespace-only program names ─────────────────────

#[test]
fn register_program_rejects_empty_name() {
    let env = make_env();
    let name = String::from_str(&env, "");
    let err = programs::register_program(&env, 1, name).unwrap_err();
    assert_eq!(err, GrantsError::InvalidInput);
}

#[test]
fn register_program_rejects_whitespace_only_name() {
    let env = make_env();
    let name = String::from_str(&env, "   ");
    let err = programs::register_program(&env, 2, name).unwrap_err();
    assert_eq!(err, GrantsError::InvalidInput);
}

#[test]
fn register_program_accepts_valid_name() {
    let env = make_env();
    let name = String::from_str(&env, "My Program");
    programs::register_program(&env, 3, name).unwrap();
}

// ── #751: reviewer stake underflow guard ────────────────────────────────────

#[test]
fn unstake_more_than_deposited_returns_error_and_leaves_balance_unchanged() {
    let env = make_env();
    let reviewer = soroban_sdk::Address::generate(&env);

    // Deposit 100.
    reviewer_stake::deposit_stake(&env, reviewer.clone(), 100).unwrap();

    // Attempt to unstake 101 — one more than the recorded balance.
    let err = reviewer_stake::unstake(&env, reviewer.clone(), 101).unwrap_err();
    assert_eq!(err, GrantsError::InsufficientStake);

    // Balance must be unchanged.
    let balance = reviewer_stake::get_stake(&env, reviewer);
    assert_eq!(balance, 100);
}

#[test]
fn unstake_exact_balance_succeeds() {
    let env = make_env();
    let reviewer = soroban_sdk::Address::generate(&env);
    reviewer_stake::deposit_stake(&env, reviewer.clone(), 50).unwrap();
    reviewer_stake::unstake(&env, reviewer.clone(), 50).unwrap();
    assert_eq!(reviewer_stake::get_stake(&env, reviewer), 0);
}

// ── #752: consistency mismatch must not return Ok ───────────────────────────

#[test]
fn consistency_check_returns_error_on_mismatch() {
    let env = make_env();

    // Set divergent counts.
    env.storage()
        .instance()
        .set(&DataKey::ProgramCount, &5u64);
    env.storage()
        .instance()
        .set(&DataKey::StoredProgramCount, &3u64);

    let err = consistency::check(&env).unwrap_err();
    assert_eq!(err, GrantsError::ConsistencyMismatch);
}

#[test]
fn consistency_check_returns_ok_when_counts_match() {
    let env = make_env();

    env.storage()
        .instance()
        .set(&DataKey::ProgramCount, &4u64);
    env.storage()
        .instance()
        .set(&DataKey::StoredProgramCount, &4u64);

    consistency::check(&env).unwrap();
}
