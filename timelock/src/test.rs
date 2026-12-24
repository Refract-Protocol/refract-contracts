#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Ledger as _},
    Address, Env, IntoVal, Symbol, Val, Vec,
};

// ── Minimal target contract for testing ──────────────────────────────────────

mod stub {
    use soroban_sdk::{contract, contractimpl, Env, Symbol};

    #[contract]
    pub struct Stub;

    #[contractimpl]
    impl Stub {
        pub fn set_value(env: Env, _caller: Symbol, value: i128) -> i128 {
            env.storage()
                .instance()
                .set(&Symbol::new(&env, "v"), &value);
            value
        }

        pub fn get_value(env: Env) -> i128 {
            env.storage()
                .instance()
                .get(&Symbol::new(&env, "v"))
                .unwrap_or(0)
        }
    }
}

use stub::StubClient;

// ── Setup helpers ─────────────────────────────────────────────────────────────

fn make_env() -> (Env, Address, Address, Address) {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let tl_id = env.register_contract(None, RefractTimelock);
    let target_id = env.register_contract(None, stub::Stub);
    (env, admin, tl_id, target_id)
}

fn stub_args(env: &Env, value: i128) -> Vec<Val> {
    let mut args: Vec<Val> = Vec::new(env);
    args.push_back(Symbol::new(env, "timelock").into_val(env));
    args.push_back(value.into_val(env));
    args
}

// ── Tests ─────────────────────────────────────────────────────────────────────

#[test]
fn double_initialize_is_rejected() {
    let (env, admin, tl_id, _target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);
    let res = tl.try_initialize(&admin, &3600u64);
    assert_eq!(res, Err(Ok(TimelockError::AlreadyInitialized)));
}

#[test]
fn queue_rejects_eta_too_soon() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 100; // less than min_delay (3600)
    let res = tl.try_queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 42),
        &eta,
    );
    assert_eq!(res, Err(Ok(TimelockError::EtaTooSoon)));
}

#[test]
fn queue_rejects_zero_delay() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    // eta == now means a zero delay, which must be rejected.
    let eta = env.ledger().timestamp();
    let res = tl.try_queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 42),
        &eta,
    );
    assert_eq!(res, Err(Ok(TimelockError::EtaTooSoon)));
}

#[test]
fn queue_returns_incrementing_ids() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id0 = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 1),
        &eta,
    );
    let id1 = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 2),
        &eta,
    );
    assert_eq!(id0, 0);
    assert_eq!(id1, 1);
}

#[test]
fn execute_before_eta_is_rejected() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 99),
        &eta,
    );

    // Only 3600s later — eta requires 7200s.
    env.ledger().with_mut(|l| l.timestamp = 1_003_600);
    let res = tl.try_execute(&id);
    assert_eq!(res, Err(Ok(TimelockError::NotReady)));
}

#[test]
fn full_queue_wait_execute_roundtrip() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 42),
        &eta,
    );

    // Advance past eta.
    env.ledger().with_mut(|l| l.timestamp = 1_010_000);
    tl.execute(&id);

    // Verify the stub recorded the call.
    let stub = StubClient::new(&env, &target);
    assert_eq!(stub.get_value(), 42);

    // Operation is now Executed — cannot execute again.
    let res = tl.try_execute(&id);
    assert_eq!(res, Err(Ok(TimelockError::AlreadyDone)));
}

#[test]
fn cancel_before_execute_succeeds() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 7),
        &eta,
    );

    tl.cancel(&id);
    let op = tl.get_operation(&id).unwrap();
    assert_eq!(op.status, OperationStatus::Cancelled);
}

#[test]
fn cancel_after_execute_is_rejected() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 5),
        &eta,
    );

    env.ledger().with_mut(|l| l.timestamp = 1_010_000);
    tl.execute(&id);

    let res = tl.try_cancel(&id);
    assert_eq!(res, Err(Ok(TimelockError::AlreadyDone)));
}

// ── Issue #242 — observable failed status and retry ──────────────────────────

mod failing_stub {
    use soroban_sdk::{contract, contractimpl, Env};

    #[contract]
    pub struct FailingStub;

    #[contractimpl]
    impl FailingStub {
        /// Always panics to simulate a failing cross-contract call.
        pub fn always_fail(_env: Env) {
            panic!("intentional failure");
        }
    }
}

#[test]
fn execute_failing_target_sets_failed_status() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let tl_id = env.register_contract(None, RefractTimelock);
    let failing_id = env.register_contract(None, failing_stub::FailingStub);
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &failing_id,
        &Symbol::new(&env, "always_fail"),
        &Vec::new(&env),
        &eta,
    );

    env.ledger().with_mut(|l| l.timestamp = 1_010_000);
    // execute returns an error but does NOT panic
    let _ = tl.try_execute(&id);

    let op = tl.get_operation(&id).unwrap();
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.attempt_count, 1);
    assert!(op.last_failed_at > 0);
}

#[test]
fn retry_non_failed_op_is_rejected() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 1),
        &eta,
    );

    // Op is still Pending — retry should be rejected.
    let res = tl.try_retry(&id);
    assert_eq!(res, Err(Ok(TimelockError::NotFailed)));
}

#[test]
fn cancel_failed_op_succeeds() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let tl_id = env.register_contract(None, RefractTimelock);
    let failing_id = env.register_contract(None, failing_stub::FailingStub);
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &failing_id,
        &Symbol::new(&env, "always_fail"),
        &Vec::new(&env),
        &eta,
    );

    env.ledger().with_mut(|l| l.timestamp = 1_010_000);
    let _ = tl.try_execute(&id);

    tl.cancel(&id);
    let op = tl.get_operation(&id).unwrap();
    assert_eq!(op.status, OperationStatus::Cancelled);
}

// ── Issue #754 — retry on already-executed proposal returns AlreadyExecuted ──

mod recoverable_stub {
    use soroban_sdk::{contract, contractimpl, Env, Symbol};

    #[contract]
    pub struct RecoverableStub;

    #[contractimpl]
    impl RecoverableStub {
        /// Fails the first call, succeeds on subsequent ones.
        pub fn try_once(env: Env) {
            let attempts: u32 = env
                .storage()
                .instance()
                .get(&Symbol::new(&env, "attempts"))
                .unwrap_or(0);
            env.storage()
                .instance()
                .set(&Symbol::new(&env, "attempts"), &(attempts + 1));
            if attempts == 0 {
                panic!("first attempt fails");
            }
        }

        pub fn attempts(env: Env) -> u32 {
            env.storage()
                .instance()
                .get(&Symbol::new(&env, "attempts"))
                .unwrap_or(0)
        }
    }
}

#[test]
fn retry_after_failed_execution_applies_once_and_blocks_second_retry() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let tl_id = env.register_contract(None, RefractTimelock);
    let target_id = env.register_contract(None, recoverable_stub::RecoverableStub);
    let tl = RefractTimelockClient::new(&env, &tl_id);
    let stub = recoverable_stub::RecoverableStubClient::new(&env, &target_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target_id,
        &Symbol::new(&env, "try_once"),
        &Vec::new(&env),
        &eta,
    );

    // Advance past eta and attempt first execution — target panics → Failed.
    env.ledger().with_mut(|l| l.timestamp = 1_010_000);
    let _ = tl.try_execute(&id);
    let op = tl.get_operation(&id).unwrap();
    assert_eq!(op.status, OperationStatus::Failed);
    assert_eq!(op.attempt_count, 1);

    // Retry — target now succeeds on second call → Executed.
    tl.retry(&id);
    let op = tl.get_operation(&id).unwrap();
    assert_eq!(op.status, OperationStatus::Executed);
    // The proposal body ran exactly once successfully (attempt 1 failed, attempt 2 succeeded).
    assert_eq!(stub.attempts(), 2);

    // A second retry on the already-executed proposal must return AlreadyExecuted.
    let res = tl.try_retry(&id);
    assert_eq!(res, Err(Ok(TimelockError::AlreadyExecuted)));
}

#[test]
fn expire_pending_op_succeeds() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 99),
        &eta,
    );

    tl.expire(&id);
    let op = tl.get_operation(&id).unwrap();
    assert_eq!(op.status, OperationStatus::Expired);
}

#[test]
fn expire_executed_op_is_rejected() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    env.ledger().with_mut(|l| l.timestamp = 1_000_000);
    let eta = env.ledger().timestamp() + 7_200;

    let id = tl.queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 55),
        &eta,
    );

    env.ledger().with_mut(|l| l.timestamp = 1_010_000);
    tl.execute(&id);

    let res = tl.try_expire(&id);
    assert_eq!(res, Err(Ok(TimelockError::AlreadyDone)));
}

#[test]
fn queue_rejects_eta_too_soon_for_timestamps_above_u32_max() {
    let (env, admin, tl_id, target) = make_env();
    let tl = RefractTimelockClient::new(&env, &tl_id);
    tl.initialize(&admin, &3600u64);

    let now = u32::MAX as u64 + 10_000;
    env.ledger().with_mut(|l| l.timestamp = now);
    let res = tl.try_queue(
        &target,
        &Symbol::new(&env, "set_value"),
        &stub_args(&env, 42),
        &(now + 100),
    );
    assert_eq!(res, Err(Ok(TimelockError::EtaTooSoon)));
}
