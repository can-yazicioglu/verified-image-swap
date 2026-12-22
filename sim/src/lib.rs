//! The brute force: the compiled image swap on a simulated flash, with a power cut at every point.
//!
//! The proofs of the library are about a model of flash. This crate comes to the same verdicts in
//! another way and uses nothing of the proofs. It runs the compiled code as it is, cuts the power
//! before, during and after every erase and every program step, and looks at what comes out.
//!
//! - [`case`], [`content`], [`places`]: a layout, a contract, a size, and the flash for them
//! - [`flash`]: the simulated flash, which checks every access
//! - [`device`]: the library on this flash
#![forbid(unsafe_code)]

pub mod case;
pub mod content;
pub mod device;
pub mod flash;
pub mod places;
