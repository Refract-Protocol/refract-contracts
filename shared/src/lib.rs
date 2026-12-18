//! Pure logic shared by the Refract governance-adjacent contracts.
//!
//! Nothing here depends on the Soroban SDK, so each module can be unit tested
//! directly. Contracts map their own address type onto the `u64` handles used
//! here.

pub mod allowlist;
pub mod facility;
pub mod guardians;
pub mod loss_event;
pub mod ttl;
pub mod version;
pub mod withdrawal_queue;

pub use version::version;

/// Validates a requested TTL extension duration against the current TTL.
///
/// Returns `Err(())` when the requested duration is zero or negative, or when
/// adding it to `current_ttl` would overflow. All arithmetic stays in integer
/// units so this remains usable from `#![no_std]` crates.
pub fn validate_ttl_extension(current_ttl: u64, duration: i64) -> Result<u64, ()> {
    if duration <= 0 {
        return Err(());
    }
    let delta = duration as u64;
    current_ttl.checked_add(delta).ok_or(())
}

#[cfg(test)]
mod tests {
    use super::{validate_ttl_extension, version};

    #[test]
    fn version_accessor_matches_constant() {
        assert_eq!(version::version(), version::VERSION);
    }

    #[test]
    fn ttl_extension_rejects_zero_negative_and_overflow() {
        assert_eq!(validate_ttl_extension(100, 0), Err(()));
        assert_eq!(validate_ttl_extension(100, -1), Err(()));
        assert_eq!(validate_ttl_extension(u64::MAX, 1), Err(()));
        assert_eq!(validate_ttl_extension(100, 50), Ok(150));
    }
}
