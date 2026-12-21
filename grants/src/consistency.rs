use refract_interfaces::errors::GrantsError;
use soroban_sdk::Env;

use crate::storage::DataKey;

/// Cross-check ledger state against stored program count.
/// Returns `GrantsError::ConsistencyMismatch` if they diverge.
pub fn check(env: &Env) -> Result<(), GrantsError> {
    let ledger_count: u64 = env
        .storage()
        .instance()
        .get(&DataKey::ProgramCount)
        .unwrap_or(0);
    let stored_count: u64 = env
        .storage()
        .instance()
        .get(&DataKey::StoredProgramCount)
        .unwrap_or(0);

    if ledger_count != stored_count {
        // Issue #752 fix: return the error instead of swallowing it.
        return Err(GrantsError::ConsistencyMismatch);
    }
    Ok(())
}
