use alloc::vec;

use refract_interfaces::errors::GrantsError;
use soroban_sdk::{Env, String};

use crate::storage::{DataKey, Program};

/// Register a new grant program.
/// Returns `GrantsError::InvalidInput` if `name` is empty or whitespace-only.
pub fn register_program(env: &Env, id: u64, name: String) -> Result<(), GrantsError> {
    let len = name.len() as usize;

    // Reject zero-length names.
    if len == 0 {
        return Err(GrantsError::InvalidInput);
    }

    // Reject whitespace-only names.
    // soroban_sdk::String exposes copy_into_slice but no iterator, so we
    // copy into a heap-allocated buffer (SDK alloc feature) and scan it.
    let mut buf = vec![0u8; len];
    name.copy_into_slice(&mut buf);
    let all_whitespace = buf
        .iter()
        .all(|b| matches!(b, b' ' | b'\t' | b'\n' | b'\r'));
    if all_whitespace {
        return Err(GrantsError::InvalidInput);
    }

    let program = Program { id, name };
    env.storage()
        .persistent()
        .set(&DataKey::Program(id), &program);
    Ok(())
}
