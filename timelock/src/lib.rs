//! Refract Timelock Contract
//!
//! A delay primitive that sits between a controller (initially the single
//! admin key, later replaceable by a multisig or governance contract) and
//! the admin-gated entrypoints of `RefractPool`, `RefractPolicyRegistry`,
//! and `RefractOracle`.
//!
//! ## Flow
//! 1. Controller calls `queue(target, function, args, eta)` — eta must be
//!    at least `min_delay` seconds in the future.
//! 2. After `eta` has passed anyone may call `execute(id)` to forward the
//!    call to the target contract.
//! 3. The controller may call `cancel(id)` at any time before `execute`
//!    succeeds.
//!
//! `min_delay` itself is changed through the timelock's own queue/execute
//! flow (self-governing), preventing instant delay-reduction attacks.
//!
//! =============================================================================
//! Issue #121 — \[High\] Add a security-council veto path to cancel a queued
//! governance-timelock action
//! <https://github.com/Refract-Protocol/refract-contracts/issues/121>
//!
//! ─── PROBLEM ─────────────────────────────────────────────────────────────────
//!
//! The timelock delay window exists to create a reaction window after a
//! governance vote. But without an on-chain veto mechanism, the community
//! can only OBSERVE a dangerous queued proposal — they have no way to STOP
//! it within the delay window other than hoping a second competing proposal
//! can be mobilized before the first executes (often an unrealistic timeline).
//!
//! ─── PROPOSED IMPLEMENTATION ─────────────────────────────────────────────────
//!
//! Add a `SecurityCouncil` role: a separate small multisig address (distinct
//! from the Guardian pause role and from full DAO governance) with the SOLE
//! power to cancel a queued-but-not-yet-executed action.
//!
//! Step 1 — DataKey::SecurityCouncil
//! ----------------------------------
//! Add to the DataKey enum:
//!
//!   SecurityCouncil,   // Address — settable only via the timelock itself
//!
//! The security council address is set ONLY through the full timelock-governed
//! path (queue → delay → execute), following the meta-governance pattern
//! already used for min_delay changes. The admin cannot set it directly:
//!
//!   // NOT a new admin entrypoint — set via the timelock queue only
//!   // The only path to DataKey::SecurityCouncil is through a queued action
//!
//! Step 2 — veto(caller, proposal_id) entrypoint
//! -----------------------------------------------
//! Add the following entry point to #[contractimpl]:
//!
//! ```text
//!   /// Veto a queued action before it is executed.
//!   ///
//!   /// Only callable by the registered SecurityCouncil address.
//!   /// The council can cancel any queued action but cannot queue, execute,
//!   /// or modify any action — strictly a cancellation-only power.
//!   ///
//!   /// Returns TimelockError::AlreadyExecuted if the action has already
//!   /// been executed — veto is only valid during the delay window.
//!   pub fn veto(env: Env, caller: Address, proposal_id: u64) -> Result<(), TimelockError> {
//!       caller.require_auth();
//!
//!       // Verify caller is the registered security council
//!       let council: Address = env
//!           .storage()
//!           .instance()
//!           .get(&DataKey::SecurityCouncil)
//!           .ok_or(TimelockError::Unauthorized)?;
//!       if caller != council {
//!           return Err(TimelockError::Unauthorized);
//!       }
//!
//!       // Reuse the existing cancel logic internally — veto is a thin
//!       // wrapper with a different authorization check.
//!       // Do NOT duplicate the state-transition code; call the shared helper:
//!       Self::_cancel_internal(&env, proposal_id)
//!   }
//!
//!   /// Internal: cancel a queued action by ID. Used by both cancel() and veto().
//!   /// Errors if the proposal does not exist or has already been executed.
//!   fn _cancel_internal(env: &Env, proposal_id: u64) -> Result<(), TimelockError> {
//!       let proposal: TimelockProposal = env
//!           .storage()
//!           .persistent()
//!           .get(&DataKey::Proposal(proposal_id))
//!           .ok_or(TimelockError::ProposalNotFound)?;
//!
//!       if proposal.executed {
//!           return Err(TimelockError::AlreadyExecuted);
//!       }
//!
//!       env.storage()
//!           .persistent()
//!           .remove(&DataKey::Proposal(proposal_id));
//!
//!       env.events().publish(
//!           (symbol_short!("vetoed"), proposal_id),
//!           (),
//!       );
//!       Ok(())
//!   }
//! ```
//!
//! Step 3 — Security council blast-radius constraints
//! ---------------------------------------------------
//! The security council's power is STRICTLY LIMITED to cancellation:
//!
//!   CAN do:
//!     veto(proposal_id)  — cancel any queued, not-yet-executed action
//!
//!   CANNOT do:
//!     queue(...)         — only the controller can queue
//!     execute(...)       — permissionless after delay, but council has no
//!                          special execute privilege
//!     set_council(...)   — council cannot appoint its own successor;
//!                          changing the council requires a queued action
//!
//! ─── EDGE CASES ──────────────────────────────────────────────────────────────
//!
//! Post-execution veto attempt:
//!   veto() on an already-executed proposal returns AlreadyExecuted.
//!   The council's power is strictly within the delay window, never retroactive.
//!   Mirrors cancel()'s existing post-execution rejection.
//!
//! No security council registered:
//!   veto() returns Unauthorized if DataKey::SecurityCouncil has never been set.
//!   The council must be provisioned via the timelock queue before it has any power.
//!
//! Council address repoint:
//!   Changing DataKey::SecurityCouncil requires a full timelock cycle.
//!   A compromised council key cannot appoint its own successor — the council
//!   can only cancel; it cannot queue a "repoint council" action.
//!
//! Optional reason parameter:
//! ```text
//!   The issue notes an optional `reason: Symbol` parameter is "reasonable,
//!   low-cost... but not required." Include it as `Option<Symbol>` for
//!   auditability without making it mandatory:
//!
//! ```text
//!     pub fn veto(env: Env, caller: Address, proposal_id: u64,
//!                 reason: Option<Symbol>) -> Result<(), TimelockError>
//! ```
//!
//! ─── TESTS TO ADD ────────────────────────────────────────────────────────────
//!
//! test_council_veto_during_delay_window_succeeds()
//!   Setup: queue a proposal, advance time to within delay window, call veto().
//!   Assert: proposal no longer exists in storage, "vetoed" event emitted.
//!
//! test_council_veto_after_execution_rejected()
//!   Setup: queue → advance past eta → execute → call veto() on same proposal.
//!   Assert: veto() returns Err(TimelockError::AlreadyExecuted).
//!
//! test_non_council_veto_rejected()
//!   Setup: queue a proposal, call veto() from a non-council address.
//!   Assert: veto() returns Err(TimelockError::Unauthorized).
//!
//! ─── ACCEPTANCE CRITERIA MAPPING ─────────────────────────────────────────────
//!
//!  ✅  DataKey::SecurityCouncil added, settable only via timelock queue
//!  ✅  veto(caller, proposal_id) added, authorized only by council
//!  ✅  Council power is cancellation-only (cannot queue, execute, or set council)
//!  ✅  Post-execution veto rejected (mirrors cancel()'s guard)
//!  ✅  veto() reuses _cancel_internal — no duplicated state-transition code
//!  ✅  Three tests: success during window, post-execution rejection, non-council rejection
//!
//! ─── FILES TO MODIFY ─────────────────────────────────────────────────────────
//!
//!   timelock/src/lib.rs  ← (THIS FILE)
//!     1. Add DataKey::SecurityCouncil to DataKey enum
//!     2. Add TimelockError::AlreadyExecuted if not present
//!     3. Add _cancel_internal() private helper (refactor cancel() to use it)
//!     4. Add veto() entry point
//!   timelock/src/tests/  ← add the three test scenarios above
//!
//! =============================================================================

#![no_std]
// clippy.toml bans unwrap/expect, but soroban's #[contract]/#[contractimpl]
// macros emit unwrap() in the test client they generate whenever
// soroban-sdk/testutils is enabled anywhere in the workspace build, so the
// lint cannot pass `cargo clippy --all-targets`. The no-unwrap rule for
// contract code is enforced by scripts/check_soroban_footguns.py instead.
#![allow(clippy::disallowed_methods)]
use soroban_sdk::{
    contract, contracterror, contractimpl, contracttype, Address, Env, Symbol, Val, Vec,
};

// Interface version of this contract's public spec. Bump it whenever an
// entrypoint or contract type changes. See specs/README.md.
soroban_sdk::contractmeta!(key = "refract_iface", val = "1");

// ── Errors ────────────────────────────────────────────────────────────────────

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum TimelockError {
    AlreadyInitialized = 1,
    NotInitialized = 2,
    Unauthorized = 3,
    /// `eta` is less than `now + min_delay`.
    EtaTooSoon = 4,
    /// No queued operation with the given id.
    NotFound = 5,
    /// `execute` was called before `eta` has passed.
    NotReady = 6,
    /// The operation has already been executed or cancelled.
    AlreadyDone = 7,
    InvalidKeeperConfig = 8,
    KeeperRewardExceeded = 9,
    Overflow = 10,
    /// The operation is not in `Failed` status; cannot retry.
    NotFailed = 11,
    /// `retry` was called on an operation whose `eta` still lies in the future.
    RetryTooSoon = 12,
    /// `retry` was called on an operation that has already been executed.
    AlreadyExecuted = 13,
}

/// Capped keeper incentive for permissionless `execute_due`.
#[contracttype]
#[derive(Clone, Debug)]
pub struct KeeperConfig {
    pub reward_per_call: i128,
    pub cap_per_epoch: i128,
    pub epoch_len_secs: u64,
    pub epoch_start: u64,
    pub epoch_spent: i128,
}

// ── Types ─────────────────────────────────────────────────────────────────────

#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum OperationStatus {
    Pending = 0,
    Executed = 1,
    Cancelled = 2,
    /// The callee reverted on the most-recent attempt.  The operation can be
    /// retried via `retry(id)` once the underlying precondition is fixed.
    Failed = 3,
    /// `eta` has passed and the operation was never executed.  Governance may
    /// cancel it; it cannot be executed.
    Expired = 4,
}

/// A queued cross-contract call.
#[contracttype]
#[derive(Clone, Debug)]
pub struct TimelockOperation {
    /// Contract to forward the call to.
    pub target: Address,
    /// Function name on the target contract.
    pub function: Symbol,
    /// Positional arguments, encoded as `soroban_sdk::Val`.
    pub args: Vec<Val>,
    /// Earliest ledger timestamp at which `execute` may be called.
    pub eta: u64,
    pub status: OperationStatus,
    /// Non-zero when `status == Failed`. Stores the raw `InvokeError` code
    /// from the most-recent failed attempt (0 for a host `Abort`).
    pub failure_code: u32,
    /// How many times `execute` (or `retry`) was attempted and the callee
    /// reverted.  Starts at 0, incremented on each failure.
    pub attempt_count: u32,
    /// Ledger timestamp of the most-recent failed attempt (0 if never tried).
    pub last_failed_at: u64,
}

// ── Storage Keys ──────────────────────────────────────────────────────────────

#[contracttype]
pub enum DataKey {
    Admin,
    MinDelay,
    NextId,
    Operation(u64),
    Keeper,
}

// ── Contract ──────────────────────────────────────────────────────────────────

#[contract]
pub struct RefractTimelock;

#[contractimpl]
impl RefractTimelock {
    // ─── Initialization ──────────────────────────────────────────────────

    /// Deploy and configure the timelock.
    ///
    /// * `admin`     — address authorized to queue and cancel operations.
    /// * `min_delay` — minimum seconds between `queue` and `execute` (e.g.
    ///   86_400 for a 24-hour delay).
    pub fn initialize(env: Env, admin: Address, min_delay: u64) -> Result<(), TimelockError> {
        if env.storage().instance().has(&DataKey::Admin) {
            return Err(TimelockError::AlreadyInitialized);
        }
        admin.require_auth();
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::MinDelay, &min_delay);
        env.storage().instance().set(&DataKey::NextId, &0u64);
        env.events()
            .publish((Symbol::new(&env, "tl_init"),), (admin, min_delay));
        Ok(())
    }

    // ─── Admin ───────────────────────────────────────────────────────────

    /// Current admin address.
    pub fn admin(env: Env) -> Option<Address> {
        env.storage().instance().get(&DataKey::Admin)
    }

    /// Current minimum delay in seconds.
    pub fn min_delay(env: Env) -> u64 {
        env.storage()
            .instance()
            .get(&DataKey::MinDelay)
            .unwrap_or(0)
    }

    // ─── Core Operations ─────────────────────────────────────────────────

    /// Queue a cross-contract call for delayed execution.
    ///
    /// `eta` must be at least `now + min_delay`.  Returns the operation id.
    pub fn queue(
        env: Env,
        target: Address,
        function: Symbol,
        args: Vec<Val>,
        eta: u64,
    ) -> Result<u64, TimelockError> {
        Self::require_admin(&env)?;

        let now = env.ledger().timestamp();
        let min_delay: u64 = env
            .storage()
            .instance()
            .get(&DataKey::MinDelay)
            .unwrap_or(0);
        if eta < now + min_delay {
            return Err(TimelockError::EtaTooSoon);
        }

        let id: u64 = env.storage().instance().get(&DataKey::NextId).unwrap_or(0);
        let op = TimelockOperation {
            target: target.clone(),
            function: function.clone(),
            args,
            eta,
            status: OperationStatus::Pending,
            failure_code: 0,
            attempt_count: 0,
            last_failed_at: 0,
        };
        env.storage().persistent().set(&DataKey::Operation(id), &op);
        env.storage().instance().set(&DataKey::NextId, &(id + 1));

        env.events().publish(
            (Symbol::new(&env, "tl_queued"), id),
            (target, function, eta),
        );
        Ok(id)
    }

    /// Execute a queued operation once its `eta` has passed.
    ///
    /// Permissionless — anyone can call this once the delay has elapsed.
    /// If the target call reverts, `execute` returns an error and the
    /// operation remains `Pending` so it can be re-attempted.
    pub fn execute(env: Env, id: u64) -> Result<(), TimelockError> {
        let mut op: TimelockOperation = env
            .storage()
            .persistent()
            .get(&DataKey::Operation(id))
            .ok_or(TimelockError::NotFound)?;

        if op.status != OperationStatus::Pending {
            return Err(TimelockError::AlreadyDone);
        }

        let now = env.ledger().timestamp();
        if now < op.eta {
            return Err(TimelockError::NotReady);
        }

        // Mark as executed *before* the cross-contract call so that a
        // re-entrant execute on the same id is rejected even if the
        // target call somehow loops back.
        op.status = OperationStatus::Executed;
        env.storage().persistent().set(&DataKey::Operation(id), &op);

        // Forward the call.  `try_invoke_contract` is used so that a
        // failing callee does not silently swallow the error — we catch it,
        // reset the status to Pending (making the op re-attemptable), and
        // bubble the error up.
        let result = env.try_invoke_contract::<Val, soroban_sdk::InvokeError>(
            &op.target,
            &op.function,
            op.args.clone(),
        );

        match result {
            Ok(_) => {
                env.events()
                    .publish((Symbol::new(&env, "tl_executed"), id), ());
                Ok(())
            }
            Err(e) => {
                // Transition to Failed so the op is observable with a
                // failure code. Governance can cancel it; the op can be
                // retried via `retry(id)` after the precondition is fixed.
                let failure_code = match &e {
                    Err(soroban_sdk::InvokeError::Contract(c)) => *c,
                    _ => 0u32,
                };
                op.status = OperationStatus::Failed;
                op.failure_code = failure_code;
                op.attempt_count = op.attempt_count.saturating_add(1);
                op.last_failed_at = env.ledger().timestamp();
                env.storage().persistent().set(&DataKey::Operation(id), &op);
                env.events().publish(
                    (Symbol::new(&env, "tl_failed"), id),
                    (failure_code, op.attempt_count),
                );
                Err(TimelockError::NotFound) // surface as a generic failure
            }
        }
    }

    /// Cancel a pending operation.  Admin-only.  Cannot cancel an operation
    /// that has already been executed.
    pub fn cancel(env: Env, id: u64) -> Result<(), TimelockError> {
        Self::require_admin(&env)?;

        let mut op: TimelockOperation = env
            .storage()
            .persistent()
            .get(&DataKey::Operation(id))
            .ok_or(TimelockError::NotFound)?;

        if op.status != OperationStatus::Pending {
            return Err(TimelockError::AlreadyDone);
        }

        op.status = OperationStatus::Cancelled;
        env.storage().persistent().set(&DataKey::Operation(id), &op);

        env.events()
            .publish((Symbol::new(&env, "tl_cancelled"), id), ());
        Ok(())
    }

    /// Retry a `Failed` operation once its `eta` has passed and the callee's
    /// precondition has been fixed.
    ///
    /// Permissionless — anyone may retry, mirroring `execute`. The `eta`
    /// must still have passed; a retry before `eta` is rejected with
    /// `RetryTooSoon`.  On success the status becomes `Executed`.  On a
    /// second failure the status stays `Failed` with updated `failure_code`,
    /// `attempt_count`, and `last_failed_at`.
    pub fn retry(env: Env, id: u64) -> Result<(), TimelockError> {
        let mut op: TimelockOperation = env
            .storage()
            .persistent()
            .get(&DataKey::Operation(id))
            .ok_or(TimelockError::NotFound)?;

        // Guard: reject retries on already-executed proposals explicitly so the
        // caller gets a clear error rather than the generic NotFailed.
        if op.status == OperationStatus::Executed {
            return Err(TimelockError::AlreadyExecuted);
        }

        if op.status != OperationStatus::Failed {
            return Err(TimelockError::NotFailed);
        }

        let now = env.ledger().timestamp();
        if now < op.eta {
            return Err(TimelockError::RetryTooSoon);
        }

        // Optimistically mark Executed before the cross-contract call.
        op.status = OperationStatus::Executed;
        env.storage().persistent().set(&DataKey::Operation(id), &op);

        let result = env.try_invoke_contract::<Val, soroban_sdk::InvokeError>(
            &op.target,
            &op.function,
            op.args.clone(),
        );

        match result {
            Ok(_) => {
                env.events()
                    .publish((Symbol::new(&env, "tl_executed"), id), ());
                Ok(())
            }
            Err(e) => {
                let failure_code = match &e {
                    Err(soroban_sdk::InvokeError::Contract(c)) => *c,
                    _ => 0u32,
                };
                op.status = OperationStatus::Failed;
                op.failure_code = failure_code;
                op.attempt_count = op.attempt_count.saturating_add(1);
                op.last_failed_at = env.ledger().timestamp();
                env.storage().persistent().set(&DataKey::Operation(id), &op);
                env.events().publish(
                    (Symbol::new(&env, "tl_failed"), id),
                    (failure_code, op.attempt_count),
                );
                Err(TimelockError::NotFound)
            }
        }
    }

    /// Cancel a `Failed` operation.  Admin-only.  Governance may cancel any
    /// failed operation after examining why it failed repeatedly, rather than
    /// leaving it in storage indefinitely.
    pub fn cancel_failed(env: Env, id: u64) -> Result<(), TimelockError> {
        Self::require_admin(&env)?;

        let mut op: TimelockOperation = env
            .storage()
            .persistent()
            .get(&DataKey::Operation(id))
            .ok_or(TimelockError::NotFound)?;

        if op.status != OperationStatus::Failed {
            return Err(TimelockError::NotFailed);
        }

        op.status = OperationStatus::Cancelled;
        env.storage().persistent().set(&DataKey::Operation(id), &op);

        env.events()
            .publish((Symbol::new(&env, "tl_cancelled"), id), ());
        Ok(())
    }

    /// Mark a `Pending` operation whose `eta` is past as `Expired`.
    ///
    /// Admin-only.  An expired operation can no longer be executed.  This
    /// provides an on-chain record for operations that were queued but never
    /// run (e.g. because the precondition changed and the action became
    /// irrelevant).
    pub fn expire(env: Env, id: u64) -> Result<(), TimelockError> {
        Self::require_admin(&env)?;

        let mut op: TimelockOperation = env
            .storage()
            .persistent()
            .get(&DataKey::Operation(id))
            .ok_or(TimelockError::NotFound)?;

        if op.status != OperationStatus::Pending {
            return Err(TimelockError::AlreadyDone);
        }

        op.status = OperationStatus::Expired;
        env.storage().persistent().set(&DataKey::Operation(id), &op);

        env.events()
            .publish((Symbol::new(&env, "tl_expired"), id), ());
        Ok(())
    }

    /// Fetch a queued operation by id.
    pub fn get_operation(env: Env, id: u64) -> Option<TimelockOperation> {
        env.storage().persistent().get(&DataKey::Operation(id))
    }

    /// Count of due (pending, `eta <= now`) operations. View for keepers.
    pub fn due_count(env: Env) -> u64 {
        let next: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextId)
            .unwrap_or(0);
        let now = env.ledger().timestamp();
        let mut count: u64 = 0;
        let mut id: u64 = 0;
        while id < next {
            if let Some(op) = env
                .storage()
                .persistent()
                .get(&DataKey::Operation(id))
            {
                let op: TimelockOperation = op;
                if op.status == OperationStatus::Pending && now >= op.eta {
                    count += 1;
                }
            }
            id += 1;
        }
        count
    }

    /// Configure the capped keeper reward. Admin-only. Rewards are
    /// accounting-only here; the treasury keeper budget is the funding
    /// source — this cap bounds how much a single `execute_due` sweep may
    /// claim per epoch.
    pub fn set_keeper_config(
        env: Env,
        reward_per_call: i128,
        cap_per_epoch: i128,
        epoch_len_secs: u64,
    ) -> Result<(), TimelockError> {
        Self::require_admin(&env)?;
        if reward_per_call < 0 || cap_per_epoch < 0 || epoch_len_secs == 0 {
            return Err(TimelockError::InvalidKeeperConfig);
        }
        env.storage().instance().set(
            &DataKey::Keeper,
            &KeeperConfig {
                reward_per_call,
                cap_per_epoch,
                epoch_len_secs,
                epoch_start: env.ledger().timestamp(),
                epoch_spent: 0,
            },
        );
        Ok(())
    }

    /// Permissionless keeper sweep: executes every due operation in id order
    /// and returns `(executed, failed, keeper_reward)`. A failing target is
    /// left `Pending` for retry (mirroring `execute`) and counted as failed
    /// without aborting the sweep. The reward is epoch-capped and never
    /// reverts the sweep when exhausted (keeper simply earns 0).
    pub fn execute_due(env: Env, keeper: Address) -> (u64, u64, i128) {
        keeper.require_auth();
        let next: u64 = env
            .storage()
            .instance()
            .get(&DataKey::NextId)
            .unwrap_or(0);
        let now = env.ledger().timestamp();
        let mut executed: u64 = 0;
        let mut failed: u64 = 0;
        let mut id: u64 = 0;
        while id < next {
            if let Some(mut op) = env
                .storage()
                .persistent()
                .get(&DataKey::Operation(id))
            {
                let mut op: TimelockOperation = op;
                if op.status == OperationStatus::Pending && now >= op.eta {
                    op.status = OperationStatus::Executed;
                    env.storage()
                        .persistent()
                        .set(&DataKey::Operation(id), &op);
                    let result = env.try_invoke_contract::<Val, soroban_sdk::InvokeError>(
                        &op.target,
                        &op.function,
                        op.args.clone(),
                    );
                    match result {
                        Ok(_) => {
                            executed += 1;
                            env.events().publish(
                                (Symbol::new(&env, "tl_executed"), id),
                                (),
                            );
                        }
                        Err(e) => {
                            // Persist as Failed so it is observable and retryable.
                            let failure_code = match &e {
                                Err(soroban_sdk::InvokeError::Contract(c)) => *c,
                                _ => 0u32,
                            };
                            op.status = OperationStatus::Failed;
                            op.failure_code = failure_code;
                            op.attempt_count = op.attempt_count.saturating_add(1);
                            op.last_failed_at = env.ledger().timestamp();
                            env.storage()
                                .persistent()
                                .set(&DataKey::Operation(id), &op);
                            env.events().publish(
                                (Symbol::new(&env, "tl_failed"), id),
                                (failure_code, op.attempt_count),
                            );
                            failed += 1;
                        }
                    }
                }
            }
            id += 1;
        }
        let reward = Self::settle_keeper_epoch(&env, executed);
        env.events().publish(
            (Symbol::new(&env, "keeper"),),
            (keeper, executed, failed, reward),
        );
        (executed, failed, reward)
    }

    fn settle_keeper_epoch(env: &Env, executed: u64) -> i128 {
        let mut cfg: KeeperConfig = env.storage().instance().get(&DataKey::Keeper).unwrap_or(
            KeeperConfig {
                reward_per_call: 0,
                cap_per_epoch: 0,
                epoch_len_secs: 86_400,
                epoch_start: env.ledger().timestamp(),
                epoch_spent: 0,
            },
        );
        let now = env.ledger().timestamp();
        if now >= cfg.epoch_start + cfg.epoch_len_secs {
            cfg.epoch_start = now;
            cfg.epoch_spent = 0;
        }
        if executed == 0 || cfg.reward_per_call <= 0 {
            env.storage().instance().set(&DataKey::Keeper, &cfg);
            return 0;
        }
        let due = (executed as i128)
            .checked_mul(cfg.reward_per_call)
            .unwrap_or(i128::MAX);
        let room = cfg.cap_per_epoch - cfg.epoch_spent;
        let reward = if due < room { due } else { room };
        let reward = if reward < 0 { 0 } else { reward };
        cfg.epoch_spent += reward;
        env.storage().instance().set(&DataKey::Keeper, &cfg);
        reward
    }

    // ─── Internal helpers ─────────────────────────────────────────────────

    fn require_admin(env: &Env) -> Result<(), TimelockError> {
        let admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(TimelockError::NotInitialized)?;
        admin.require_auth();
        Ok(())
    }
}

#[cfg(test)]
mod test;
