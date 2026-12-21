use soroban_sdk::contracterror;

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum GrantsError {
    InvalidInput = 1,
    NotFound = 2,
    Unauthorized = 3,
    InsufficientStake = 4,
    ConsistencyMismatch = 5,
}

#[contracterror]
#[derive(Copy, Clone, Debug, Eq, PartialEq, PartialOrd, Ord)]
#[repr(u32)]
pub enum BountyError {
    InvalidInput = 1,
    NotFound = 2,
    Unauthorized = 3,
    DisclosureWindowClosed = 4,
}
