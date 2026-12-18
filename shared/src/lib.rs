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

#[cfg(test)]
mod tests {
    use super::guardians::{self, GuardianError};
    use super::version;

    #[test]
    fn version_accessor_matches_constant() {
        assert_eq!(version::version(), version::VERSION);
    }

    #[test]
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
    }
}
