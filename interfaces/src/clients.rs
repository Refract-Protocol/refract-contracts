//! Typed cross-contract interfaces.
//!
//! Each trait is annotated with `#[contractclient]`, which generates a
//! `<Name>Client` with one method per entrypoint plus a `try_` variant that
//! returns the callee's [`RefractError`] instead of panicking.
//!
//! * The four build-out contracts (`RefractBackstop`, `RefractBounty`,
//!   `RefractGrants`, `RefractTreasury`) and the shared
//!   [`AccessControlInterface`] are **implemented** by their contract crates
//!   with `#[contractimpl] impl Trait for Contract`, so the client and the
//!   implementation cannot drift: a signature change fails to compile.
//! * `RefractVeToken` implements [`VotingPowerInterface`] the same way.
//! * `RefractPool`, `RefractOracle`, `RefractPolicyRegistry`,
//!   `RefractTimelock` and `RefractGovernor` keep their own error enums, so
//!   their traits here are **client-only mirrors** of the entrypoints the
//!   build-out calls. Their errors decode as [`RefractError`] for the shared
//!   codes (`1..=3`, and any `100+` code the contract adopts); other legacy
//!   codes arrive as `InvokeError::Contract(code)`. Each mirror is exercised
//!   against the real contract in that contract's tests.
//!
//! # Preconditions
//!
//! Every method below documents its **preconditions** (what the caller must
//! guarantee), its **postconditions** (what holds on success) and the
//! [`RefractError`] variants it may return. Where a precondition is *not*
//! currently enforced by the implementation, the doc comment says so
//! explicitly; callers must not rely on the contract to reject such input.
//! Wording follows `SPEC.md` where the same call is described there.

// `#[contractclient]` generates the panicking (non-`try_`) client methods
// with `unwrap()`. That is SDK-generated client glue, not contract logic, so
// the panic-free lint (clippy.toml) is relaxed for this module only. Callers
// that must not panic use the generated `try_` methods.
#![allow(clippy::disallowed_methods)]

use soroban_sdk::{contractclient, Address, BytesN, Env, Symbol, Val, Vec};

use crate::errors::RefractError;
use crate::types::{
    Amount, AwardRecord, BackstopConfig, BackstopState, Bps, ClaimId, Grant, GrantId, MilestoneId,
    OperationId, PolicyId, PolicyRegistration, ProposalId, Role, StakeInfo,
};

// ── Shared access control ────────────────────────────────────────────────────

/// Entrypoints every build-out contract exposes for roles, admin handover,
/// pausing and upgrades. Implemented by
/// [`impl_access_control!`](crate::impl_access_control) on top of
/// [`crate::access`].
#[contractclient(name = "AccessControlClient")]
pub trait AccessControlInterface {
    /// Current admin.
    ///
    /// Preconditions: none. Postconditions: returns the stored admin address.
    /// Errors: none.
    fn admin(env: Env) -> Result<Address, RefractError>;
    /// Admin proposed by `propose_admin`, if any.
    ///
    /// Preconditions: none. Postconditions: returns the pending admin, or
    /// `None` when no handover is in flight. Errors: none.
    fn pending_admin(env: Env) -> Option<Address>;
    /// Whether `account` holds `role`.
    ///
    /// Preconditions: none. Postconditions: returns `true` iff `account`
    /// currently holds `role`. Errors: none.
    fn has_role(env: Env, role: Role, account: Address) -> bool;
    /// Grant `role` to `account`. Admin only.
    ///
    /// Preconditions: `caller` is the current admin and has authorized the
    /// call. Postconditions: `account` holds `role`. Errors: `Unauthorized`
    /// when `caller` is not the admin.
    fn grant_role(
        env: Env,
        caller: Address,
        role: Role,
        account: Address,
    ) -> Result<(), RefractError>;
    /// Revoke `role` from `account`. Admin only.
    ///
    /// Preconditions: `caller` is the current admin and has authorized the
    /// call. Postconditions: `account` no longer holds `role`. Errors:
    /// `Unauthorized` when `caller` is not the admin.
    fn revoke_role(
        env: Env,
        caller: Address,
        role: Role,
        account: Address,
    ) -> Result<(), RefractError>;
    /// Step one of the admin handover. Admin only.
    ///
    /// Preconditions: `caller` is the current admin and has authorized the
    /// call. Postconditions: `new_admin` is recorded as the pending admin.
    /// Errors: `Unauthorized` when `caller` is not the admin.
    fn propose_admin(env: Env, caller: Address, new_admin: Address) -> Result<(), RefractError>;
    /// Step two of the admin handover. Pending admin only.
    ///
    /// Preconditions: `caller` is the pending admin set by `propose_admin`
    /// and has authorized the call. Postconditions: `caller` becomes the
    /// admin and the pending admin is cleared. Errors: `Unauthorized` when
    /// `caller` is not the pending admin.
    fn accept_admin(env: Env, caller: Address) -> Result<(), RefractError>;
    /// Pause. Pauser role.
    ///
    /// Preconditions: `caller` holds the pauser role and has authorized the
    /// call. Postconditions: the contract is paused. Errors: `Unauthorized`
    /// when `caller` lacks the role.
    fn pause(env: Env, caller: Address) -> Result<(), RefractError>;
    /// Unpause. Pauser role.
    ///
    /// Preconditions: `caller` holds the pauser role and has authorized the
    /// call. Postconditions: the contract is not paused. Errors:
    /// `Unauthorized` when `caller` lacks the role.
    fn unpause(env: Env, caller: Address) -> Result<(), RefractError>;
    /// Whether the contract is paused.
    ///
    /// Preconditions: none. Postconditions: returns the current pause flag.
    /// Errors: none.
    fn is_paused(env: Env) -> bool;
    /// Replace the contract wasm. Upgrader role.
    ///
    /// Preconditions: `caller` holds the upgrader role and has authorized the
    /// call; `new_wasm_hash` is a valid uploaded wasm hash. Postconditions:
    /// the contract code is replaced. Errors: `Unauthorized` when `caller`
    /// lacks the role.
    fn upgrade(env: Env, caller: Address, new_wasm_hash: BytesN<32>) -> Result<(), RefractError>;
}

// ── Build-out contracts ──────────────────────────────────────────────────────

/// `RefractBackstop`: second-loss capital that the pool draws on when its own
/// capital cannot cover a claim.
#[contractclient(name = "BackstopClient")]
pub trait BackstopInterface {
    /// One-time setup. `admin` should be the timelock.
    ///
    /// Preconditions: the backstop is not yet initialized; `premium_share_bps`
    /// is a valid basis-point share (`<= 10_000`). Postconditions: the pool,
    /// admin, token and premium share are stored. Errors: `AlreadyInitialized`
    /// on a second call; `InvalidAmount`/`InvalidBps` for out-of-range input.
    fn initialize(
        env: Env,
        pool: Address,
        admin: Address,
        token: Address,
        premium_share_bps: Bps,
    ) -> Result<(), RefractError>;
    /// Stake `amount` and mint shares to `staker`.
    ///
    /// Preconditions: the backstop is initialized; `amount > 0`; `staker` has
    /// authorized the call and holds at least `amount` of the token.
    /// Postconditions: `amount` is transferred in and shares are minted to
    /// `staker`; returns the shares minted. Errors: `NotInitialized`,
    /// `InvalidAmount` for a non-positive amount, and token transfer errors.
    fn deposit(env: Env, staker: Address, amount: Amount) -> Result<i128, RefractError>;
    /// Move `shares` into the unstake cooldown. Returns the unlock time.
    ///
    /// Preconditions: the backstop is initialized; `shares > 0`; `staker` has
    /// authorized the call and holds at least `shares` active shares.
    /// Postconditions: `shares` move from active to cooling and the unlock
    /// time is returned. Errors: `NotInitialized`, `InvalidAmount`,
    /// `InsufficientShares`.
    fn request_unstake(env: Env, staker: Address, shares: i128) -> Result<u64, RefractError>;
    /// Move every cooling share back to active. Returns the shares moved.
    ///
    /// Preconditions: the backstop is initialized; `staker` has authorized the
    /// call. Postconditions: all cooling shares become active again; returns
    /// the number moved (0 when none are cooling). Errors: `NotInitialized`.
    fn cancel_unstake(env: Env, staker: Address) -> Result<i128, RefractError>;
    /// Burn cooled-down `shares` and pay out their value.
    ///
    /// Preconditions: the backstop is initialized; `shares > 0`; `staker` has
    /// authorized the call and holds at least `shares` cooled-down shares.
    /// Postconditions: `shares` are burned and their value is paid to
    /// `staker`; returns the amount paid. Errors: `NotInitialized`,
    /// `InvalidAmount`, `InsufficientShares`, `CooldownNotElapsed`.
    fn withdraw(env: Env, staker: Address, shares: i128) -> Result<Amount, RefractError>;
    /// Pay exactly `amount` to the pool to cover the shortfall on `claim_id`.
    /// Pool only; refused while paused; never pays a partial amount.
    ///
    /// Preconditions: the backstop is initialized and not paused; `caller` is
    /// the configured pool and has authorized the call; `amount > 0` and does
    /// not exceed the drawable capital. Postconditions: `amount` is paid to
    /// the pool and attributed as drawdown loss; returns the amount paid.
    /// Errors: `NotInitialized`, `Paused`, `Unauthorized`, `InvalidAmount`,
    /// `InsufficientCapital`.
    fn draw_down(
        env: Env,
        caller: Address,
        claim_id: ClaimId,
        amount: Amount,
    ) -> Result<Amount, RefractError>;
    /// Pull the stakers' share of `amount` premium income from `from`.
    ///
    /// Preconditions: the backstop is initialized; `amount > 0`; `from` has
    /// authorized the call and holds at least the stakers' share. Note: the
    /// caller is not restricted to the pool — this precondition is currently
    /// unchecked by the implementation. Postconditions: the stakers' share is
    /// transferred in; returns the amount received. Errors: `NotInitialized`,
    /// `InvalidAmount`, and token transfer errors.
    fn receive_premium(env: Env, from: Address, amount: Amount) -> Result<Amount, RefractError>;
    /// Change the premium share. Operator role.
    ///
    /// Preconditions: the backstop is initialized; `caller` holds the operator
    /// role and has authorized the call; `premium_share_bps <= 10_000`.
    /// Postconditions: the premium share is updated. Errors: `NotInitialized`,
    /// `Unauthorized`, `InvalidBps`.
    fn set_premium_share(
        env: Env,
        caller: Address,
        premium_share_bps: Bps,
    ) -> Result<(), RefractError>;
    /// Change the unstake cooldown. Operator role.
    ///
    /// Preconditions: the backstop is initialized; `caller` holds the operator
    /// role and has authorized the call. Postconditions: the cooldown is
    /// updated. Errors: `NotInitialized`, `Unauthorized`.
    fn set_cooldown(env: Env, caller: Address, cooldown_secs: u64) -> Result<(), RefractError>;
    /// Repoint the pool allowed to draw. Admin only.
    ///
    /// Preconditions: the backstop is initialized; `caller` is the admin and
    /// has authorized the call. Postconditions: `pool` is the only address
    /// allowed to call `draw_down`. Errors: `NotInitialized`, `Unauthorized`.
    fn set_pool(env: Env, caller: Address, pool: Address) -> Result<(), RefractError>;
    /// A staker's position and its current value.
    ///
    /// Preconditions: none. Postconditions: returns the staker's active and
    /// cooling shares and their current value (zeroed when unknown). Errors:
    /// none.
    fn get_stake(env: Env, staker: Address) -> StakeInfo;
    /// Total shares (active and cooling) held by `staker`.
    ///
    /// Preconditions: none. Postconditions: returns the total share balance
    /// (0 when unknown). Errors: none.
    fn shares_of(env: Env, staker: Address) -> i128;
    /// Capital `draw_down` could pay right now (0 while paused).
    ///
    /// Preconditions: none. Postconditions: returns the currently drawable
    /// capital, or 0 while paused. Errors: none.
    fn drawable_capital(env: Env) -> Amount;
    /// Drawdown losses attributed to `staker` so far.
    ///
    /// Preconditions: none. Postconditions: returns the cumulative drawdown
    /// impact for `staker` (0 when unknown). Errors: none.
    fn drawdown_impact_of(env: Env, staker: Address) -> Amount;
    /// Running totals.
    ///
    /// Preconditions: the backstop is initialized. Postconditions: returns the
    /// current state snapshot. Errors: `NotInitialized`.
    fn state(env: Env) -> Result<BackstopState, RefractError>;
    /// Configuration.
    ///
    /// Preconditions: the backstop is initialized. Postconditions: returns the
    /// stored configuration. Errors: `NotInitialized`.
    fn config(env: Env) -> Result<BackstopConfig, RefractError>;
}

/// `RefractBounty`: bug-bounty escrow paid out by approvers.
#[contractclient(name = "BountyClient")]
pub trait BountyInterface {
    /// One-time setup. `admin` should be the timelock.
    ///
    /// Preconditions: the bounty contract is not yet initialized. Postconditions:
    /// admin and token are stored. Errors: `AlreadyInitialized` on a second
    /// call.
    fn initialize(env: Env, admin: Address, token: Address) -> Result<(), RefractError>;
    /// Top up the escrow. Anyone.
    ///
    /// Preconditions: the bounty contract is initialized; `amount > 0`; `from`
    /// has authorized the call and holds at least `amount` of the token.
    /// Postconditions: `amount` is transferred into escrow. Errors:
    /// `NotInitialized`, `InvalidAmount`, and token transfer errors.
    fn fund(env: Env, from: Address, amount: Amount) -> Result<(), RefractError>;
    /// Pay a researcher for the report committed to by `report_hash`.
    /// Approver role.
    ///
    /// Preconditions: the bounty contract is initialized; `caller` holds the
    /// approver role and has authorized the call; `amount > 0`; the escrow
    /// holds at least `amount`; `report_hash` has not already been awarded.
    /// Postconditions: `amount` is paid to `researcher` and the award is
    /// recorded under `report_hash`. Errors: `NotInitialized`, `Unauthorized`,
    /// `InvalidAmount`, `InsufficientBalance`, `AlreadyAwarded`.
    fn award(
        env: Env,
        caller: Address,
        researcher: Address,
        amount: Amount,
        report_hash: BytesN<32>,
    ) -> Result<(), RefractError>;
    /// Funds held in escrow.
    ///
    /// Preconditions: the bounty contract is initialized. Postconditions:
    /// returns the current escrow balance. Errors: `NotInitialized`.
    fn balance(env: Env) -> Result<Amount, RefractError>;
    /// The award recorded for `report_hash`, if any.
    ///
    /// Preconditions: none. Postconditions: returns the recorded award, or
    /// `None` when `report_hash` has not been awarded. Errors: none.
    fn get_award(env: Env, report_hash: BytesN<32>) -> Option<AwardRecord>;
}

/// `RefractGrants`: milestone-based grant disbursement.
#[contractclient(name = "GrantsClient")]
pub trait GrantsInterface {
    /// One-time setup. `admin` should be the timelock.
    ///
    /// Preconditions: the grants contract is not yet initialized. Postconditions:
    /// admin and token are stored. Errors: `AlreadyInitialized` on a second
    /// call.
    fn initialize(env: Env, admin: Address, token: Address) -> Result<(), RefractError>;
    /// Approve a grant split into `milestones`. Approver role.
    ///
    /// Preconditions: the grants contract is initialized; `caller` holds the
    /// approver role and has authorized the call; `total_amount > 0`; the
    /// milestone amounts sum to `total_amount`. Postconditions: the grant is
    /// recorded and its id returned. Errors: `NotInitialized`, `Unauthorized`,
    /// `InvalidAmount`, `InvalidMilestones`.
    fn create_grant(
        env: Env,
        caller: Address,
        recipient: Address,
        total_amount: Amount,
        milestones: Vec<Amount>,
    ) -> Result<GrantId, RefractError>;
    /// Confirm delivery of one milestone, in order. Approver role.
    ///
    /// Preconditions: the grants contract is initialized; `caller` holds the
    /// approver role and has authorized the call; `grant_id` exists;
    /// `milestone` is the next unconfirmed milestone. Postconditions: the
    /// milestone is marked confirmed. Errors: `NotInitialized`, `Unauthorized`,
    /// `GrantNotFound`, `InvalidMilestone`.
    fn confirm_milestone(
        env: Env,
        caller: Address,
        grant_id: GrantId,
        milestone: MilestoneId,
    ) -> Result<(), RefractError>;
    /// Pay the recipient everything confirmed so far.
///
    /// Preconditions: the grants contract is initialized; `recipient` has
    /// authorized the call; `grant_id` exists and has at least one confirmed
    /// milestone not yet claimed. Postconditions: the confirmed amount is paid
    /// to `recipient` and marked claimed. Errors: `NotInitialized`,
    /// `Unauthorized`, `GrantNotFound`, `NothingToClaim`.
    fn claim(env: Env, recipient: Address, grant_id: GrantId) -> Result<Amount, RefractError>;
    /// Grant details.
    fn get_grant(env: Env, grant_id: GrantId) -> Option<Grant>;
}

/// `RefractTreasury`: protocol fee collection and disbursement.
#[contractclient(name = "TreasuryClient")]
pub trait TreasuryInterface {
    /// One-time setup. `admin` should be the timelock.
    fn initialize(env: Env, admin: Address, token: Address) -> Result<(), RefractError>;
    /// Record `amount` of fee income received from `from`.
    fn receive_fee(env: Env, from: Address, amount: Amount) -> Result<(), RefractError>;
    /// Pay `amount` to `recipient`. Operator role.
    fn disburse(
        env: Env,
        caller: Address,
        recipient: Address,
        amount: Amount,
    ) -> Result<(), RefractError>;
    /// Funds held by the treasury.
    fn balance(env: Env) -> Result<Amount, RefractError>;
}

// ── Voting power ─────────────────────────────────────────────────────────────

/// `RefractVeToken`: vote-escrowed token balances.
#[contractclient(name = "VeTokenClient")]
pub trait VotingPowerInterface {
    /// Voting power of `account` at the current ledger.
    fn voting_power(env: Env, account: Address) -> Amount;
    /// Total voting power across all accounts.
    fn total_voting_power(env: Env) -> Amount;
}

// ── Client-only mirrors ──────────────────────────────────────────────────────

/// `RefractPool`: policy sales, claims and capital accounting.
#[contractclient(name = "PoolClient")]
pub trait PoolInterface {
    /// Buy a policy. Returns the new policy id.
    fn buy_policy(
        env: Env,
        buyer: Address,
        coverage: Amount,
        premium: Amount,
        duration: u64,
    ) -> Result<PolicyId, RefractError>;
    /// File a claim against `policy_id`.
    fn file_claim(
        env: Env,
        claimant: Address,
        policy_id: PolicyId,
        amount: Amount,
    ) -> Result<ClaimId, RefractError>;
    /// Settle `claim_id`, drawing on the backstop if needed.
    fn settle_claim(env: Env, caller: Address, claim_id: ClaimId) -> Result<Amount, RefractError>;
    /// Policy details.
    fn get_policy(env: Env, policy_id: PolicyId) -> Option<PolicyRegistration>;
    /// Capital available to cover claims.
    fn available_capital(env: Env) -> Amount;
}

/// `RefractOracle`: price feeds used for coverage and premium sizing.
#[contractclient(name = "OracleClient")]
pub trait OracleInterface {
    /// Latest price for `asset`, scaled by the oracle's decimals.
    fn price(env: Env, asset: Address) -> Result<Amount, RefractError>;
    /// Whether `asset` has a fresh price.
    fn is_fresh(env: Env, asset: Address) -> bool;
}

/// `RefractPolicyRegistry`: canonical list of insurable policies.
#[contractclient(name = "PolicyRegistryClient")]
pub trait PolicyRegistryInterface {
    /// Register a policy. Operator role.
    fn register(
        env: Env,
        caller: Address,
        policy_id: PolicyId,
        registration: PolicyRegistration,
    ) -> Result<(), RefractError>;
    /// Look up a registration.
    fn get(env: Env, policy_id: PolicyId) -> Option<PolicyRegistration>;
}

/// `RefractTimelock`: delayed execution of privileged operations.
#[contractclient(name = "TimelockClient")]
pub trait TimelockInterface {
    /// Queue an operation. Returns its id.
    fn schedule(
        env: Env,
        caller: Address,
        target: Address,
        data: Val,
        eta: u64,
    ) -> Result<OperationId, RefractError>;
    /// Execute a queued operation once its eta has passed.
    fn execute(env: Env, caller: Address, operation_id: OperationId) -> Result<Val, RefractError>;
    /// Cancel a queued operation. Admin only.
    fn cancel(env: Env, caller: Address, operation_id: OperationId) -> Result<(), RefractError>;
}

/// `RefractGovernor`: proposal lifecycle and voting.
#[contractclient(name = "GovernorClient")]
pub trait GovernorInterface {
    /// Create a proposal. Returns its id.
    fn propose(
        env: Env,
        proposer: Address,
        description: Symbol,
        actions: Vec<Val>,
    ) -> Result<ProposalId, RefractError>;
    /// Cast a vote on `proposal_id`.
    fn vote(
        env: Env,
        voter: Address,
        proposal_id: ProposalId,
        support: bool,
    ) -> Result<(), RefractError>;
    /// Execute a succeeded proposal.
    fn execute(env: Env, caller: Address, proposal_id: ProposalId) -> Result<Val, RefractError>;
}

// ── Optional callback ────────────────────────────────────────────────────────

/// Optional hook invoked by contracts that support post-action notifications.
///
/// Implementors are not required to override [`ClientCallback::on_event`]:
/// the default implementation is a no-op, so contracts that do not care about
/// callbacks can simply omit it. Existing implementors that do override it
/// keep working unchanged.
pub trait ClientCallback {
    /// Called after a state-changing entrypoint completes. Overriding this
    /// method is optional; the default does nothing.
    fn on_event(_env: &Env, _topic: Symbol, _payload: Val) {}
}
