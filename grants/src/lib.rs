#![no_std]

extern crate alloc;

pub mod consistency;
pub mod contract;
pub mod lifecycle;
pub mod programs;
pub mod reviewer_stake;
pub mod storage;

#[cfg(test)]
mod test;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use soroban_sdk::{contracterror, contracttype, Address};

mod contract;
pub mod audit;
pub mod lifecycle_state;
pub mod scoring;

pub use contract::{
    BumpKey, OnchainGrant, OnchainMilestone, PayoutQuote, RefractGrants,
    RefractGrantsClient,
};
pub use contract::GrantsError as ContractGrantsError;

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
