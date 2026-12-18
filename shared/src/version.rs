//! Contract version type shared across contracts.
//!
//! The version is stored in contract state, so its serialized layout must not
//! change. Comparison helpers are provided here instead of exposing raw fields.

/// A semantic version triple.
///
/// Compatibility semantics: two versions are compatible when their `major`
/// components are equal. A `major` bump breaks compatibility; `minor` and
/// `patch` bumps are backwards compatible.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl Version {
    /// Returns `true` when `self` and `other` share the same `major` version.
    ///
    /// A `major` bump breaks compatibility; `minor` and `patch` bumps do not.
    pub fn is_compatible_with(&self, other: &Self) -> bool {
        self.major == other.major
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.major
            .cmp(&other.major)
            .then(self.minor.cmp(&other.minor))
            .then(self.patch.cmp(&other.patch))
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The current contract version.
pub const VERSION: Version = Version {
    major: 1,
    minor: 0,
    patch: 0,
};

/// Returns the current contract version.
pub fn version() -> Version {
    VERSION
}
