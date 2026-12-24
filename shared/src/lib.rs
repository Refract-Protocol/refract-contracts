//! Pure logic shared by the Refract governance-adjacent contracts.
//!
//! Nothing here depends on the Soroban SDK, so each module can be unit tested
//! directly. Contracts map their own address type onto the `u64` handles used
//! here.

pub mod allowlist;
pub mod facility;
pub mod fee;
pub mod guardians;
pub mod loss_event;
pub mod ttl;
pub mod version;
pub mod withdrawal_queue;

pub use version::version;

#[cfg(test)]
mod tests {
    use super::version;

    #[test]
    fn version_accessor_matches_constant() {
        assert_eq!(version::version(), version::VERSION);
    }
}
