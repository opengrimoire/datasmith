//! Messy files with known answers, for the measurements and tests of DataSmith.
//!
//! Every person, place and number here is invented by code from a seed. The same seed gives the same bytes on every
//! system. This crate is a tool for development and never ships.

pub mod apart;
pub mod case;
pub mod cases;
pub mod look;
pub mod measure;
pub mod random;
pub mod score;
pub mod structure;
pub mod truth;
pub mod words;
pub mod write;

/// The seed of the published cases.
pub const SEED: u64 = 20_260_301;

/// The year in which somebody opens the cases. It never moves, so that the measurements stay the same.
pub const THIS_YEAR: u16 = 2026;
