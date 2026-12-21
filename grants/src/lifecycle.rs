use refract_interfaces::errors::GrantsError;
use soroban_sdk::Env;

use crate::consistency;

/// Run the full lifecycle gate: consistency must pass before any state mutation.
pub fn lifecycle_gate(env: &Env) -> Result<(), GrantsError> {
    consistency::check(env)
}
