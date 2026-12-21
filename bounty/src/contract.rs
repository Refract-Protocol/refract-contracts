use refract_interfaces::errors::BountyError;
use soroban_sdk::{contract, contractimpl, Address, Env};

use crate::{disclosure, evidence};

#[contract]
pub struct BountyContract;

#[contractimpl]
impl BountyContract {
    pub fn submit_disclosure(
        env: Env,
        reporter: Address,
        deadline: u64,
    ) -> Result<u64, BountyError> {
        disclosure::submit_disclosure(&env, reporter, deadline)
    }

    pub fn submit_evidence(
        env: Env,
        reporter: Address,
        deadline: u64,
    ) -> Result<u64, BountyError> {
        evidence::submit_evidence(&env, reporter, deadline)
    }
}
