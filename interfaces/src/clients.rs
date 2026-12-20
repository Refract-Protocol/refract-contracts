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
    fn admin(env: Env) -> Result<Address, RefractError>;
    /// Admin proposed by `propose_admin`, if any.
    fn pending_admin(env: Env) -> Option<Address>;
    /// Whether `account` holds `role`.
    fn has_role(env: Env, role: Role, account: Address) -> bool;
    /// Grant `role` to `account`. Admin only.
    fn grant_role(
        env: Env,
        caller: Address,
        role: Role,
        account: Address,
    ) -> Result<(), RefractError>;
    /// Revoke `role` from `account`. Admin only.
    fn revoke_role(
        env: Env,
        caller: Address,
        role: Role,
        account: Address,
    ) -> Result<(), RefractError>;
    /// Step one of the admin handover. Admin only.
    fn propose_admin(env: Env, caller: Address, new_admin: Address) -> Result<(), RefractError>;
    /// Step two of the admin handover. Pending admin only.
    fn accept_admin(env: Env, caller: Address) -> Result<(), RefractError>;
    /// Pause. Pauser role.
    fn pause(env: Env, caller: Address) -> Result<(), RefractError>;
    /// Unpause. Pauser role.
    fn unpause(env: Env, caller: Address) -> Result<(), RefractError>;
    /// Whether the contract is paused.
    fn is_paused(env: Env) -> bool;
    /// Replace the contract wasm. Upgrader role.
    fn upgrade(env: Env, caller: Address, new_wasm_hash: BytesN<32>) -> Result<(), RefractError>;
}

// ── Build-out contracts ──────────────────────────────────────────────────────

/// `RefractBackstop`: second-loss capital that the pool draws on when its own
/// capital cannot cover a claim.
#[contractclient(name = "BackstopClient")]
pub trait BackstopInterface {
    /// One-time setup. `admin` should be the timelock.
    fn initialize(
        env: Env,
        pool: Address,
        admin: Address,
        token: Address,
        premium_share_bps: Bps,
    ) -> Result<(), RefractError>;
    /// Stake `amount` and mint shares to `staker`.
    fn deposit(env: Env, staker: Address, amount: Amount) -> Result<i128, RefractError>;
    /// Move `shares` into the unstake cooldown. Returns the unlock time.
    fn request_unstake(env: Env, staker: Address, shares: i128) -> Result<u64, RefractError>;
    /// Move every cooling share back to active. Returns the shares moved.
    fn cancel_unstake(env: Env, staker: Address) -> Result<i128, RefractError>;
    /// Burn cooled-down `shares` and pay out their value.
    fn withdraw(env: Env, staker: Address, shares: i128) -> Result<Amount, RefractError>;
    /// Pay exactly `amount` to the pool to cover the shortfall on `claim_id`.
    /// Pool only; refused while paused; never pays a partial amount.
    fn draw_down(
        env: Env,
        caller: Address,
        claim_id: ClaimId,
        amount: Amount,
    ) -> Result<Amount, RefractError>;
    /// Pull the stakers' share of `amount` premium income from `from`.
    fn receive_premium(env: Env, from: Address, amount: Amount) -> Result<Amount, RefractError>;
    /// Change the premium share. Operator role.
    fn set_premium_share(
        env: Env,
        caller: Address,
        premium_share_bps: Bps,
    ) -> Result<(), RefractError>;
    /// Change the unstake cooldown. Operator role.
    fn set_cooldown(env: Env, caller: Address, cooldown_secs: u64) -> Result<(), RefractError>;
    /// Repoint the pool allowed to draw. Admin only.
    fn set_pool(env: Env, caller: Address, pool: Address) -> Result<(), RefractError>;
    /// A staker's position and its current value.
    fn get_stake(env: Env, staker: Address) -> StakeInfo;
    /// Total shares (active and cooling) held by `staker`.
    fn shares_of(env: Env, staker: Address) -> i128;
    /// Capital `draw_down` could pay right now (0 while paused).
    fn drawable_capital(env: Env) -> Amount;
    /// Drawdown losses attributed to `staker` so far.
    fn drawdown_impact_of(env: Env, staker: Address) -> Amount;
    /// Running totals.
    fn state(env: Env) -> Result<BackstopState, RefractError>;
    /// Configuration.
    fn config(env: Env) -> Result<BackstopConfig, RefractError>;
}

/// `RefractBounty`: bug-bounty escrow paid out by approvers.
#[contractclient(name = "BountyClient")]
pub trait BountyInterface {
    /// One-time setup. `admin` should be the timelock.
    fn initialize(env: Env, admin: Address, token: Address) -> Result<(), RefractError>;
    /// Top up the escrow. Anyone.
    fn fund(env: Env, from: Address, amount: Amount) -> Result<(), RefractError>;
    /// Pay a researcher for the report committed to by `report_hash`.
    /// Approver role.
    fn award(
        env: Env,
        caller: Address,
        researcher: Address,
        amount: Amount,
        report_hash: BytesN<32>,
    ) -> Result<(), RefractError>;
    /// Funds held in escrow.
    fn balance(env: Env) -> Result<Amount, RefractError>;
    /// The award recorded for `report_hash`, if any.
    fn get_award(env: Env, report_hash: BytesN<32>) -> Option<AwardRecord>;
}

/// `RefractGrants`: milestone-based grant disbursement.
#[contractclient(name = "GrantsClient")]
pub trait GrantsInterface {
    /// One-time setup. `admin` should be the timelock.
    fn initialize(env: Env, admin: Address, token: Address) -> Result<(), RefractError>;
    /// Approve a grant split into `milestones`. Approver role.
    fn create_grant(
        env: Env,
        caller: Address,
        recipient: Address,
        total_amount: Amount,
        milestones: Vec<Amount>,
    ) -> Result<GrantId, RefractError>;
    /// Confirm delivery of one milestone, in order. Approver role.
    fn confirm_milestone(
        env: Env,
        caller: Address,
        grant_id: GrantId,
        milestone: MilestoneId,
    ) -> Result<(), RefractError>;
    /// Pay the recipient everything confirmed so far.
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
