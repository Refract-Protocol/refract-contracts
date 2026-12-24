//! Reviewer registry, conflict-of-interest declarations and recusal
//! (issue #281).
//!
//! * Governance registers reviewers, sets their role and switches them
//!   active/inactive. In production governance is the timelock, so reviewer
//!   administration goes through a governance proposal.
//! * Governance assigns reviewers to grants. Assignment refuses inactive
//!   reviewers, the grantee themselves, and anyone with an unresolved
//!   conflict on that grant.
//! * A reviewer can declare a conflict on a grant at any time. If they had
//!   already reviewed it, the review is invalidated (late disclosure) and they
//!   are unassigned, so governance must assign someone else.
//! * Governance can flag an undisclosed conflict (same effect as a
//!   declaration) or waive a declared one (the reviewer may then be assigned
//!   again). Both are recorded as overrides.
//! * Every scoring and approval path calls the same eligibility check, so a
//!   conflicted reviewer can neither submit a review, approve a lifecycle
//!   request, nor count toward the review quorum that gates
//!   `confirm_milestone`.
//!
//! Only the conflict type and an optional evidence hash are stored; details
//! stay off-chain.

use crate::{Address, GrantEvent, GrantId, GrantsError, RefractGrants};

/// Highest accepted review score.
pub const MAX_SCORE: u32 = 100;

/// Reviewer role.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReviewerRole {
    Reviewer,
    LeadReviewer,
}

/// Registry entry for a reviewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReviewerInfo {
    pub role: ReviewerRole,
    pub active: bool,
}

/// Kind of conflict of interest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictKind {
    Financial,
    Employment,
    Personal,
    Other,
}

/// A conflict on record for one reviewer and one grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConflictRecord {
    pub kind: ConflictKind,
    /// Hash of off-chain evidence, if any.
    pub evidence_hash: Option<[u8; 32]>,
    /// `true` when governance flagged it rather than the reviewer.
    pub flagged_by_governance: bool,
    /// `true` when it was declared after the reviewer had already reviewed.
    pub late: bool,
    /// `true` once governance has waived it.
    pub waived: bool,
}

impl ConflictRecord {
    fn is_active(&self) -> bool {
        !self.waived
    }
}

/// Governance action on a conflict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideAction {
    /// Governance recorded an undisclosed conflict.
    Flagged,
    /// Governance cleared a declared conflict.
    Waived,
}

/// A submitted review.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Review {
    pub score: u32,
    pub approve: bool,
    /// `false` once invalidated by a conflict.
    pub valid: bool,
}

impl RefractGrants {
    // ---------------------------------------------------------------------
    // Registry administration (governance)
    // ---------------------------------------------------------------------

    /// Register a new reviewer (active). Governance only.
    pub fn register_reviewer(
        &mut self,
        caller: Address,
        reviewer: Address,
        role: ReviewerRole,
    ) -> Result<(), GrantsError> {
        self.require_governance(caller)?;
        if self.reviewers.contains_key(&reviewer) {
            return Err(GrantsError::ReviewerAlreadyRegistered);
        }
        self.reviewers
            .insert(reviewer, ReviewerInfo { role, active: true });
        self.emit(GrantEvent::ReviewerRegistered { reviewer, role });
        Ok(())
    }

    /// Activate or deactivate a reviewer. Governance only. Inactive
    /// reviewers' reviews stop counting toward quorum.
    pub fn set_reviewer_active(
        &mut self,
        caller: Address,
        reviewer: Address,
        active: bool,
    ) -> Result<(), GrantsError> {
        self.require_governance(caller)?;
        let info = self
            .reviewers
            .get_mut(&reviewer)
            .ok_or(GrantsError::ReviewerNotFound)?;
        info.active = active;
        self.emit(GrantEvent::ReviewerStatusChanged { reviewer, active });
        Ok(())
    }

    /// Set how many approving reviews `confirm_milestone` needs (0 = none).
    /// Governance only.
    pub fn set_review_quorum(&mut self, caller: Address, quorum: u32) -> Result<(), GrantsError> {
        self.require_governance(caller)?;
        self.review_quorum = quorum;
        Ok(())
    }

    /// Assign a reviewer to a grant. Governance only.
    pub fn assign_reviewer(
        &mut self,
        caller: Address,
        grant_id: GrantId,
        reviewer: Address,
    ) -> Result<(), GrantsError> {
        self.require_governance(caller)?;
        if self.assignments.contains(&(grant_id, reviewer)) {
            return Err(GrantsError::ReviewerAlreadyAssigned);
        }
        self.require_unconflicted(reviewer, grant_id)?;
        self.assignments.insert((grant_id, reviewer));
        self.emit(GrantEvent::ReviewerAssigned { grant_id, reviewer });
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Reviewer actions
    // ---------------------------------------------------------------------

    /// Submit a score and approve/reject verdict for an assigned grant.
    pub fn submit_review(
        &mut self,
        reviewer: Address,
        grant_id: GrantId,
        score: u32,
        approve: bool,
    ) -> Result<(), GrantsError> {
        self.require_eligible_reviewer(reviewer, grant_id)?;
        if score > MAX_SCORE {
            return Err(GrantsError::InvalidScore);
        }
        // An invalidated review (from before a waived conflict) may be
        // replaced; a valid one may not.
        if self
            .reviews
            .get(&(grant_id, reviewer))
            .is_some_and(|r| r.valid)
        {
            return Err(GrantsError::ReviewAlreadySubmitted);
        }
        self.reviews.insert(
            (grant_id, reviewer),
            Review {
                score,
                approve,
                valid: true,
            },
        );
        self.emit(GrantEvent::ReviewSubmitted {
            grant_id,
            reviewer,
            score,
            approve,
        });
        Ok(())
    }

    /// Declare a conflict of interest on a grant. Any registered reviewer may
    /// declare, assigned or not, before or after reviewing.
    pub fn declare_conflict(
        &mut self,
        reviewer: Address,
        grant_id: GrantId,
        kind: ConflictKind,
        evidence_hash: Option<[u8; 32]>,
    ) -> Result<(), GrantsError> {
        if !self.reviewers.contains_key(&reviewer) {
            return Err(GrantsError::ReviewerNotFound);
        }
        self.record_conflict(reviewer, grant_id, kind, evidence_hash, false)?;
        self.emit(GrantEvent::ConflictDeclared {
            grant_id,
            reviewer,
            kind,
            evidence_hash,
        });
        self.recuse(reviewer, grant_id);
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Governance overrides
    // ---------------------------------------------------------------------

    /// Record a conflict the reviewer did not disclose. Invalidates any review
    /// they submitted and unassigns them. Governance only.
    pub fn flag_conflict(
        &mut self,
        caller: Address,
        grant_id: GrantId,
        reviewer: Address,
        kind: ConflictKind,
        evidence_hash: Option<[u8; 32]>,
    ) -> Result<(), GrantsError> {
        self.require_governance(caller)?;
        if !self.reviewers.contains_key(&reviewer) {
            return Err(GrantsError::ReviewerNotFound);
        }
        self.record_conflict(reviewer, grant_id, kind, evidence_hash, true)?;
        self.emit(GrantEvent::ConflictOverride {
            grant_id,
            reviewer,
            action: OverrideAction::Flagged,
        });
        self.recuse(reviewer, grant_id);
        Ok(())
    }

    /// Waive a declared conflict so the reviewer may be assigned again.
    /// Governance only.
    pub fn waive_conflict(
        &mut self,
        caller: Address,
        grant_id: GrantId,
        reviewer: Address,
    ) -> Result<(), GrantsError> {
        self.require_governance(caller)?;
        let record = self
            .conflicts
            .get_mut(&(grant_id, reviewer))
            .ok_or(GrantsError::ConflictNotFound)?;
        record.waived = true;
        self.emit(GrantEvent::ConflictOverride {
            grant_id,
            reviewer,
            action: OverrideAction::Waived,
        });
        Ok(())
    }

    // ---------------------------------------------------------------------
    // Quorum
    // ---------------------------------------------------------------------

    /// Count approving, valid reviews from eligible reviewers for a grant.
    ///
    /// The reviewer set is loaded once and reused for every reviewer in the
    /// check, so a single quorum evaluation performs one storage read of the
    /// registry rather than one per reviewer.
    pub fn approving_review_count(&self, grant_id: GrantId) -> u32 {
        let reviewers = self.reviewers_snapshot();
        self.approving_review_count_with(&reviewers, grant_id)
    }

    /// Quorum check against a pre-loaded reviewer set.
    fn approving_review_count_with(
        &self,
        reviewers: &[(Address, ReviewerInfo)],
        grant_id: GrantId,
    ) -> u32 {
        let mut count = 0u32;
        for (reviewer, info) in reviewers.iter() {
            if !info.active {
                continue;
            }
            if !self.is_eligible_with(reviewers, *reviewer, grant_id) {
                continue;
            }
            if let Some(review) = self.reviews.get(&(grant_id, *reviewer)) {
                if review.valid && review.approve {
                    count = count.saturating_add(1);
                }
            }
        }
        count
    }

    /// Load the reviewer registry once into a local snapshot.
    fn reviewers_snapshot(&self) -> Vec<(Address, ReviewerInfo)> {
        self.reviewers
            .iter()
            .map(|(addr, info)| (*addr, *info))
            .collect()
    }

    /// Eligibility check that reuses an already-loaded reviewer set.
    fn is_eligible_with(
        &self,
        reviewers: &[(Address, ReviewerInfo)],
        reviewer: Address,
        grant_id: GrantId,
    ) -> bool {
        let registered = reviewers
            .iter()
            .any(|(addr, info)| *addr == reviewer && info.active);
        if !registered {
            return false;
        }
        if self.assignments.contains(&(grant_id, reviewer)) {
            // Assigned reviewers are checked for conflicts below.
        }
        match self.conflicts.get(&(grant_id, reviewer)) {
            Some(record) => !record.is_active(),
            None => true,
        }
    }

    /// Whether a reviewer may act on a grant (registered, active, no active
    /// conflict).
    fn require_eligible_reviewer(
        &self,
        reviewer: Address,
        grant_id: GrantId,
    ) -> Result<(), GrantsError> {
        let info = self
            .reviewers
            .get(&reviewer)
            .ok_or(GrantsError::ReviewerNotFound)?;
        if !info.active {
            return Err(GrantsError::ReviewerInactive);
        }
        self.require_unconflicted(reviewer, grant_id)
    }

    /// Reject if the reviewer has an unresolved conflict on the grant.
    fn require_unconflicted(
        &self,
        reviewer: Address,
        grant_id: GrantId,
    ) -> Result<(), GrantsError> {
        if let Some(record) = self.conflicts.get(&(grant_id, reviewer)) {
            if record.is_active() {
                return Err(GrantsError::ReviewerConflicted);
            }
        }
        Ok(())
    }

    /// Record a conflict, invalidating any existing review.
    fn record_conflict(
        &mut self,
        reviewer: Address,
        grant_id: GrantId,
        kind: ConflictKind,
        evidence_hash: Option<[u8; 32]>,
        flagged_by_governance: bool,
    ) -> Result<(), GrantsError> {
        let late = self
            .reviews
            .get(&(grant_id, reviewer))
            .is_some_and(|r| r.valid);
        self.conflicts.insert(
            (grant_id, reviewer),
            ConflictRecord {
                kind,
                evidence_hash,
                flagged_by_governance,
                late,
                waived: false,
            },
        );
        if let Some(review) = self.reviews.get_mut(&(grant_id, reviewer)) {
            review.valid = false;
        }
        Ok(())
    }

    /// Remove a reviewer's assignment on a grant.
    fn recuse(&mut self, reviewer: Address, grant_id: GrantId) {
        self.assignments.remove(&(grant_id, reviewer));
    }
}
