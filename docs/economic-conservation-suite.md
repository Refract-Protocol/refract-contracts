# Economic Conservation & Invariant Testing Suite

## Overview
This page maps the conservation and invariant checks for issues #22, #23, #28
and #29 to the tests that run them today. The checks are spread across several
crates; there is no single suite file that runs all of them.

## Where each check runs

| Check | Current test file | Status |
|---|---|---|
| Conservation of value in the backstop: `deposited = total_capital + total_drawdowns + withdrawn`, and the token balance equals `total_capital` (issues #28, #29) | `backstop/src/proptest_conservation.rs` (`drawdowns_plus_remaining_stake_equal_deposits`); `backstop/src/stress_test.rs` | Active |
| Conservation of value in arithmetic: allocations and basis-point splits sum to their inputs (issues #28, #29) | `math/src/tests.rs` (`allocate_conserves_and_is_fair`, `allocate_conserves_at_full_range`, `split_bps_conserves`, `apply_bps_floor_plus_complement_ceil_equals_amount`) | Active |
| Pro-rata share equity: a deposit mints no more shares than its share of capital, and a withdrawal never returns more than total capital (issue #28) | `pool/src/pricing_proptest.rs` (`calc_shares_never_mints_value_out_of_thin_air`, `quote_withdrawal_never_returns_more_than_total_capital`); `math/src/tests.rs` (`allocate_conserves_and_is_fair`) | Active |
| Premium monotonicity: `_calc_premium` grows with coverage and duration (issue #29) | `pool/src/pricing_proptest.rs` (`premium_is_monotonic_in_coverage_amount`, `premium_is_monotonic_in_duration`) | Active |
| Share-price monotonicity (`calc_shares_monotonic_under_price_drift`) | `pool/src/pricing_proptest.rs` (documented as GAP 3, commented out) | Removed — no active test |
| Multi-LP value conservation (`multi_lp_no_value_extraction`) | `pool/src/pricing_proptest.rs` (documented as GAP 1, commented out) | Removed — no active test |
| Authorization bounds: admin entrypoints reject unauthorized callers with `PoolError::Unauthorized` (issues #22, #23) | `pool/src/test.rs` (`auth_failure_rejected_for_unauthorized_admin_actions`, `test_set_admin_rejects_unauthorized_signer`, `test_provide_capital_rejects_unauthorized_signer`, `test_withdraw_capital_rejects_unauthorized_signer`, `test_buy_policy_rejects_unauthorized_signer`) | Active |

The former "suite" description claimed that conservation of value, pro-rata
share equity, share-price monotonicity and authorization bounds all ran from
this doc's own suite. They do not: the backstop property test and the pool
pricing property tests live in the files named above, the arithmetic checks
live in `math/src/tests.rs`, and the authorization checks live in
`pool/src/test.rs`. The two commented-out property tests listed as removed
above are design notes only and are not executed by `cargo test`.

Run the active checks with `cargo test --all` (or the individual crate's test
command). See `SPEC.md` for the mathematical statements of the invariants.

## Backstop conservation proptests

Source file: [`backstop/src/proptest_conservation.rs`](../backstop/src/proptest_conservation.rs)

This module contains property-based tests that drive `RefractBackstop` through
random sequences of deposits, drawdowns, and withdrawals and assert conservation
invariants after every step. See also [`docs/backstop-stress-testing.md`](backstop-stress-testing.md)
for the deterministic scenario harness that complements these property tests.

| Test name | Property asserted |
|---|---|
| `drawdowns_plus_remaining_stake_equal_deposits` | Across any sequence of deposits (`Op::Deposit`), drawdowns (`Op::Draw`), and partial exits (`Op::Exit`), the equation `deposited = total_capital + total_drawdowns + withdrawn` holds exactly after every operation. Additionally: (1) the token balance held by the backstop contract equals `total_capital`; (2) the token balance held by the pool address equals `total_drawdowns`; (3) `total_capital` is never negative; and (4) the sum of per-staker `drawdown_impact_of` values never exceeds `total_drawdowns`. |

The test runs 32 cases by default (`ProptestConfig { cases: 32 }`), each
consisting of 1–20 random operations drawn from the three operation types.
Deposits and exits are attributed to one of three synthetic staker addresses;
drawdown amounts are independent of any staker. A refused drawdown (amount
exceeds capital) is verified to leave all state unchanged before moving on.
