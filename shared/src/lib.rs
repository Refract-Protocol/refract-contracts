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

#[cfg(test)]
mod tests {
    use super::version::{self, Version};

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
}
