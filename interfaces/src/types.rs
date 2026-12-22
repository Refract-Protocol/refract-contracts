//! Core types shared across Refract Protocol crates.

use refract_shared::version::cmp_version;

/// A semantic version triple used to identify contract and protocol releases.
///
/// # Ordering contract
///
/// Versions are ordered lexicographically by `(major, minor, patch)`:
/// `major` is the most significant component, `patch` the least significant.
/// Two versions are equal only when all three components are equal.
///
/// This contract is provided by [`PartialEq`], [`Eq`], [`PartialOrd`], and
/// [`Ord`], all of which delegate to
/// [`refract_shared::version::cmp_version`] — the single source of truth
/// for version comparison logic in this workspace.
///
/// # Wire representation
///
/// `Version` is a plain struct; derive macros do not alter serialisation.
/// Adding ordering derives does **not** change how the type is encoded on
/// the wire.
///
/// # Examples
///
/// ```rust
/// use refract_interfaces::types::Version;
///
/// let v1 = Version { major: 1, minor: 0, patch: 0 };
/// let v2 = Version { major: 1, minor: 2, patch: 0 };
/// let v3 = Version { major: 2, minor: 0, patch: 0 };
///
/// assert!(v1 < v2);
/// assert!(v2 < v3);
/// assert_eq!(v1, Version { major: 1, minor: 0, patch: 0 });
/// ```
#[derive(Clone, Copy, Debug)]
pub struct Version {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        matches!(
            cmp_version((self.major, self.minor, self.patch),
                        (other.major, other.minor, other.patch)),
            core::cmp::Ordering::Equal
        )
    }
}

impl Eq for Version {}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        cmp_version(
            (self.major, self.minor, self.patch),
            (other.major, other.minor, other.patch),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::Version;
    use core::cmp::Ordering;

    fn v(major: u32, minor: u32, patch: u32) -> Version {
        Version { major, minor, patch }
    }

    // ── equality ──────────────────────────────────────────────────────────────

    #[test]
    fn equal_versions_are_eq() {
        assert_eq!(v(1, 2, 3), v(1, 2, 3));
    }

    #[test]
    fn different_patch_is_not_eq() {
        assert_ne!(v(1, 2, 3), v(1, 2, 4));
    }

    #[test]
    fn different_minor_is_not_eq() {
        assert_ne!(v(1, 2, 3), v(1, 3, 3));
    }

    #[test]
    fn different_major_is_not_eq() {
        assert_ne!(v(1, 2, 3), v(2, 2, 3));
    }

    // ── ordering by major ─────────────────────────────────────────────────────

    #[test]
    fn higher_major_is_greater() {
        assert!(v(2, 0, 0) > v(1, 9, 9));
    }

    #[test]
    fn lower_major_is_less() {
        assert!(v(0, 9, 9) < v(1, 0, 0));
    }

    // ── ordering by minor ─────────────────────────────────────────────────────

    #[test]
    fn higher_minor_is_greater_when_major_equal() {
        assert!(v(1, 3, 0) > v(1, 2, 9));
    }

    #[test]
    fn lower_minor_is_less_when_major_equal() {
        assert!(v(1, 1, 0) < v(1, 2, 0));
    }

    // ── ordering by patch ─────────────────────────────────────────────────────

    #[test]
    fn higher_patch_is_greater_when_major_minor_equal() {
        assert!(v(1, 0, 2) > v(1, 0, 1));
    }

    #[test]
    fn lower_patch_is_less_when_major_minor_equal() {
        assert!(v(1, 0, 0) < v(1, 0, 1));
    }

    // ── cmp returns correct Ordering ─────────────────────────────────────────

    #[test]
    fn cmp_equal() {
        assert_eq!(v(3, 1, 4).cmp(&v(3, 1, 4)), Ordering::Equal);
    }

    #[test]
    fn cmp_less() {
        assert_eq!(v(1, 2, 3).cmp(&v(1, 2, 4)), Ordering::Less);
    }

    #[test]
    fn cmp_greater() {
        assert_eq!(v(1, 2, 4).cmp(&v(1, 2, 3)), Ordering::Greater);
    }

    // ── wire representation is unchanged (struct fields are unmodified) ───────

    #[test]
    fn fields_are_accessible_and_unchanged() {
        let ver = v(1, 2, 3);
        assert_eq!(ver.major, 1);
        assert_eq!(ver.minor, 2);
        assert_eq!(ver.patch, 3);
    }
}
