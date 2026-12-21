use soroban_sdk::{contracttype, Address, Env};

use crate::{DataKey, GrantsError};

/// An on-chain licence record.
#[contracttype]
#[derive(Clone, Debug)]
pub struct Licence {
    pub start: u64,
    pub expiry: u64,
    pub holder: Address,
}

/// Create a licence for `holder` valid from `start` until `expiry`.
///
/// Returns `Err(GrantsError::InvalidParameter)` if `expiry <= start`,
/// checked before any state is written.
pub fn create_licence(
    env: &Env,
    holder: Address,
    start: u64,
    expiry: u64,
) -> Result<(), GrantsError> {
    if expiry <= start {
        return Err(GrantsError::InvalidParameter);
    }
    let licence = Licence {
        start,
        expiry,
        holder: holder.clone(),
    };
    env.storage()
        .persistent()
        .set(&DataKey::Licence(holder), &licence);
    Ok(())
}
