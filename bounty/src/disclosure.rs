use refract_interfaces::errors::BountyError;
use soroban_sdk::{Address, Env};

use crate::storage::{DataKey, Disclosure};

/// Submit a disclosure for a bounty.
/// Returns `BountyError::DisclosureWindowClosed` when `now > deadline`.
/// Before this fix the expiry case collapsed into a generic error, giving
/// the reporter no way to distinguish it from a malformed payload.
pub fn submit_disclosure(env: &Env, reporter: Address, deadline: u64) -> Result<u64, BountyError> {
    let now = env.ledger().timestamp();

    // Issue #753 fix: return a specific error when the window has closed.
    if now > deadline {
        return Err(BountyError::DisclosureWindowClosed);
    }

    let id: u64 = env
        .storage()
        .instance()
        .get(&DataKey::NextId)
        .unwrap_or(0);

    let disclosure = Disclosure {
        id,
        reporter,
        deadline,
        submitted_at: now,
    };
    env.storage()
        .persistent()
        .set(&DataKey::Disclosure(id), &disclosure);
    env.storage()
        .instance()
        .set(&DataKey::NextId, &(id + 1));

    Ok(id)
}
