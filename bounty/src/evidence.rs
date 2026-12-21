use refract_interfaces::errors::BountyError;
use soroban_sdk::{Address, Env};

use crate::disclosure;

/// Attach evidence to a disclosure. Internally submits the disclosure record.
pub fn submit_evidence(env: &Env, reporter: Address, deadline: u64) -> Result<u64, BountyError> {
    disclosure::submit_disclosure(env, reporter, deadline)
}
