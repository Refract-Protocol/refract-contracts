use refract_interfaces::errors::GrantsError;
use soroban_sdk::{contract, contractimpl, Address, Env, String};

use crate::{consistency, programs, reviewer_stake};

#[contract]
pub struct GrantsContract;

#[contractimpl]
impl GrantsContract {
    pub fn register_program(env: Env, id: u64, name: String) -> Result<(), GrantsError> {
        programs::register_program(&env, id, name)
    }

    pub fn deposit_stake(env: Env, reviewer: Address, amount: i128) -> Result<(), GrantsError> {
        reviewer_stake::deposit_stake(&env, reviewer, amount)
    }

    pub fn unstake(env: Env, reviewer: Address, amount: i128) -> Result<(), GrantsError> {
        reviewer_stake::unstake(&env, reviewer, amount)
    }

    pub fn get_stake(env: Env, reviewer: Address) -> i128 {
        reviewer_stake::get_stake(&env, reviewer)
    }

    pub fn check_consistency(env: Env) -> Result<(), GrantsError> {
        consistency::check(&env)
    }
}
