use soroban_sdk::{contracttype, Address};

#[contracttype]
#[derive(Clone)]
pub struct Disclosure {
    pub id: u64,
    pub reporter: Address,
    pub deadline: u64,
    pub submitted_at: u64,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Disclosure(u64),
    NextId,
}
