#![no_std]

use soroban_sdk::{contracterror, contracttype, Address};

pub mod compensation;
pub mod contract;
pub mod delegation;
pub mod licensing;

#[cfg(test)]
mod test;

/// Errors shared across all grants submodules.
#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum GrantsError {
    InvalidDelegation = 1,
    ZeroCompensation = 2,
    InvalidParameter = 3,
}

/// Storage keys used by all grants submodules.
#[contracttype]
pub enum DataKey {
    Delegation(Address),
    Settlement(Address),
    Licence(Address),
}
