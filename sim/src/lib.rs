//! Power cuts on the compiled image swap: the library on a simulated flash, cut at every point.
//!
//! The proofs of the library are about a model of flash. This crate comes to the same verdicts in
//! another way and uses nothing of the proofs. It runs the compiled code as it is, cuts the power
//! before, during and after every erase and every program step, and looks at what comes out.
//!
//! - [`case`], [`content`], [`places`]: a layout, a contract, a size, and the flash for them
//! - [`flash`]: the simulated flash, which checks every access
//! - [`device`]: the library on this flash
//! - [`on_core`]: the library as machine code on a RISC-V core, with this flash
//! - [`torn`]: what a power cut can leave behind
//! - [`due`]: what must hold
//! - [`search`], with [`choices`] and [`states`]: all states that power cuts can lead to
//! - [`written`], [`replay`], [`files`]: failures as text files that come true again
//! - [`demo`]: such a file as a story
//! - [`explore`], [`cost`]: the tables
//! - [`floor`]: the same for the lowest version that may run
//! - [`random`]: a flash whose power fails at random, for the tests
#![forbid(unsafe_code)]

pub mod case;
pub mod choices;
pub mod content;
pub mod cost;
pub mod demo;
pub mod device;
pub mod due;
pub mod explore;
pub mod files;
pub mod flash;
pub mod floor;
pub mod on_core;
pub mod places;
pub mod random;
pub mod replay;
pub mod search;
pub mod states;
pub mod torn;
pub mod written;
