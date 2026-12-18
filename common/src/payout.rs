//! Non-reverting SEP-41 payouts and the failed-payout ledger (issue #285).
//!
//! A SEP-41 `transfer` can fail for reasons the protocol does not control:
//! the issuer froze (deauthorized) the recipient, the recipient has no
//! trustline, the token blocklists the recipient, or the paying contract does
//! not hold enough balance. A plain `token::Client::transfer` turns any of
//! these into a trap that reverts the whole operation, which can block every
//! other recipient in a batch and leaves no on-chain record of why.
//!
//! [`try_transfer`] performs the transfer through the host's `try_call`
//! path. The callee's state changes are rolled back on failure and the error
//! is mapped to a [`TransferOutcome`]. [`pay`] builds on that: on failure it
//! writes a [`PayoutRecord`] in status [`PayoutStatus::Failed`], adds the
//! amount to the per-token liability (so the funds stay earmarked and are not
//! re-spent), and emits a `payout_failed` event.
//!
//! Recovery is always manual; there is no automatic retry loop:
//!
//! * [`retry`] re-attempts the transfer to the record's current recipient.
//! * [`update_recipient`] redirects a failed payout to a new address.
//! * [`reclaim`] releases the liability once [`RECLAIM_TIMEOUT_SECS`] have
//!   passed since the first failure, so governance can return stuck funds.
//!
//! Authorization is the calling contract's job. These helpers only enforce
//! state transitions, so each contract decides who may retry, redirect or
//! reclaim.
//!
//! ## Storage
//!
//! Records live in persistent storage under [`PayoutKey`] and have their TTL
//! extended on every write, so unresolved failures do not expire while they
//! are still liabilities. Variant names are prefixed with `Payout` so they
//! cannot collide with a host contract's own `DataKey` encoding.

// `PayoutKey` variants share a prefix on purpose (see its docs); the SDK
// macro does not carry item-level allows through, so allow it here.
#![allow(clippy::enum_variant_names)]

use soroban_sdk::{
    contracttype, symbol_short, token, xdr::ScErrorType, Address, Env, InvokeError, Vec,
};

/// Seconds after the first failure before a failed payout may be reclaimed
/// (30 days).
pub const RECLAIM_TIMEOUT_SECS: u64 = 30 * 24 * 60 * 60;

/// Maximum number of records returned by [`list_failed`] in one call.
pub const MAX_LIST_LIMIT: u32 = 50;

/// TTL threshold / extension (in ledgers) applied to payout records. About
/// 30 and 120 days at 5s per ledger.
const TTL_THRESHOLD: u32 = 518_400;
const TTL_EXTEND_TO: u32 = 2_073_600;

/// SAC (Stellar Asset Contract) error codes from `soroban-env-host`
/// `builtin_contracts::contract_error::ContractError`.
const SAC_UNAUTHORIZED: u32 = 4;
const SAC_AUTHENTICATION: u32 = 5;
const SAC_ACCOUNT_MISSING: u32 = 6;
const SAC_BALANCE: u32 = 10;
const SAC_BALANCE_DEAUTHORIZED: u32 = 11;
const SAC_TRUSTLINE_MISSING: u32 = 13;

/// Typed result of a single token transfer attempt.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum TransferOutcome {
    /// Transfer completed.
    Success = 0,
    /// The issuer deauthorized (froze) the sender or recipient balance.
    Frozen = 1,
    /// The token rejected the transfer for a reason not covered below,
    /// e.g. a custom token's recipient blocklist or a trap inside the token.
    Blocked = 2,
    /// The recipient has no trustline (or no account) for the asset.
    MissingTrustline = 3,
    /// The paying contract does not hold enough of the token.
    InsufficientBalance = 4,
    /// The token refused authorization for the transfer.
    Unauthorized = 5,
}

/// Lifecycle of a payout tracked by a host contract.
///
/// The shared ledger only stores payouts that failed at least once, so
/// records start at `Failed`. `Pending` is used by host contracts for
/// amounts that are owed but have not been attempted yet (e.g. confirmed
/// grant milestones).
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(u32)]
pub enum PayoutStatus {
    Pending = 0,
    Paid = 1,
    Failed = 2,
    Reclaimed = 3,
}

/// Auditable record of a payout that failed at least once.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PayoutRecord {
    pub id: u64,
    pub token: Address,
    pub recipient: Address,
    pub amount: i128,
    pub status: PayoutStatus,
    /// Most recent failure reason. Stored as a fixed-size code, so the record
    /// size is bounded no matter what the token returned.
    pub reason: TransferOutcome,
    /// Number of transfer attempts, including the original one.
    pub attempts: u32,
    /// Ledger timestamp of the first failure. The reclaim timeout runs from
    /// here, so retries cannot push it back.
    pub first_failed_at: u64,
    /// Ledger timestamp of the most recent attempt.
    pub last_attempt_at: u64,
    /// Host-contract reference (grant id, award index, ...). `0` if unused.
    pub context: u64,
}

/// Result of [`pay`]: the transfer outcome and, on failure, the id of the
/// failed-payout record that now holds the liability.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PayoutResult {
    pub outcome: TransferOutcome,
    pub payout_id: Option<u64>,
}

/// Errors from the failed-payout ledger. Host contracts map these into their
/// own error enums.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum PayoutError {
    NotFound,
    /// The record is not in `Failed` status (already paid or reclaimed).
    NotFailed,
    /// The reclaim timeout has not elapsed yet.
    ReclaimTooEarly,
    /// The new recipient equals the current one.
    SameRecipient,
    /// The payout amount must be strictly positive.
    ZeroAmount,
}

/// Persistent storage keys used by the ledger. The shared `Payout` prefix is
/// deliberate: these keys live in the host contract's storage next to its own
/// `DataKey`, and the prefix keeps the encodings from colliding.
#[contracttype]
#[derive(Clone)]
pub enum PayoutKey {
    PayoutNextId,
    PayoutRecord(u64),
    /// Sum of `Failed` record amounts for a token: funds held by the contract
    /// that are owed to someone and must not be re-spent.
    PayoutLiability(Address),
}

/// Attempts `amount` of `token` from `from` to `to` without trapping.
///
/// The transfer runs through the host `try_call` path, so on failure the
/// token contract's state is rolled back and only the typed outcome is
/// returned. Non-positive amounts return `Success` without calling the token.
pub fn try_transfer(
    env: &Env,
    token: &Address,
    from: &Address,
    to: &Address,
    amount: i128,
) -> TransferOutcome {
    if amount <= 0 {
        return TransferOutcome::Success;
    }
    match token::Client::new(env, token).try_transfer(from, to, &amount) {
        Ok(Ok(())) => TransferOutcome::Success,
        // The call succeeded but returned something that is not `()`; only a
        // non-standard token can do that, so treat it as a rejection.
        Ok(Err(_)) => TransferOutcome::Blocked,
        Err(Ok(err)) => classify_error(&err),
        Err(Err(InvokeError::Contract(code))) => classify_contract_code(code),
        Err(Err(InvokeError::Abort)) => TransferOutcome::Blocked,
    }
}

fn classify_error(err: &soroban_sdk::Error) -> TransferOutcome {
    if err.is_type(ScErrorType::Contract) {
        classify_contract_code(err.get_code())
    } else if err.is_type(ScErrorType::Auth) {
        TransferOutcome::Unauthorized
    } else {
        TransferOutcome::Blocked
    }
}

fn classify_contract_code(code: u32) -> TransferOutcome {
    match code {
        SAC_BALANCE_DEAUTHORIZED => TransferOutcome::Frozen,
        SAC_TRUSTLINE_MISSING | SAC_ACCOUNT_MISSING => TransferOutcome::MissingTrustline,
        SAC_BALANCE => TransferOutcome::InsufficientBalance,
        SAC_UNAUTHORIZED | SAC_AUTHENTICATION => TransferOutcome::Unauthorized,
        _ => TransferOutcome::Blocked,
    }
}

/// Pays `amount` of `token` from the current contract to `recipient`.
///
/// On success nothing is stored. On failure a [`PayoutRecord`] is written in
/// status [`PayoutStatus::Failed`], the amount is added to the per-token
/// liability, and a `payout_failed` event is emitted.
///
/// A zero (or negative) amount is rejected with [`PayoutError::ZeroAmount`]
/// before any transfer is attempted, so meaningless payouts never reach the
/// ledger.
pub fn pay(
    env: &Env,
    token: &Address,
    recipient: &Address,
    amount: i128,
    context: u64,
) -> Result<PayoutResult, PayoutError> {
    if amount <= 0 {
        return Err(PayoutError::ZeroAmount);
    }
    let outcome = try_transfer(env, token, &env.current_contract_address(), recipient, amount);
    if outcome == TransferOutcome::Success {
        return Ok(PayoutResult {
            outcome,
            payout_id: None,
        });
    }
    let id = record_failure(env, token, recipient, amount, outcome, context);
    Ok(PayoutResult {
        outcome,
        payout_id: Some(id),
    })
}

fn record_failure(
    env: &Env,
    token: &Address,
    recipient: &Address,
    amount: i128,
    outcome: TransferOutcome,
    context: u64,
) -> u64 {
    let id: u64 = env
        .storage()
        .persistent()
        .get(&PayoutKey::PayoutNextId)
        .unwrap_or(0);
    let now = env.ledger().timestamp();
    let record = PayoutRecord {
        id,
        token: token.clone(),
        recipient: recipient.clone(),
        amount,
        status: PayoutStatus::Failed,
        reason: outcome,
        attempts: 1,
        first_failed_at: now,
        last_attempt_at: now,
        context,
    };
    let key = PayoutKey::PayoutRecord(id);
    env.storage().persistent().set(&key, &record);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    env.storage()
        .persistent()
        .set(&PayoutKey::PayoutNextId, &(id + 1));
    let liability_key = PayoutKey::PayoutLiability(token.clone());
    let liability: i128 = env
        .storage()
        .persistent()
        .get(&liability_key)
        .unwrap_or(0);
    env.storage()
        .persistent()
        .set(&liability_key, &(liability + amount));
    env.storage()
        .persistent()
        .extend_ttl(&liability_key, TTL_THRESHOLD, TTL_EXTEND_TO);
    env.events().publish(
        (symbol_short!("payout_failed"), token.clone()),
        (id, recipient.clone(), amount, outcome as u32),
    );
    id
}

/// Re-attempts a failed payout to its current recipient.
///
/// On success the record moves to [`PayoutStatus::Paid`] and the amount is
/// removed from the per-token liability. On failure the attempt counter and
/// `last_attempt_at` are updated and the new reason is stored.
pub fn retry(env: &Env, id: u64) -> Result<PayoutResult, PayoutError> {
    let key = PayoutKey::PayoutRecord(id);
    let mut record: PayoutRecord = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(PayoutError::NotFound)?;
    if record.status != PayoutStatus::Failed {
        return Err(PayoutError::NotFailed);
    }
    let outcome = try_transfer(
        env,
        &record.token,
        &env.current_contract_address(),
        &record.recipient,
        record.amount,
    );
    record.attempts += 1;
    record.last_attempt_at = env.ledger().timestamp();
    if outcome == TransferOutcome::Success {
        record.status = PayoutStatus::Paid;
        env.storage().persistent().set(&key, &record);
        env.storage()
            .persistent()
            .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
        let liability_key = PayoutKey::PayoutLiability(record.token.clone());
        let liability: i128 = env
            .storage()
            .persistent()
            .get(&liability_key)
            .unwrap_or(0);
        env.storage()
            .persistent()
            .set(&liability_key, &(liability - record.amount));
        return Ok(PayoutResult {
            outcome,
            payout_id: Some(id),
        });
    }
    record.reason = outcome;
    env.storage().persistent().set(&key, &record);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    Ok(PayoutResult {
        outcome,
        payout_id: Some(id),
    })
}

/// Redirects a failed payout to a new recipient. The transfer is not
/// attempted here; call [`retry`] afterwards.
pub fn update_recipient(
    env: &Env,
    id: u64,
    new_recipient: &Address,
) -> Result<(), PayoutError> {
    let key = PayoutKey::PayoutRecord(id);
    let mut record: PayoutRecord = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(PayoutError::NotFound)?;
    if record.status != PayoutStatus::Failed {
        return Err(PayoutError::NotFailed);
    }
    if &record.recipient == new_recipient {
        return Err(PayoutError::SameRecipient);
    }
    record.recipient = new_recipient.clone();
    env.storage().persistent().set(&key, &record);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    Ok(())
}

/// Releases the liability of a failed payout once [`RECLAIM_TIMEOUT_SECS`]
/// have elapsed since its first failure.
pub fn reclaim(env: &Env, id: u64) -> Result<(), PayoutError> {
    let key = PayoutKey::PayoutRecord(id);
    let mut record: PayoutRecord = env
        .storage()
        .persistent()
        .get(&key)
        .ok_or(PayoutError::NotFound)?;
    if record.status != PayoutStatus::Failed {
        return Err(PayoutError::NotFailed);
    }
    let now = env.ledger().timestamp();
    if now < record.first_failed_at + RECLAIM_TIMEOUT_SECS {
        return Err(PayoutError::ReclaimTooEarly);
    }
    record.status = PayoutStatus::Reclaimed;
    env.storage().persistent().set(&key, &record);
    env.storage()
        .persistent()
        .extend_ttl(&key, TTL_THRESHOLD, TTL_EXTEND_TO);
    let liability_key = PayoutKey::PayoutLiability(record.token.clone());
    let liability: i128 = env
        .storage()
        .persistent()
        .get(&liability_key)
        .unwrap_or(0);
    env.storage()
        .persistent()
        .set(&liability_key, &(liability - record.amount));
    Ok(())
}

/// Returns up to `limit` (capped at [`MAX_LIST_LIMIT`]) failed payout records.
pub fn list_failed(env: &Env, limit: u32) -> Vec<PayoutRecord> {
    let cap = if limit > MAX_LIST_LIMIT {
        MAX_LIST_LIMIT
    } else {
        limit
    };
    let next: u64 = env
        .storage()
        .persistent()
        .get(&PayoutKey::PayoutNextId)
        .unwrap_or(0);
    let mut out = Vec::new(env);
    let mut i: u64 = 0;
    while i < next && out.len() < cap {
        if let Some(record) = env
            .storage()
            .persistent()
            .get::<_, PayoutRecord>(&PayoutKey::PayoutRecord(i))
        {
            if record.status == PayoutStatus::Failed {
                out.push_back(record);
            }
        }
        i += 1;
    }
    out
}

/// Returns the total failed-payout liability for `token`.
pub fn liability(env: &Env, token: &Address) -> i128 {
    env.storage()
        .persistent()
        .get(&PayoutKey::PayoutLiability(token.clone()))
        .unwrap_or(0)
}
