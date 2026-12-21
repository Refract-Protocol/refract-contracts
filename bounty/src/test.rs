#![cfg(test)]

use soroban_sdk::{testutils::Ledger as _, Env};

use refract_interfaces::errors::BountyError;

use crate::disclosure;

fn make_env() -> Env {
    Env::default()
}

// ── #753: specific error when disclosure window has closed ───────────────────

#[test]
fn submit_disclosure_after_deadline_returns_window_closed_error() {
    let env = make_env();
    let reporter = soroban_sdk::Address::generate(&env);

    // Advance ledger past the deadline.
    let deadline: u64 = 1_000;
    env.ledger().with_mut(|li| {
        li.timestamp = deadline + 1;
    });

    let err = disclosure::submit_disclosure(&env, reporter, deadline).unwrap_err();
    assert_eq!(err, BountyError::DisclosureWindowClosed);
}

#[test]
fn submit_disclosure_before_deadline_succeeds() {
    let env = make_env();
    let reporter = soroban_sdk::Address::generate(&env);

    let deadline: u64 = 10_000;
    env.ledger().with_mut(|li| {
        li.timestamp = deadline - 1;
    });

    disclosure::submit_disclosure(&env, reporter, deadline).unwrap();
}

#[test]
fn submit_disclosure_at_exact_deadline_succeeds() {
    let env = make_env();
    let reporter = soroban_sdk::Address::generate(&env);

    let deadline: u64 = 5_000;
    env.ledger().with_mut(|li| {
        li.timestamp = deadline;
    });

    disclosure::submit_disclosure(&env, reporter, deadline).unwrap();
}
