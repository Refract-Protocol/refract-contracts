use soroban_sdk::{contracttype, Address, String};

#[contracttype]
#[derive(Clone)]
pub struct Program {
    pub id: u64,
    pub name: String,
}

#[contracttype]
#[derive(Clone)]
pub enum DataKey {
    Program(u64),
    ReviewerStake(Address),
    ProgramCount,
    StoredProgramCount,
}
