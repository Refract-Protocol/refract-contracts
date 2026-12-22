# Storage Accounting Consolidation

This document records the rationale for consolidating pool storage into the single `DataKey` enum used in [`pool/src/lib.rs`](../pool/src/lib.rs).

## Background

Earlier iterations of the pool contract split state across multiple ad-hoc symbol keys. The consolidation replaced all of those with a typed `DataKey` enum so that:

- Every storage read/write is statically typed at the call site.
- Key collisions are caught at compile time (enum variants, not raw symbols).
- Storage tier (instance vs. persistent) is explicit and consistent.

## What changed

| Before (removed) | After (`DataKey` variant) |
|---|---|
| Raw `symbol_short!("ADMIN")` instance key | `DataKey::Admin` |
| Raw `symbol_short!("CONFIG")` instance key | `DataKey::PoolConfig` |
| Raw `symbol_short!("SHARES")` persistent key | `DataKey::Shares(Address)` |
| Raw `symbol_short!("POLICY")` persistent key | `DataKey::Policy(u64)` |

All other keys followed the same pattern. See [`pool/src/lib.rs`](../pool/src/lib.rs) for the complete current enum.

## Invariants preserved

- Wire/serialised representation of values is unchanged; only the key type changed.
- Instance-storage keys remain in instance storage; persistent-storage keys remain persistent.
- No data migration is required because contracts are redeployed rather than upgraded in place.
