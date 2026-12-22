# Pool Hardening Plan

> **Status:** Living document — updated to reflect the consolidated storage layout in `pool/src/lib.rs`.

## Purpose

This plan records the threat model, hardening rationale, and outstanding work items for the `RefractPool` contract. It is **not** a full API reference; link to [`pool/src/lib.rs`](../pool/src/lib.rs) for the current function signatures and type definitions.

---

## Threat model

| Threat | Mitigated by |
|---|---|
| Re-entrancy via token callback | Soroban host prevents re-entrant contract calls |
| Admin key compromise | Admin-rotation function (`set_admin`) requires current admin auth |
| Premium underpayment | `_calc_premium` uses integer BPS arithmetic; no floats |
| Over-utilisation | `_check_coverage_capacity` enforces `max_utilization_bps` before every policy write |
| LP rug (instant withdraw after inject) | `LastDeposit` per-provider lockup enforced in `withdraw_capital` |
| Double-claim | `PolicyStatus::Claimed` written atomically before payout |
| Oracle manipulation | Oracle readings stored per-`CoverageType`; staleness check on submission |

---

## Storage layout

The pool uses Soroban's three storage tiers. All keys are variants of the `DataKey` enum defined in [`pool/src/lib.rs`](../pool/src/lib.rs).

### Instance storage (evicted with the contract instance)

| Key | Type | Description |
|---|---|---|
| `DataKey::Admin` | `Address` | Current admin; must auth all admin-gated calls |
| `DataKey::UsdcToken` | `Address` | USDC SEP-41 token contract |
| `DataKey::PolicyRegistry` | `Address` | Wired `RefractPolicyRegistry` contract |
| `DataKey::TotalCapital` | `i128` | Total USDC deposited by LPs (net of withdrawals and payouts) |
| `DataKey::TotalCoverage` | `i128` | Sum of all active policy coverage amounts |
| `DataKey::TotalPremiums` | `i128` | Accumulated premium revenue |
| `DataKey::TotalShares` | `i128` | Total LP shares outstanding |
| `DataKey::NextPolicyId` | `u64` | Monotonic policy-id counter |
| `DataKey::PoolConfig` | `PoolConfig` | Operational parameters (rates, limits, lockup) |
| `DataKey::Initialized` | `bool` | Initialisation guard |
| `DataKey::OracleData(CoverageType)` | `OracleData` | Latest oracle reading per coverage category |

### Persistent storage (survives instance eviction)

| Key | Type | Description |
|---|---|---|
| `DataKey::Shares(Address)` | `i128` | LP share balance per provider |
| `DataKey::Policy(u64)` | `Policy` | Full policy record keyed by policy id |
| `DataKey::UserPolicies(Address)` | `Vec<u64>` | Policy-id list per holder |
| `DataKey::LastDeposit(Address)` | `u64` | Ledger timestamp of a provider's most recent deposit |

### Temporary storage

None currently used.

---

## `PoolConfig` fields

```rust
pub struct PoolConfig {
    pub base_premium_rate_bps: u32, // annual base rate in BPS, e.g. 300 = 3%
    pub max_utilization_bps: u32,   // max coverage/capital ratio in BPS, e.g. 8000 = 80%
    pub min_coverage: i128,         // minimum policy size in USDC (1e7 units)
    pub max_coverage: i128,         // maximum single-policy size in USDC (1e7 units)
    pub lockup_days: u32,           // LP lockup period in days
}
```

Defaults set at initialisation: `base_premium_rate_bps = 300`, `max_utilization_bps = 8_000`, `min_coverage = 100_000_000` (10 USDC), `max_coverage = 50_000_000_000` (5 000 USDC), `lockup_days = 7`.

---

## Outstanding hardening items

1. **Oracle freshness window** — `update_oracle` rejects submissions older than the current reading, but there is no maximum age after which a reading is considered stale for `buy_policy`. Add a `max_oracle_age_seconds` field to `PoolConfig` and check it inside `buy_policy`.
2. **Per-policy lockup enforcement** — `expire_policy` currently checks only `end_time`; add a check that the oracle has not been triggered (a triggered policy should go through `process_claim`, not `expire_policy`).
3. **Claim payout cap** — `process_claim` pays out `policy.coverage_amount` unconditionally; add a check that the payout does not exceed `TotalCapital` to prevent underflow in extreme scenarios.
4. **Admin zero-address guard** — `set_admin` should reject the zero address to prevent accidentally burning admin access.

---

## Cross-references

- Current pool contract source: [`pool/src/lib.rs`](../pool/src/lib.rs)
- Storage accounting consolidation rationale: [`docs/storage-accounting-consolidation.md`](storage-accounting-consolidation.md)

---

*Closes #763*
