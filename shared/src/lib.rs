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

pub use version::{version, Version};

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
use super::version::{self, Version};
use super::validate_ttl_extension;
use super::guardians::{self, GuardianError};
    use super::version;
    use super::withdrawal_queue::{self, WithdrawalQueue};

    #[test]
    fn version_accessor_matches_constant() {
        assert_eq!(version::version(), version::VERSION);
    }

    #[test]
    fn equal_versions_are_compatible() {
        let a = Version { major: 1, minor: 2, patch: 3 };
        let b = Version { major: 1, minor: 2, patch: 3 };
        assert!(a.is_compatible_with(&b));
        assert_eq!(a.cmp(&b), core::cmp::Ordering::Equal);
    }

    #[test]
    fn patch_bumps_are_compatible() {
        let a = Version { major: 1, minor: 2, patch: 3 };
        let b = Version { major: 1, minor: 2, patch: 4 };
        assert!(a.is_compatible_with(&b));
        assert!(a < b);
    }

    #[test]
    fn major_bumps_break_compatibility() {
        let a = Version { major: 1, minor: 2, patch: 3 };
        let b = Version { major: 2, minor: 0, patch: 0 };
        assert!(!a.is_compatible_with(&b));
        assert!(a < b);
    }

    fn ttl_extension_rejects_zero_negative_and_overflow() {
        assert_eq!(validate_ttl_extension(100, 0), Err(()));
        assert_eq!(validate_ttl_extension(100, -1), Err(()));
        assert_eq!(validate_ttl_extension(u64::MAX, 1), Err(()));
        assert_eq!(validate_ttl_extension(100, 50), Ok(150));

    fn removing_unknown_guardian_returns_error_and_leaves_set_unchanged() {
        let mut set = guardians::GuardianSet::new();
        set.add(1).unwrap();
        set.add(2).unwrap();

        let result = set.remove(3);
        assert_eq!(result, Err(GuardianError::UnknownGuardian));
        assert_eq!(set.len(), 2);
        assert!(set.contains(1));
        assert!(set.contains(2));
        assert!(!set.contains(3));

    fn enqueue_returns_error_when_queue_is_full() {
        let mut queue = WithdrawalQueue::new();
        for i in 0..withdrawal_queue::CAPACITY {
            assert!(queue.enqueue(i as u64).is_ok());
        }
        assert!(queue.enqueue(withdrawal_queue::CAPACITY as u64).is_err());
}
