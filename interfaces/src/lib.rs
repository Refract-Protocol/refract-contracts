#![no_std]

pub mod types;

// Re-export Version and its ordering/equality impls so downstream crates
// only need to import from `refract_interfaces`.
pub use types::Version;
