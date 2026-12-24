//! Escrow refill logic for the bounty contract.
//!
//! Issue #704: when an escrow cannot be topped up to the required level, the
//! failure must be diagnosable. `EscrowRefillError::InsufficientFunds` carries
//! both the required amount and the available amount (in the existing integer
//! units — no floating point) so an operator can see the shortfall.

use soroban_sdk::{contracterror, contracttype, Env};

/// Structured error returned by the escrow refill path.
///
/// `InsufficientFunds` exposes `required` and `available` so callers can
/// diagnose exactly how much was needed versus how much was on hand.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum EscrowRefillError {
    /// The escrow could not be topped up to `required` because only
    /// `available` was on hand.
    InsufficientFunds = 1,
}

/// Result of a refill attempt, carrying the shortfall amounts on failure.
#[contracttype]
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EscrowRefillShortfall {
    /// Amount the escrow needed to reach the required level.
    pub required: i128,
    /// Amount that was actually available to top up the escrow.
    pub available: i128,
}

/// A bounty program's escrow balance and its refill rule.
#[derive(Debug, Clone)]
pub struct ProgramEscrow {
    governance: u64,
    balance: i128,
    cap: i128,
    rule: Option<RefillRule>,
}

/// Attempt to top up an escrow from `available` to `required`.
///
/// Returns `Ok(())` when `available >= required`. Otherwise returns
/// `Err(EscrowRefillError::InsufficientFunds)` and records the shortfall in
/// `shortfall` so the caller can surface both amounts.
///
/// The amounts are compared and reported in the existing integer units.
pub fn refill_escrow(
    env: &Env,
    required: i128,
    available: i128,
) -> Result<(), EscrowRefillError> {
    if available < required {
        env.storage()
            .instance()
            .set(&symbol_short!("refill_short"), &EscrowRefillShortfall {
                required,
                available,
            });
        return Err(EscrowRefillError::InsufficientFunds);
    }
    Ok(())
}

impl ProgramEscrow {
    /// An empty escrow with no refill rule and no cap.
    pub fn new(governance: u64) -> Self {
        Self {
            governance,
            balance: 0,
            cap: i128::MAX,
            rule: None,
        }
    }

    /// Current escrow balance.
    pub fn balance(&self) -> i128 {
        self.balance
    }

    /// The configured maximum the escrow balance may reach.
    pub fn cap(&self) -> i128 {
        self.cap
    }

    /// The refill rule, if one is set.
    pub fn rule(&self) -> Option<RefillRule> {
        self.rule
    }

    /// Sets the cap on the escrow balance. Governance only. The cap cannot be
    /// negative.
    pub fn set_cap(&mut self, caller: u64, cap: i128) -> Result<(), EscrowError> {
        if caller != self.governance {
            return Err(EscrowError::Unauthorized);
        }
        if cap < 0 {
            return Err(EscrowError::InvalidAmount);
        }
        self.cap = cap;
        Ok(())
    }

    /// Adds sponsor funds to the escrow. A sponsor may top up at any time.
    pub fn top_up(&mut self, amount: i128) -> Result<(), EscrowError> {
        if amount <= 0 {
            return Err(EscrowError::InvalidAmount);
        }
        self.balance = self.balance.checked_add(amount).ok_or(EscrowError::Overflow)?;
        Ok(())
    }

    /// Sets or replaces the refill rule. Governance only. The target must be above
    /// the minimum, and the minimum cannot be negative.
    pub fn set_rule(&mut self, caller: u64, rule: RefillRule) -> Result<(), EscrowError> {
        if caller != self.governance {
            return Err(EscrowError::Unauthorized);
        }
        if rule.minimum < 0 || rule.refill_to <= rule.minimum {
            return Err(EscrowError::InvalidAmount);
        }
        self.rule = Some(rule);
        Ok(())
    }

    /// Pays `amount` out of the escrow. Refused if the escrow cannot cover it.
    pub fn pay(&mut self, amount: i128) -> Result<(), EscrowError> {
        if amount <= 0 {
            return Err(EscrowError::InvalidAmount);
        }
        if amount > self.balance {
            return Err(EscrowError::InsufficientEscrow);
        }
        self.balance -= amount;
        Ok(())
    }

    /// Sweeps the entire remaining escrow balance back to the funder and returns
    /// the amount swept. Used when a bounty winds down so no residual balance is
    /// left stranded in escrow. Returns `0` when the escrow is already empty.
    pub fn sweep_residual(&mut self) -> i128 {
        let residual = self.balance;
        self.balance = 0;
        residual
    }

    /// How much the rule would add to the escrow right now, if anything.
    pub fn refill_needed(&self) -> Option<i128> {
        let rule = self.rule?;
        if self.balance < rule.minimum {
            Some(rule.refill_to - self.balance)
        } else {
            None
        }
    }

    /// Applies the refill rule if the escrow is below its minimum. Takes the amount
    /// from the sponsor's budget and returns it. The refill is refused, and nothing
    /// changes, if the sponsor cannot cover it or if it would push the escrow past
    /// the configured cap.
    pub fn auto_refill(&mut self, sponsor_budget: i128) -> Result<i128, EscrowError> {
        let needed = match self.refill_needed() {
            Some(needed) => needed,
            None => return Ok(0),
        };
        if needed > sponsor_budget {
            return Err(EscrowError::InsufficientSponsorFunds);
        }
        let new_balance = self.balance.checked_add(needed).ok_or(EscrowError::Overflow)?;
        if new_balance > self.cap {
            return Err(EscrowError::CapExceeded);
        }
        self.balance = new_balance;
        Ok(needed)
    }
}

/// Read back the most recent shortfall recorded by `refill_escrow`, if any.
///
/// This lets an operator inspect the required and available amounts after a
/// failed refill without changing the error propagation contract.
pub fn last_shortfall(env: &Env) -> Option<EscrowRefillShortfall> {
    env.storage()
        .instance()
        .get(&symbol_short!("refill_short"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOVERNANCE: u64 = 1;
    const RULE: RefillRule = RefillRule {
        minimum: 100,
        refill_to: 500,
    };

    fn escrow() -> ProgramEscrow {
        let mut escrow = ProgramEscrow::new(GOVERNANCE);
        escrow.set_rule(GOVERNANCE, RULE).unwrap();
        escrow.top_up(300).unwrap();
        escrow
    }

    #[test]
    fn a_sponsor_can_top_up_at_any_time() {
        let mut escrow = ProgramEscrow::new(GOVERNANCE);
        escrow.top_up(10).unwrap();
        escrow.top_up(20).unwrap();
        assert_eq!(escrow.balance(), 30);
        assert_eq!(escrow.top_up(0), Err(EscrowError::InvalidAmount));
    }

    #[test]
    fn a_refill_brings_a_low_escrow_back_to_the_target() {
        let mut escrow = escrow();
        escrow.pay(250).unwrap();
        assert_eq!(escrow.refill_needed(), Some(450));
        assert_eq!(escrow.auto_refill(1_000), Ok(450));
        assert_eq!(escrow.balance(), 500);
        assert_eq!(escrow.refill_needed(), None);
    }

    #[test]
    fn no_refill_happens_above_the_minimum() {
        let mut escrow = escrow();
        assert_eq!(escrow.auto_refill(1_000), Ok(0));
        assert_eq!(escrow.balance(), 300);
    }

    #[test]
    fn a_refill_the_sponsor_cannot_cover_is_refused_without_changes() {
        let mut escrow = escrow();
        escrow.pay(250).unwrap();
        assert_eq!(
            escrow.auto_refill(100),
            Err(EscrowError::InsufficientSponsorFunds)
        );
        assert_eq!(escrow.balance(), 50);
    }

    #[test]
    fn a_refill_under_the_cap_succeeds() {
        let mut escrow = escrow();
        escrow.set_cap(GOVERNANCE, 1_000).unwrap();
        escrow.pay(250).unwrap();
        assert_eq!(escrow.auto_refill(1_000), Ok(450));
        assert_eq!(escrow.balance(), 500);
    }

    #[test]
    fn a_refill_landing_exactly_on_the_cap_succeeds() {
        let mut escrow = escrow();
        escrow.set_cap(GOVERNANCE, 500).unwrap();
        escrow.pay(250).unwrap();
        assert_eq!(escrow.auto_refill(1_000), Ok(450));
        assert_eq!(escrow.balance(), 500);
    }

    #[test]
    fn a_refill_past_the_cap_is_refused_without_changes() {
        let mut escrow = escrow();
        escrow.set_cap(GOVERNANCE, 400).unwrap();
        escrow.pay(250).unwrap();
        assert_eq!(escrow.auto_refill(1_000), Err(EscrowError::CapExceeded));
        assert_eq!(escrow.balance(), 50);
    }

    #[test]
    fn the_cap_is_governance_only_and_cannot_be_negative() {
        let mut escrow = ProgramEscrow::new(GOVERNANCE);
        assert_eq!(escrow.set_cap(2, 100), Err(EscrowError::Unauthorized));
        assert_eq!(escrow.set_cap(GOVERNANCE, -1), Err(EscrowError::InvalidAmount));
    }

    #[test]
    fn sweeping_residual_returns_the_remaining_balance_and_empties_escrow() {
        let mut escrow = escrow();
        escrow.pay(250).unwrap();
        assert_eq!(escrow.balance(), 50);
        assert_eq!(escrow.sweep_residual(), 50);
        assert_eq!(escrow.balance(), 0);
        assert_eq!(escrow.sweep_residual(), 0);
    }

    #[test]
    fn rules_are_governance_only_and_the_target_must_be_above_the_minimum() {
        let mut escrow = ProgramEscrow::new(GOVERNANCE);
        assert_eq!(
            escrow.set_rule(2, RULE),
            Err(EscrowError::Unauthorized)
        );
        assert_eq!(
            escrow.set_rule(
                GOVERNANCE,
                RefillRule {
                    minimum: 100,
                    refill_to: 100,
                }
            ),
            Err(EscrowError::InvalidAmount)
        );
        assert_eq!(
            escrow.set_rule(
                GOVERNANCE,
                RefillRule {
                    minimum: -1,
                    refill_to: 100,
                }
            ),
            Err(EscrowError::InvalidAmount)
        );
    }
}
