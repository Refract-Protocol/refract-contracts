//! Version comparison helpers used by both `refract-shared` and
//! `refract-interfaces`. All logic lives here so callers never
//! compare fields by hand.
//!
//! # Ordering contract
//!
//! Versions are compared lexicographically by `(major, minor, patch)`:
//! `major` is the most significant field, `patch` the least.
//! This matches conventional semantic-versioning precedence.

#![no_std]

/// Compare two `(major, minor, patch)` triples and return the
/// [`core::cmp::Ordering`] between them.
///
/// # Examples
/// ```rust
/// use core::cmp::Ordering;
/// use refract_shared::version::cmp_version;
///
/// assert_eq!(cmp_version((1, 0, 0), (1, 0, 0)), Ordering::Equal);
/// assert_eq!(cmp_version((2, 0, 0), (1, 9, 9)), Ordering::Greater);
/// assert_eq!(cmp_version((1, 2, 3), (1, 2, 4)), Ordering::Less);
/// ```
pub fn cmp_version(
    lhs: (u32, u32, u32),
    rhs: (u32, u32, u32),
) -> core::cmp::Ordering {
    lhs.0.cmp(&rhs.0)
        .then(lhs.1.cmp(&rhs.1))
        .then(lhs.2.cmp(&rhs.2))
}
