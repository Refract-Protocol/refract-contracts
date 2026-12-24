//! Grant lifecycle state machine: allowed status transitions (issue #775).
//!
//! [`GrantStatus`] is the canonical lifecycle state of a funded grant.
//! [`GrantStatus::is_valid_transition`] enforces the documented allowed-state
//! graph so that no code path can skip a required stage (e.g. jumping from a
//! "submitted" request state directly to an "active" post-execution state
//! without going through the approval/review step).
//!
//! The full amendment, extension and termination workflow is in
//! `lifecycle.rs`; this module is separated so the state machine can be
//! compiled and tested in isolation without pulling in the full reference
//! model.

/// Lifecycle state of a funded grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GrantStatus {
    /// Created and funded; no change requested yet.
    Funded,
    /// An amendment request is open.
    AmendmentRequested,
    /// At least one amendment was executed.
    Amended,
    /// An extension request is open.
    ExtensionRequested,
    /// At least one extension was executed (and it was the latest change).
    Extended,
    /// A termination request is open.
    TerminationRequested,
    /// Terminated; earned funds may still be claimed and a refund may still be
    /// pending.
    Terminated,
    /// Final: nothing left to claim or refund.
    Closed,
}

impl GrantStatus {
    /// Returns `true` if `self → next` is listed in the documented allowed-
    /// transition graph.
    ///
    /// Every status mutation in the lifecycle must pass this guard.  It is
    /// intentionally exhaustive: anything not listed here is rejected, so
    /// adding a new state requires a deliberate update to this table.
    ///
    /// ```text
    /// Funded / Amended / Extended
    ///     → AmendmentRequested | ExtensionRequested | TerminationRequested
    ///
    /// AmendmentRequested   → Amended    (execute)
    ///                      → Funded | Amended | Extended  (reject / withdraw)
    /// ExtensionRequested   → Extended   (execute)
    ///                      → Funded | Amended | Extended
    /// TerminationRequested → Terminated (execute)
    ///                      → Funded | Amended | Extended
    ///
    /// Funded / Amended / Extended / Terminated → Closed  (settle)
    /// ```
    pub fn is_valid_transition(self, next: GrantStatus) -> bool {
        use GrantStatus::*;
        match (self, next) {
            // Filing a request from any stable state.
            (Funded | Amended | Extended, AmendmentRequested)
            | (Funded | Amended | Extended, ExtensionRequested)
            | (Funded | Amended | Extended, TerminationRequested) => true,

            // Executing an approved request.
            (AmendmentRequested, Amended)
            | (ExtensionRequested, Extended)
            | (TerminationRequested, Terminated) => true,

            // Rejecting or withdrawing a request (restore previous state).
            (AmendmentRequested | ExtensionRequested | TerminationRequested, Funded)
            | (AmendmentRequested | ExtensionRequested | TerminationRequested, Amended)
            | (AmendmentRequested | ExtensionRequested | TerminationRequested, Extended) => true,

            // Closing a fully settled grant.
            (Funded | Amended | Extended | Terminated, Closed) => true,

            // Everything else — including any transition that skips a required
            // stage — is invalid.
            _ => false,
        }
    }

    /// Returns `true` for the three states from which a new request may be filed.
    pub fn accepts_requests(self) -> bool {
        matches!(
            self,
            GrantStatus::Funded | GrantStatus::Amended | GrantStatus::Extended
        )
    }
}

#[cfg(test)]
mod tests {
    use super::GrantStatus;

    fn all_statuses() -> &'static [GrantStatus] {
        use GrantStatus::*;
        &[
            Funded,
            AmendmentRequested,
            Amended,
            ExtensionRequested,
            Extended,
            TerminationRequested,
            Terminated,
            Closed,
        ]
    }

    // ── Allowed transitions ───────────────────────────────────────────────

    #[test]
    fn funded_can_transition_to_each_request_state() {
        use GrantStatus::*;
        for next in [AmendmentRequested, ExtensionRequested, TerminationRequested] {
            assert!(
                Funded.is_valid_transition(next),
                "Funded → {next:?} must be allowed"
            );
        }
    }

    #[test]
    fn amended_and_extended_can_file_a_new_request() {
        use GrantStatus::*;
        for base in [Amended, Extended] {
            for next in [AmendmentRequested, ExtensionRequested, TerminationRequested] {
                assert!(
                    base.is_valid_transition(next),
                    "{base:?} → {next:?} must be allowed"
                );
            }
        }
    }

    #[test]
    fn request_states_execute_to_their_matching_outcome() {
        use GrantStatus::*;
        assert!(AmendmentRequested.is_valid_transition(Amended));
        assert!(ExtensionRequested.is_valid_transition(Extended));
        assert!(TerminationRequested.is_valid_transition(Terminated));
    }

    #[test]
    fn request_states_can_be_rejected_or_withdrawn_to_any_stable_state() {
        use GrantStatus::*;
        for req in [AmendmentRequested, ExtensionRequested, TerminationRequested] {
            for stable in [Funded, Amended, Extended] {
                assert!(
                    req.is_valid_transition(stable),
                    "{req:?} → {stable:?} (reject/withdraw) must be allowed"
                );
            }
        }
    }

    #[test]
    fn settled_states_can_close() {
        use GrantStatus::*;
        for s in [Funded, Amended, Extended, Terminated] {
            assert!(
                s.is_valid_transition(Closed),
                "{s:?} → Closed must be allowed"
            );
        }
    }

    // ── Rejected transitions: skip-review bug (issue #775) ────────────────

    /// A grant must NOT jump straight from a funded / stable state directly to
    /// an executed outcome without going through the request → approve → execute
    /// pipeline.  This is the "Submitted → Active skips the review stage" bug.
    ///
    /// "Submitted" = a grant in a stable state (Funded / Amended / Extended).
    /// "Active"    = a post-execution state (Amended / Extended / Terminated).
    #[test]
    fn submitted_to_active_without_review_is_rejected() {
        use GrantStatus::*;
        // Funded (Submitted) → Amended / Extended / Terminated (Active):
        // each of these skips the request-filing and approval stages.
        assert!(
            !Funded.is_valid_transition(Amended),
            "Funded → Amended must be rejected (skips request and review)"
        );
        assert!(
            !Funded.is_valid_transition(Extended),
            "Funded → Extended must be rejected (skips request and review)"
        );
        assert!(
            !Funded.is_valid_transition(Terminated),
            "Funded → Terminated must be rejected (skips request and review)"
        );
    }

    /// The happy path: Submitted → UnderReview → Active.
    /// "UnderReview" maps to the grant being in a *Request state (request filed
    /// and awaiting approval); "Active" maps to the post-execution state.
    #[test]
    fn submitted_under_review_active_succeeds() {
        use GrantStatus::*;
        // Step 1: Funded (Submitted) → AmendmentRequested (UnderReview).
        assert!(
            Funded.is_valid_transition(AmendmentRequested),
            "Funded → AmendmentRequested (file request) must be allowed"
        );
        // Step 2: AmendmentRequested (UnderReview) → Amended (Active) after approval.
        assert!(
            AmendmentRequested.is_valid_transition(Amended),
            "AmendmentRequested → Amended (execute after approval) must be allowed"
        );
    }

    #[test]
    fn request_state_to_wrong_outcome_is_rejected() {
        use GrantStatus::*;
        assert!(!AmendmentRequested.is_valid_transition(Extended));
        assert!(!AmendmentRequested.is_valid_transition(Terminated));
        assert!(!ExtensionRequested.is_valid_transition(Amended));
        assert!(!ExtensionRequested.is_valid_transition(Terminated));
        assert!(!TerminationRequested.is_valid_transition(Amended));
        assert!(!TerminationRequested.is_valid_transition(Extended));
    }

    #[test]
    fn closed_state_has_no_outgoing_transitions() {
        for next in all_statuses() {
            assert!(
                !GrantStatus::Closed.is_valid_transition(*next),
                "Closed → {next:?} must be rejected; Closed is terminal"
            );
        }
    }

    #[test]
    fn terminated_cannot_reopen() {
        use GrantStatus::*;
        for next in [
            Funded,
            AmendmentRequested,
            Amended,
            ExtensionRequested,
            Extended,
            TerminationRequested,
            Terminated,
        ] {
            assert!(
                !Terminated.is_valid_transition(next),
                "Terminated → {next:?} must be rejected"
            );
        }
    }
}
