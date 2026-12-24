use crate::types::Version;
use core::cmp::Ordering;

#[test]
fn version_compare_equal() {
    let a = Version::new(1, 2, 3);
    let b = Version::new(1, 2, 3);
    assert_eq!(a.compare(&b), Ordering::Equal);
    assert_eq!(a, b);
}

#[test]
fn version_compare_greater() {
    assert_eq!(Version::new(2, 0, 0).compare(&Version::new(1, 9, 9)), Ordering::Greater);
    assert_eq!(Version::new(1, 3, 0).compare(&Version::new(1, 2, 9)), Ordering::Greater);
    assert_eq!(Version::new(1, 2, 4).compare(&Version::new(1, 2, 3)), Ordering::Greater);
    assert!(Version::new(1, 2, 4) > Version::new(1, 2, 3));
}

#[test]
fn version_compare_lesser() {
    assert_eq!(Version::new(1, 9, 9).compare(&Version::new(2, 0, 0)), Ordering::Less);
    assert_eq!(Version::new(1, 2, 9).compare(&Version::new(1, 3, 0)), Ordering::Less);
    assert_eq!(Version::new(1, 2, 3).compare(&Version::new(1, 2, 4)), Ordering::Less);
    assert!(Version::new(1, 2, 3) < Version::new(1, 2, 4));
}
