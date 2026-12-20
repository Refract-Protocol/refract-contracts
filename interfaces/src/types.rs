//! Value types shared across Refract contracts, defined once here and
//! re-exported from the crate root.
//!
//! `#[contracttype]` values are encoded by field / variant name (structs and
//! tuple enums) or by `u32` discriminant (integer enums), never by the crate
//! that declared them. A type defined here is therefore ABI-compatible with a
//! same-shaped type a legacy contract declares locally (for example
//! [`PolicyRegistration`] and `RefractPolicyRegistry`'s own copy).

use soroban_sdk::{contracttype, Address, Vec};

use crate::errors::RefractError;

// ── Numeric conventions ──────────────────────────────────────────────────────

/// A token amount denominated in **stroops** (the Stellar base unit).
///
/// Amounts use 1e7 fixed point, matching the USDC / Stellar asset convention:
/// one whole token equals [`AMOUNT_SCALE`] (`10_000_000`) stroops. For example
/// `25_000_000` is 2.5 tokens.
///
/// # Range
///
/// `Amount` is an `i128`, so the representable range is
/// `i128::MIN..=i128::MAX`. In practice amounts are non-negative and bounded
/// well below `i128::MAX`; the maximum representable value is
/// `i128::MAX` (`170_141_183_460_469_231_731_687_303_715_884_105_727`
/// stroops).
///
/// # Arithmetic
///
/// Do **not** use raw `+`, `-`, `*`, or `/` on `Amount` values: they can
/// silently overflow or truncate. Route all arithmetic through the checked
/// helpers in the `math` crate (and the local [`mul_div_floor`] /
/// [`apply_bps`] helpers), which return [`RefractError::Overflow`] instead of
/// wrapping.
pub type Amount = i128;

/// Scale of an [`Amount`]: one whole token, in stroops.
pub const AMOUNT_SCALE: Amount = 10_000_000;

/// Basis points: `10_000` is 100%.
pub type Bps = u32;

/// Denominator for [`Bps`] values.
pub const BPS_DENOM: Bps = 10_000;

/// Identifier of a policy minted by `RefractPool`.
pub type PolicyId = u64;

/// Identifier of a claim settled by `RefractPool`. The pool settles at most
/// one claim per policy, so it uses the policy id as the claim id.
pub type ClaimId = u64;

/// Identifier of a governance proposal (`RefractGovernor`).
pub type ProposalId = u64;

/// Ledger / Unix timestamp in seconds. Matches `env.ledger().timestamp()`, which
/// is `u64`; oracle and timelock timestamps use this width with no narrowing casts.
pub type Timestamp = u64;

/// Identifier of a queued timelock operation (`RefractTimelock`).
pub type OperationId = u64;

/// Identifier of a grant (`RefractGrants`).
pub type GrantId = u64;

/// Index of a milestone inside a grant (`RefractGrants`).
pub type MilestoneId = u32;

/// `floor(a * b / denom)` with overflow and zero-denominator checks.
///
/// Rounds toward negative infinity for non-negative inputs, which is the
/// direction that favours the protocol whenever the result is an amount paid
/// *out* of a contract.
pub fn mul_div_floor(a: i128, b: i128, denom: i128) -> Result<i128, RefractError> {
    if denom == 0 {
        return Err(RefractError::InvalidArgument);
    }
    a.checked_mul(b)
        .ok_or(RefractError::Overflow)?
        .checked_div(denom)
        .ok_or(RefractError::Overflow)
}

/// `amount * bps / 10_000`, rounded down.
pub fn apply_bps(amount: Amount, bps: Bps) -> Result<Amount, RefractError> {
    mul_div_floor(amount, bps as i128, BPS_DENOM as i128)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The documented 1e7 scale on [`Amount`] must match the constant exported
    /// by the `math` crate so downstream crates cannot disagree.
    #[test]
    fn amount_scale_matches_math() {
        assert_eq!(AMOUNT_SCALE, math::SCALE);
        assert_eq!(AMOUNT_SCALE, 10_000_000);
    }
}

// ── Access control ───────────────────────────────────────────────────────────

/// Named roles used by the shared access-control module
/// ([`crate::access`]).
///
/// The admin is a single address (normally the `RefractTimelock` contract)
/// that changes hands only through `propose_admin` / `accept_admin`. Every
/// other role can be held by any number of addresses and is granted or
/// revoked by the admin. The admin passes every role check.
#[contracttype]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum Role {
    /// Manages roles and admin handover. Satisfies every other role check.
    Admin = 0,
    /// Changes operating parameters (premium share, cooldown, ...).
    Operator = 1,
    /// Approves fund-moving actions (grants, bounty awards, treasury
    /// withdrawals).
    Approver = 2,
    /// Pauses and unpauses the contract.
    Pauser = 3,
    /// Replaces the contract's wasm.
    Upgrader = 4,
}

impl Role {
    /// Every role, in discriminant order.
    pub const ALL: [Role; 5] = [
        Role::Admin,
        Role::Operator,
        Role::Approver,
        Role::Pauser,
        Role::Upgrader,
    ];
}

// ── Assets ───────────────────────────────────────────────────────────────────

/// An asset a Refract contract holds or pays out.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Asset {
    /// A SEP-41 token (including Stellar Asset Contracts) at this address.
    Token(Address),
}

// ── Policy registry mirror ───────────────────────────────────────────────────

/// Coverage categories as indexed by `RefractPolicyRegistry` (encoded as
/// `u32`, matching the registry's own `CoverageType`).
#[contracttype]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum RegistryCoverageType {
    /// Stablecoin peg deviation.
    StablecoinDepeg = 0,
    /// Broad market drawdown.
    MarketCrash = 1,
    /// Collateral liquidation protection.
    LiquidationShield = 2,
    /// Smart-contract exploit.
    SmartContractRisk = 3,
    /// Parametric flight delay.
    FlightDelay = 4,
}

/// Payload of `RefractPolicyRegistry::register_policy`, field-for-field.
#[contracttype]
#[derive(Clone, Debug, PartialEq)]
pub struct PolicyRegistration {
    /// Policy id assigned by the pool.
    pub policy_id: PolicyId,
    /// Policy holder.
    pub holder: Address,
    /// Coverage category.
    pub coverage_type: RegistryCoverageType,
    /// Covered amount.
    pub coverage_amount: Amount,
    /// Premium paid upfront.
    pub premium: Amount,
    /// Unix timestamp at which coverage ends.
    pub expires_at: u64,
}

// ── Backstop ─────────────────────────────────────────────────────────────────

/// Static configuration of `RefractBackstop`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackstopConfig {
    /// The only address allowed to call `draw_down` (the `RefractPool`).
    pub pool: Address,
    /// Token staked and paid out.
    pub token: Address,
    /// Share of premium income routed to stakers.
    pub premium_share_bps: Bps,
    /// Seconds between `request_unstake` and the earliest `withdraw`.
    pub cooldown_secs: u64,
}

/// Running totals of `RefractBackstop`.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BackstopState {
    /// Shares outstanding, active and cooling down.
    pub total_shares: i128,
    /// Capital currently backing those shares.
    pub total_capital: Amount,
    /// Premium income credited to stakers so far.
    pub premium_income: Amount,
    /// Sum of every drawdown paid to the pool so far.
    pub total_drawdowns: Amount,
    /// Cumulative loss per share, scaled by `LOSS_INDEX_SCALE` in the
    /// backstop crate. Used to attribute drawdowns to stakers without
    /// iterating over them.
    pub loss_index: i128,
}

/// One staker's backstop position, as read by `RefractVeToken` to compute
/// governance weight.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct StakeInfo {
    /// Shares that are staked and not cooling down.
    pub active_shares: i128,
    /// Shares in the unstake cooldown.
    pub cooling_shares: i128,
    /// Current value of `active_shares`, rounded down.
    pub active_value: Amount,
    /// Current value of `cooling_shares`, rounded down.
    pub cooling_value: Amount,

// ── Version ──────────────────────────────────────────────────────────────────

/// A semantic version triple `(major, minor, patch)`.
///
/// Ordering is lexicographic over `(major, minor, patch)`: a version with a
/// higher `major` is greater regardless of `minor`/`patch`, and likewise for
/// `minor` before `patch`. Equality holds when all three components match.
#[contracttype]
#[derive(Clone, Copy, Debug, Eq, PartialEq, PartialOrd, Ord)]
pub struct Version {
    /// Major version component.
    pub major: u32,
    /// Minor version component.
    pub minor: u32,
    /// Patch version component.
    pub patch: u32,
}

impl Version {
    /// Compare this version against `other` using lexicographic
    /// `(major, minor, patch)` ordering.
    ///
    /// Returns [`core::cmp::Ordering::Less`] when `self` is older than
    /// `other`, [`core::cmp::Ordering::Equal`] when all three components
    /// match, and [`core::cmp::Ordering::Greater`] when `self` is newer.
    ///
    /// This mirrors the comparison logic in `shared::version` without
    /// floating point, keeping the crate `#![no_std]`.
    pub fn compare(&self, other: &Version) -> core::cmp::Ordering {
        self.major
            .cmp(&other.major)
            .then_with(|| self.minor.cmp(&other.minor))
            .then_with(|| self.patch.cmp(&other.patch))
    }
}

#[cfg(test)]
mod version_tests {
    use super::*;
    use core::cmp::Ordering;

    #[test]
    fn version_ordering_equal() {
        let a = Version { major: 1, minor: 2, patch: 3 };
        let b = Version { major: 1, minor: 2, patch: 3 };
        assert_eq!(a.compare(&b), Ordering::Equal);
        assert_eq!(a, b);
    }

    #[test]
    fn version_ordering_greater() {
        let a = Version { major: 2, minor: 0, patch: 0 };
        let b = Version { major: 1, minor: 9, patch: 9 };
        assert_eq!(a.compare(&b), Ordering::Greater);
        assert!(a > b);
    }

    #[test]
    fn version_ordering_lesser() {
        let a = Version { major: 1, minor: 2, patch: 3 };
        let b = Version { major: 1, minor: 2, patch: 4 };
        assert_eq!(a.compare(&b), Ordering::Less);
        assert!(a < b);
    }
}
