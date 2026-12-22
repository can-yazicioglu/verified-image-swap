//! What no layout can do. This module exists only for the prover.
//!
//! The three layouts are three ways to keep progress marks. The theorems here are about all ways at
//! once: any number of units, any encoding, any repair after a cut. The only restriction is that
//! the code decides from the marks alone, so that the marks it reads after a power-on fix all that
//! it does.
//!
//! - Under C2 such code has to erase a mark sector in every boot (`first_op`).
//! - If a unit that was cut can read differently every time, no such code is safe, not even for a
//!   job of two steps. If it reads the same every time, three units are enough (`steady_reads`).
mod any_code;
mod first_op;
mod steady_reads;
