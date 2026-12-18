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
    use super::version;
    use super::withdrawal_queue::{self, WithdrawalQueue};

    #[test]
    fn version_accessor_matches_constant() {
        assert_eq!(version::version(), version::VERSION);
    }

    #[test]
    fn enqueue_returns_error_when_queue_is_full() {
        let mut queue = WithdrawalQueue::new();
        for i in 0..withdrawal_queue::CAPACITY {
            assert!(queue.enqueue(i as u64).is_ok());
        }
        assert!(queue.enqueue(withdrawal_queue::CAPACITY as u64).is_err());
    }
}
