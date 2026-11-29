# Grant Rejection Appeals and Re-Review Escalation (issue #282)

`RefractGrants` is now a Soroban contract (it was previously a plain-Rust
model with no token, storage or auth). It adds applications, an initial
review, and an appeals path for rejected applications. The milestone rules
are unchanged: amounts sum to the total, there is at least one milestone,
and confirmation happens strictly in order.

## Application lifecycle

```text
Pending ──(all reviewers voted)──▶ Approved ──fund_application──▶ Funded
   │                                   
   └──────────────────────────────▶ Rejected ──submit_appeal──▶ AppealSubmitted
                                       ▲                              │ assign_appeal_panel
                                       │ reopen_appeal (timelock)     ▼
                                    Upheld ◀── panel majority ── UnderReReview
                                       ▲                              │ tie / escalate votes
                                       │                              ▼ or stall timeout
                     final_decision ───┴── Escalated ──final_decision──▶ Overturned ──▶ Funded
                       (timelock)                         (timelock)
```

`Withdrawn` (applicant) and `Funded` are terminal.

## Rules

| Rule | Value / behaviour |
|---|---|
| Initial decision | strict majority approves; a tie or majority against rejects |
| Appeal window | `APPEAL_WINDOW_SECS` = 14 days from the decision; the last second is inclusive |
| Appeals per application | 1; the timelock can grant another with `reopen_appeal`, which opens a fresh window |
| Panel independence | no original reviewer and not the applicant; 1–7 members, no duplicates |
| Panel outcome | strict majority overturn → `Overturned`; strict majority uphold → `Upheld`; otherwise → `Escalated` |
| Reviewer unavailability | governance can replace the panel mid-review (bumps `panel_version`, discards earlier votes); after `REREVIEW_TIMEOUT_SECS` (21 days) anyone can `escalate_stalled` |
| Binding decision | `final_decision(overturn, reason_hash)`, registry `Timelock` only. Resolves `Escalated` or overrides a panel outcome |
| Timelock delay | `final_decision` and `reopen_appeal` accept only the timelock, so escalation can never bypass the delay |

## Appeal bond

The refundable anti-spam bond is implemented in
[`grants/src/bond.rs`](../grants/src/bond.rs). It is a fixed, positive `amount`
chosen when a `BondBook` is created (`BondBook::new` rejects zero and negative
amounts); there is no separate per-appeal price. `post` records one bond per
application in state `Held`, keyed by application id in the book's `bonds` map.
The bond stays there until governance settles it: `refund` returns it after a
good-faith review (`Refunded`), while `forfeit` keeps it when the application
is spam or abuse (`Forfeited`). Only governance may settle a bond, and each
bond is settled exactly once, so it cannot be refunded and forfeited or paid
out twice. `bond(application_id)` shows the current state of a posted bond.

The on-chain `submit_appeal` entrypoint in `grants/src/appeals.rs` currently
checks the applicant, appeal count and appeal window, but does not call into
`BondBook`. Under the deployed contract no bond is charged when an appeal is
filed; the bond policy above applies to application posting. If appeals are
later wired to the bond, the same amount, custody and refund conditions apply.

## Audit trail

The original decision (`Application` plus per-reviewer `ReviewRecord`) and
each appeal round (`Appeal` plus per-member `AppealVoteRecord`, keyed by
round and panel version) are stored under separate keys. Nothing is
overwritten when an appeal is filed, re-reviewed, escalated or decided.

## Events

| Topic | When |
|---|---|
| `app_new`, `rev_asgn`, `review`, `decided`, `app_wdrn`, `funded` | application lifecycle |
| `appeal` | appeal submitted (round, evidence hash) |
| `ap_panel` | panel assigned or replaced (round, version, members) |
| `ap_vote` | panel vote |
| `ap_result` | panel upheld / overturned |
| `ap_escal` | escalated (split panel or stall) |
| `ap_final` | binding timelock decision (round, outcome, reason hash) |
| `ap_reopen` | timelock granted another appeal |

Views: `get_application`, `get_review`, `get_appeal`, `get_appeal_vote`, and
`appeal_status` (status, round, appeals used / allowed, window end,
finalized).

## Tests

* `grants/src/test.rs`: window boundaries (last second accepted, +1
  rejected), ineligible panel members, duplicate appeals, reopen,
  governance override, split-panel escalation, panel replacement and stall
  escalation, terminal-state invariants, and separation of the audit trail.
* `grants/tests/appeal_e2e.rs`: rejection → appeal → independent panel
  escalates → direct governance decision refused → timelock-queued
  `final_decision` refused before ETA and applied after → funded → milestone
  release to a frozen recipient → paid on unfreeze.

Out of scope: bounty dispute resolution, legal appeals, and re-opening
applications the applicant withdrew.

## Application bond

Every grant application must post a fixed anti-spam bond before it enters
review. The bond amount is set when the `BondBook` is initialised by
governance and is the same for all applications.

| State | Meaning |
|---|---|
| `Held` | Bond posted; application under review |
| `Refunded` | Governance returned the bond after a good-faith review (approved or legitimately rejected) |
| `Forfeited` | Governance kept the bond because the application was spam or abuse |

**Where it is held.** The bond is held in the `BondBook` keyed by
application id and is locked until governance calls `refund` or `forfeit`.

**When it is returned.** Governance refunds the bond once the application
has been reviewed in good faith, regardless of the outcome (approved or
rejected). A bond is forfeited only for spam or abuse. Each application's
bond is settled exactly once — it cannot be both refunded and forfeited.
