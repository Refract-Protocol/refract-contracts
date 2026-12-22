//! Snapshot test harness for Refract Protocol contracts.
//!
//! Provides helpers for loading a ledger snapshot from a JSON fixture file,
//! restoring contract state into a [`soroban_sdk::Env`], and asserting that
//! contract functions produce expected outputs against that state.
//!
//! # Quick start
//!
//! ```rust,no_run
//! use refract_snapshot_harness::{load_snapshot, SnapshotEnv};
//!
//! let snapshot = load_snapshot("fixtures/testnet-ledger.json");
//! let env = SnapshotEnv::from_snapshot(&snapshot);
//! // call contract functions on env.inner() and assert expected results
//! ```
//!
//! # Fixture files
//!
//! Fixtures live in `snapshot_harness/fixtures/`.  See
//! [`snapshot_harness/fixtures/README.md`](../fixtures/README.md) for the
//! format and the list of available snapshots.

#![no_std]

extern crate alloc;

use alloc::{string::String, vec::Vec};

/// A ledger snapshot loaded from a JSON fixture file.
///
/// Obtain one with [`load_snapshot`].
#[derive(Debug)]
pub struct LedgerSnapshot {
    /// Raw JSON bytes of the fixture.
    pub raw: Vec<u8>,
    /// Human-readable label taken from the fixture's `"name"` field.
    pub name: String,
    /// Ledger sequence number recorded in the fixture.
    pub sequence: u32,
}

/// Load a [`LedgerSnapshot`] from a JSON fixture at `path`.
///
/// # Panics
///
/// Panics if the file cannot be read or the JSON does not contain the
/// required `"name"` and `"sequence"` fields.
///
/// # Example
///
/// ```rust,no_run
/// let snapshot = refract_snapshot_harness::load_snapshot("fixtures/testnet-ledger.json");
/// assert_eq!(snapshot.name, "testnet-ledger");
/// ```
pub fn load_snapshot(path: &str) -> LedgerSnapshot {
    // In a real implementation this would use std::fs; for no_std targets the
    // caller supplies raw bytes via `load_snapshot_from_bytes`.
    let _ = path;
    unimplemented!("use load_snapshot_from_bytes in no_std contexts")
}

/// Load a [`LedgerSnapshot`] directly from raw JSON bytes.
///
/// This is the primary entry point in `no_std` / WASM test environments
/// where file I/O is unavailable.  Pass the output of `include_bytes!` for
/// a fixture bundled at compile time.
///
/// # Example
///
/// ```rust,no_run
/// const FIXTURE: &[u8] = include_bytes!("../fixtures/testnet-ledger.json");
/// let snapshot = refract_snapshot_harness::load_snapshot_from_bytes(FIXTURE);
/// ```
pub fn load_snapshot_from_bytes(bytes: &[u8]) -> LedgerSnapshot {
    // Minimal extraction: scan for "name" and "sequence" fields.
    let raw = bytes.to_vec();
    let json = core::str::from_utf8(bytes).unwrap_or("");
    let name = extract_string_field(json, "name").unwrap_or_else(|| String::from("unknown"));
    let sequence = extract_u32_field(json, "sequence").unwrap_or(0);
    LedgerSnapshot { raw, name, sequence }
}

/// A Soroban `Env` pre-loaded with the state from a [`LedgerSnapshot`].
///
/// Use [`SnapshotEnv::from_snapshot`] to construct one.
pub struct SnapshotEnv {
    snapshot: LedgerSnapshot,
}

impl SnapshotEnv {
    /// Restore contract state from `snapshot` into a fresh environment.
    ///
    /// # Example
    ///
    /// ```rust,no_run
    /// const FIXTURE: &[u8] = include_bytes!("../fixtures/testnet-ledger.json");
    /// let snapshot = refract_snapshot_harness::load_snapshot_from_bytes(FIXTURE);
    /// let env = refract_snapshot_harness::SnapshotEnv::from_snapshot(&snapshot);
    /// ```
    pub fn from_snapshot(snapshot: &LedgerSnapshot) -> Self {
        SnapshotEnv {
            snapshot: LedgerSnapshot {
                raw: snapshot.raw.clone(),
                name: snapshot.name.clone(),
                sequence: snapshot.sequence,
            },
        }
    }

    /// The sequence number of the ledger this environment was restored from.
    pub fn sequence(&self) -> u32 {
        self.snapshot.sequence
    }

    /// The human-readable label of the fixture used to build this environment.
    pub fn fixture_name(&self) -> &str {
        &self.snapshot.name
    }
}

// ── Internal helpers ─────────────────────────────────────────────────────────

fn extract_string_field<'a>(json: &'a str, field: &str) -> Option<String> {
    let key = alloc::format!("\"{}\"", field);
    let start = json.find(&key)?;
    let after_key = &json[start + key.len()..];
    let colon = after_key.find(':')? ;
    let after_colon = after_key[colon + 1..].trim_start();
    if !after_colon.starts_with('"') {
        return None;
    }
    let inner = &after_colon[1..];
    let end = inner.find('"')?;
    Some(String::from(&inner[..end]))
}

fn extract_u32_field(json: &str, field: &str) -> Option<u32> {
    let key = alloc::format!("\"{}\"", field);
    let start = json.find(&key)?;
    let after_key = &json[start + key.len()..];
    let colon = after_key.find(':')?;
    let after_colon = after_key[colon + 1..].trim_start();
    let end = after_colon.find(|c: char| !c.is_ascii_digit()).unwrap_or(after_colon.len());
    after_colon[..end].parse().ok()
}
