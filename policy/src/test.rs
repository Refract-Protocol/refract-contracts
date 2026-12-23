#![cfg(test)]

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _},
    Address, Env, Symbol, TryFromVal,
};

const TEN_USDC: i128 = 100_000_000;

struct Fixture<'a> {
    env: Env,
    registry: RefractPolicyRegistryClient<'a>,
    admin: Address,
    pool: Address,
}

fn setup<'a>() -> Fixture<'a> {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let pool = Address::generate(&env);
    let id = env.register_contract(None, RefractPolicyRegistry);
    let registry = RefractPolicyRegistryClient::new(&env, &id);
    registry.initialize(&admin, &pool);

    Fixture {
        env,
        registry,
        admin,
        pool,
    }
}

fn registration(env: &Env, policy_id: u64, holder: &Address, ct: CoverageType) -> PolicyRegistration {
    PolicyRegistration {
        policy_id,
        holder: holder.clone(),
        coverage_type: ct,
        coverage_amount: TEN_USDC,
        premium: TEN_USDC / 100,
        expires_at: 9_999_999_999,
        rules: soroban_sdk::vec![env, 1u32],
    }
}

fn empty_rule_registration(env: &Env, policy_id: u64, holder: &Address, ct: CoverageType) -> PolicyRegistration {
    PolicyRegistration {
        policy_id,
        holder: holder.clone(),
        coverage_type: ct,
        coverage_amount: TEN_USDC,
        premium: TEN_USDC / 100,
        expires_at: 9_999_999_999,
        rules: soroban_sdk::Vec::new(env),
    }
}

#[test]
fn register_indexes_policy_per_holder() {
    let f = setup();
    let holder = Address::generate(&f.env);

    let id = f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 42, &holder, CoverageType::StablecoinDepeg),
    );
    assert_eq!(id, 42);

    let rec = f.registry.get_policy(&id);
    assert_eq!(rec.holder, holder);
    assert!(rec.is_active);

    let ids = f.registry.get_holder_policy_ids(&holder);
    assert_eq!(ids.len(), 1);
    assert_eq!(ids.get(0).unwrap(), 42);
}

#[test]
fn get_holder_active_policy_ids_excludes_deactivated_policies() {
    let f = setup();
    let holder = Address::generate(&f.env);

    f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );
    f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 2, &holder, CoverageType::MarketCrash),
    );

    // Both start active.
    let active = f.registry.get_holder_active_policy_ids(&holder);
    assert_eq!(active.len(), 2);

    f.registry.deactivate_policy(&f.pool, &1);

    let active = f.registry.get_holder_active_policy_ids(&holder);
    assert_eq!(active.len(), 1);
    assert_eq!(active.get(0).unwrap(), 2);
    // get_holder_policy_ids is unaffected — it's the full history, not just active.
    assert_eq!(f.registry.get_holder_policy_ids(&holder).len(), 2);
}

#[test]
fn get_holder_active_policy_ids_is_empty_for_an_unknown_holder() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    assert_eq!(f.registry.get_holder_active_policy_ids(&stranger).len(), 0);
}

#[test]
fn admin_may_register() {
    let f = setup();
    let holder = Address::generate(&f.env);
    let id = f.registry.register_policy(
        &f.admin,
        &registration(&f.env, 7, &holder, CoverageType::MarketCrash),
    );
    assert_eq!(id, 7);
}

#[test]
fn stranger_cannot_register() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    let holder = Address::generate(&f.env);
    // mock_all_auths satisfies require_auth, but the principal check still rejects.
    let res = f.registry.try_register_policy(
        &stranger,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );
    assert_eq!(res, Err(Ok(RegistryError::Unauthorized)));
}

#[test]
fn registering_a_duplicate_policy_id_is_rejected() {
    let f = setup();
    let holder = Address::generate(&f.env);
    f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );

    let other_holder = Address::generate(&f.env);
    let res = f.registry.try_register_policy(
        &f.pool,
        &registration(&f.env, 1, &other_holder, CoverageType::MarketCrash),
    );
    assert_eq!(res, Err(Ok(RegistryError::PolicyAlreadyExists)));
}

#[test]
fn deactivate_flips_active_flag() {
    let f = setup();
    let holder = Address::generate(&f.env);
    let id = f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );

    f.registry.deactivate_policy(&f.pool, &id);
    assert!(!f.registry.get_policy(&id).is_active);
}

#[test]
fn get_stats_tracks_total_and_active_policies_separately() {
    let f = setup();
    let holder = Address::generate(&f.env);
    f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );
    f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 2, &holder, CoverageType::MarketCrash),
    );

    let stats = f.registry.get_stats();
    assert_eq!(stats.get(Symbol::new(&f.env, "total_policies")).unwrap(), 2);
    assert_eq!(
        stats.get(Symbol::new(&f.env, "active_policies")).unwrap(),
        2
    );

    f.registry.deactivate_policy(&f.pool, &1);

    let stats = f.registry.get_stats();
    // total_policies is a historical count and doesn't drop on deactivation.
    assert_eq!(stats.get(Symbol::new(&f.env, "total_policies")).unwrap(), 2);
    assert_eq!(
        stats.get(Symbol::new(&f.env, "active_policies")).unwrap(),
        1
    );
}

#[test]
fn deactivating_an_already_inactive_policy_is_a_no_op() {
    let f = setup();
    let holder = Address::generate(&f.env);
    let id = f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );

    f.registry.deactivate_policy(&f.pool, &id);
    let before_events = f.env.events().all().len();
    let before_active = f
        .registry
        .get_stats()
        .get(Symbol::new(&f.env, "active_policies"))
        .unwrap();

    // Deactivating an already-inactive policy again must not double-emit
    // policy_deactivated or double-decrement ActivePolicies (which would
    // underflow, since it's already at 0 here).
    f.registry.deactivate_policy(&f.pool, &id);
    let after_events = f.env.events().all().len();
    let after_active = f
        .registry
        .get_stats()
        .get(Symbol::new(&f.env, "active_policies"))
        .unwrap();

    assert_eq!(after_events, before_events);
    assert_eq!(after_active, before_active);
}

#[test]
fn double_initialize_is_rejected() {
    let f = setup();
    let res = f.registry.try_initialize(&f.admin, &f.pool);
    assert_eq!(res, Err(Ok(RegistryError::AlreadyInitialized)));
}

#[test]
fn get_policy_rejects_unknown_id() {
    let f = setup();
    let res = f.registry.try_get_policy(&404u64);
    assert_eq!(res, Err(Ok(RegistryError::PolicyNotFound)));
}

#[test]
fn deactivate_rejects_unknown_id() {
    let f = setup();
    let res = f.registry.try_deactivate_policy(&f.pool, &404u64);
    assert_eq!(res, Err(Ok(RegistryError::PolicyNotFound)));
}

/// Repoint the trusted pool through the delayed propose/confirm flow (the
/// delay defaults to zero, so it can be confirmed immediately).
fn repoint_pool(f: &Fixture, admin: &Address, new_pool: &Address) {
    f.registry.propose_pool_contract(admin, new_pool);
    f.registry.confirm_pool_contract(admin);
}

/// Rotate the admin through the two-step propose/accept flow.
fn rotate_admin(f: &Fixture, new_admin: &Address) {
    f.registry.propose_admin(&f.admin, new_admin);
    f.registry.accept_admin(new_admin);
}

#[test]
fn repointing_pool_contract_changes_who_may_register_and_deactivate() {
    let f = setup();
    let new_pool = Address::generate(&f.env);

    repoint_pool(&f, &f.admin, &new_pool);

    // The old pool address has lost access...
    let holder = Address::generate(&f.env);
    let res = f.registry.try_register_policy(
        &f.pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );
    assert_eq!(res, Err(Ok(RegistryError::Unauthorized)));

    // ...and the new pool address has it.
    let id = f.registry.register_policy(
        &new_pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );
    assert_eq!(id, 1);
}

#[test]
fn propose_pool_contract_rejects_non_admin() {
    let f = setup();
    let new_pool = Address::generate(&f.env);
    // mock_all_auths satisfies require_auth, but the principal check still
    // rejects — and unlike register_policy/deactivate_policy, the current
    // pool address itself isn't privileged here either.
    let res = f.registry.try_propose_pool_contract(&f.pool, &new_pool);
    assert_eq!(res, Err(Ok(RegistryError::Unauthorized)));
}

#[test]
fn confirm_pool_contract_waits_for_the_delay() {
    let f = setup();
    let new_pool = Address::generate(&f.env);
    f.registry.set_pool_contract_change_delay(&f.admin, &100);
    f.registry.propose_pool_contract(&f.admin, &new_pool);

    let res = f.registry.try_confirm_pool_contract(&f.admin);
    assert_eq!(res, Err(Ok(RegistryError::PoolContractChangeNotReady)));
    assert_eq!(f.registry.pool_contract(), Some(f.pool.clone()));

    f.env.ledger().with_mut(|l| l.timestamp += 100);
    f.registry.confirm_pool_contract(&f.admin);
    assert_eq!(f.registry.pool_contract(), Some(new_pool));
    assert_eq!(f.registry.get_pending_pool_contract(), None);
}

#[test]
fn cancel_pool_contract_drops_the_pending_repoint() {
    let f = setup();
    let new_pool = Address::generate(&f.env);
    assert_eq!(
        f.registry.try_cancel_pool_contract(&f.admin),
        Err(Ok(RegistryError::NoPendingPoolContract))
    );
    f.registry.propose_pool_contract(&f.admin, &new_pool);
    f.registry.cancel_pool_contract(&f.admin);
    assert_eq!(
        f.registry.try_confirm_pool_contract(&f.admin),
        Err(Ok(RegistryError::NoPendingPoolContract))
    );
    assert_eq!(f.registry.get_pool_contract(), Some(f.pool.clone()));
}

#[test]
fn propose_pool_contract_emits_an_event() {
    let f = setup();
    let new_pool = Address::generate(&f.env);

    f.registry.propose_pool_contract(&f.admin, &new_pool);
    assert_eq!(f.env.events().all().len(), 1);
}

#[test]
fn admin_rotation_moves_who_can_call_admin_gated_functions() {
    let f = setup();
    let new_admin = Address::generate(&f.env);

    rotate_admin(&f, &new_admin);

    // The old admin has lost access...
    let new_pool = Address::generate(&f.env);
    let res = f.registry.try_propose_pool_contract(&f.admin, &new_pool);
    assert_eq!(res, Err(Ok(RegistryError::Unauthorized)));

    // ...and the new admin has it.
    repoint_pool(&f, &new_admin, &new_pool);
}

#[test]
fn propose_admin_rejects_non_admin() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    // The pool contract isn't privileged for admin rotation either.
    let res = f.registry.try_propose_admin(&f.pool, &new_admin);
    assert_eq!(res, Err(Ok(RegistryError::Unauthorized)));
}

#[test]
fn accept_admin_requires_the_proposed_address() {
    let f = setup();
    let new_admin = Address::generate(&f.env);
    let stranger = Address::generate(&f.env);
    assert_eq!(
        f.registry.try_accept_admin(&new_admin),
        Err(Ok(RegistryError::NoPendingAdmin))
    );
    f.registry.propose_admin(&f.admin, &new_admin);
    assert_eq!(
        f.registry.try_accept_admin(&stranger),
        Err(Ok(RegistryError::Unauthorized))
    );
}

#[test]
fn admin_rotation_emits_an_event_per_step() {
    let f = setup();
    let new_admin = Address::generate(&f.env);

    f.registry.propose_admin(&f.admin, &new_admin);
    let after_propose = f.env.events().all().len();
    assert_eq!(after_propose, 1);
    f.registry.accept_admin(&new_admin);
    assert_eq!(f.env.events().all().len(), after_propose + 1);
}

#[test]
fn admin_reflects_the_initialized_admin_and_tracks_rotation() {
    let f = setup();
    assert_eq!(f.registry.admin(), Some(f.admin.clone()));

    let new_admin = Address::generate(&f.env);
    rotate_admin(&f, &new_admin);
    assert_eq!(f.registry.admin(), Some(new_admin));
}

#[test]
fn admin_is_none_before_initialize() {
    let env = Env::default();
    env.mock_all_auths();
    let id = env.register_contract(None, RefractPolicyRegistry);
    let registry = RefractPolicyRegistryClient::new(&env, &id);
    assert_eq!(registry.admin(), None);
}

#[test]
fn pool_contract_reflects_initialize_and_tracks_repointing() {
    let f = setup();
    assert_eq!(f.registry.pool_contract(), Some(f.pool.clone()));

    let new_pool = Address::generate(&f.env);
    repoint_pool(&f, &f.admin, &new_pool);
    assert_eq!(f.registry.pool_contract(), Some(new_pool));
}

#[test]
fn test_adversarial_direct_registry_access_bypassing_pool() {
    let f = setup();
    let stranger = Address::generate(&f.env);
    let policy_id = 8888u64;
    let reg = registration(&f.env, policy_id, &stranger, CoverageType::StablecoinDepeg);

    // Stranger cannot register a policy directly
    let res = f.registry.try_register_policy(&stranger, &reg);
    assert_eq!(res, Err(Ok(RegistryError::Unauthorized)));

    // Stranger cannot deactivate a policy directly
    let res_deact = f.registry.try_deactivate_policy(&stranger, &policy_id);
    assert_eq!(res_deact, Err(Ok(RegistryError::Unauthorized)));

    // Admin can register directly without pool involvement
    f.registry.register_policy(&f.admin, &reg);
    assert!(f.registry.get_policy(&policy_id).is_active);

    // Duplicate registration under same policy_id by admin is strictly rejected
    let res_dup = f.registry.try_register_policy(&f.admin, &reg);
    assert_eq!(res_dup, Err(Ok(RegistryError::PolicyAlreadyExists)));
}

#[test]
fn test_systematic_policy_event_topics_and_payloads() {
    let f = setup();
    let contract_id = f.registry.address.clone();

    // 1. register: topics (policy_registered, policy_id), data (coverage_type, coverage_amount)
    let holder = Address::generate(&f.env);
    let policy_id = 999u64;
    f.registry.register_policy(
        &f.pool,
        &registration(&f.env, policy_id, &holder, CoverageType::MarketCrash),
    );
    let events = f.env.events().all();
    assert_eq!(events.len(), 1);
    let (addr, topics, data) = events.last().unwrap();
    assert_eq!(addr, contract_id);
    let topic_0 = Symbol::try_from_val(&f.env, &topics.get(0).unwrap()).unwrap();
    let topic_1 = u64::try_from_val(&f.env, &topics.get(1).unwrap()).unwrap();
    assert_eq!(topic_0, Symbol::new(&f.env, "policy_registered"));
    assert_eq!(topic_1, policy_id);
    let (ct, ca) = <(u32, i128)>::try_from_val(&f.env, &data).unwrap();
    assert_eq!(ct, CoverageType::MarketCrash as u32);
    assert_eq!(ca, TEN_USDC);

    // 2. deactivate: topics (policy_deactivated, policy_id)
    let before = f.env.events().all().len();
    f.registry.deactivate_policy(&f.pool, &policy_id);
    let events = f.env.events().all();
    assert_eq!(events.len(), before + 1);
    let (addr, topics, _data) = events.last().unwrap();
    assert_eq!(addr, contract_id);
    let topic_0 = Symbol::try_from_val(&f.env, &topics.get(0).unwrap()).unwrap();
    let topic_1 = u64::try_from_val(&f.env, &topics.get(1).unwrap()).unwrap();
    assert_eq!(topic_0, Symbol::new(&f.env, "policy_deactivated"));
    assert_eq!(topic_1, policy_id);

    // 3. propose_admin: topics (admin_proposed,), data (new_admin,)
    let new_admin = Address::generate(&f.env);
    f.registry.propose_admin(&f.admin, &new_admin);
    let (_, topics, data) = f.env.events().all().last().unwrap();
    let topic_0 = Symbol::try_from_val(&f.env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic_0, Symbol::new(&f.env, "admin_proposed"));
    let (payload_admin,) = <(Address,)>::try_from_val(&f.env, &data).unwrap();
    assert_eq!(payload_admin, new_admin);

    // 4. confirm_pool_contract: topics (pool_contract_confirmed,), data new_pool
    let new_pool = Address::generate(&f.env);
    f.registry.propose_pool_contract(&f.admin, &new_pool);
    f.registry.confirm_pool_contract(&f.admin);
    let (_, topics, data) = f.env.events().all().last().unwrap();
    let topic_0 = Symbol::try_from_val(&f.env, &topics.get(0).unwrap()).unwrap();
    assert_eq!(topic_0, Symbol::new(&f.env, "pool_contract_confirmed"));
    let payload_pool = Address::try_from_val(&f.env, &data).unwrap();
    assert_eq!(payload_pool, new_pool);
}

#[test]
fn test_policy_registry_wasm_artifact_lifecycle() {
    let env = Env::default();
    env.mock_all_auths();

    let admin = Address::generate(&env);
    let pool = Address::generate(&env);
    let reg_id = env.register_contract(None, RefractPolicyRegistry);
    let reg = RefractPolicyRegistryClient::new(&env, &reg_id);

    reg.initialize(&admin, &pool);
    assert_eq!(reg.admin(), Some(admin));
    assert_eq!(reg.pool_contract(), Some(pool));
}

#[test]
fn test_spec_policy_registry_interface_and_error_snapshot() {
    // Pin RegistryError discriminants
    assert_eq!(RegistryError::AlreadyInitialized as u32, 1);
    assert_eq!(RegistryError::NotInitialized as u32, 2);
    assert_eq!(RegistryError::Unauthorized as u32, 3);
    assert_eq!(RegistryError::PolicyNotFound as u32, 4);
    assert_eq!(RegistryError::PolicyAlreadyExists as u32, 5);
    assert_eq!(RegistryError::NoPendingPoolContract as u32, 6);
    assert_eq!(RegistryError::PoolContractChangeNotReady as u32, 7);
    assert_eq!(RegistryError::NoPendingAdmin as u32, 8);

    // Pin CoverageType variants and discriminants
    assert_eq!(CoverageType::StablecoinDepeg as u32, 0);
    assert_eq!(CoverageType::MarketCrash as u32, 1);
    assert_eq!(CoverageType::LiquidationShield as u32, 2);
    assert_eq!(CoverageType::SmartContractRisk as u32, 3);
    assert_eq!(CoverageType::FlightDelay as u32, 4);

    // Pin PolicyRegistration layout
    let env = Env::default();
    let holder = Address::generate(&env);
    let reg = PolicyRegistration {
        policy_id: 1,
        holder: holder.clone(),
        coverage_type: CoverageType::StablecoinDepeg,
        coverage_amount: 100_000_000,
        premium: 1_000_000,
        expires_at: 1_800_000_000,
        rules: soroban_sdk::vec![&env, 1u32],
    };
    assert_eq!(reg.policy_id, 1);
    assert_eq!(reg.coverage_amount, 100_000_000);
    assert_eq!(reg.premium, 1_000_000);
    assert_eq!(reg.expires_at, 1_800_000_000);

    // Pin PolicyRecord layout
    let record = PolicyRecord {
        policy_id: 1,
        holder,
        coverage_type: CoverageType::StablecoinDepeg,
        coverage_amount: 100_000_000,
        premium: 1_000_000,
        expires_at: 1_800_000_000,
        is_active: true,
        created_at: 1_700_000_000,
        rules: soroban_sdk::vec![&env, 1u32],
    };
    assert_eq!(record.policy_id, 1);
    assert!(record.is_active);
}

// ─── Issue #25: Per-holder indexing growth tests ──────────────────────────────

#[test]
fn test_per_holder_indexing_unbounded_growth_boundary() {
    let env = Env::default();
    env.mock_all_auths();
    let admin = Address::generate(&env);
    let pool = Address::generate(&env);
    let id = env.register_contract(None, RefractPolicyRegistry);
    let registry = RefractPolicyRegistryClient::new(&env, &id);
    registry.initialize(&admin, &pool);

    let holder = Address::generate(&env);
    for i in 1..=50 {
        let reg = PolicyRegistration {
            policy_id: 80_000 + i,
            holder: holder.clone(),
            coverage_type: CoverageType::StablecoinDepeg,
            coverage_amount: 1_000_000,
            premium: 10_000,
            expires_at: 20_000_000,
            rules: soroban_sdk::vec![&env, 1u32],
        };
        registry.register_policy(&pool, &reg);
    }
    let ids = registry.get_holder_active_policy_ids(&holder);
    assert_eq!(ids.len(), 50);
}

#[test]
fn get_policy_returns_the_requested_policy_among_several() {
    let f = setup();
    let a = Address::generate(&f.env);
    let b = Address::generate(&f.env);
    f.registry
        .register_policy(&f.pool, &registration(&f.env, 1, &a, CoverageType::StablecoinDepeg));
    f.registry
        .register_policy(&f.pool, &registration(&f.env, 2, &b, CoverageType::StablecoinDepeg));
    f.registry
        .register_policy(&f.pool, &registration(&f.env, 3, &a, CoverageType::StablecoinDepeg));

    let rec = f.registry.get_policy(&2);
    assert_eq!(rec.holder, b);
    assert_eq!(f.registry.get_policy(&3).holder, a);
    assert_eq!(f.registry.get_policy(&1).holder, a);
}

// ─── Issue #778: empty rule set must be rejected ──────────────────────────────

#[test]
fn registering_policy_with_empty_rule_set_is_rejected() {
    let f = setup();
    let holder = Address::generate(&f.env);

    // An empty rule set must be rejected with InvalidPolicy (#778).
    let res = f.registry.try_register_policy(
        &f.pool,
        &empty_rule_registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );
    assert_eq!(res, Err(Ok(RegistryError::InvalidPolicy)));

    // Confirm no record was stored.
    let stored = f.registry.try_get_policy(&1);
    assert_eq!(stored, Err(Ok(RegistryError::PolicyNotFound)));

    // A non-empty rule set must still succeed.
    let id = f.registry.register_policy(
        &f.pool,
        &registration(&f.env, 1, &holder, CoverageType::StablecoinDepeg),
    );
    assert_eq!(id, 1);
    assert!(f.registry.get_policy(&1).is_active);
}
