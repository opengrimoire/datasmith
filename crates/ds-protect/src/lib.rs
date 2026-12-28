//! Protects the values about people in a copy: what a column says about a person, secret keys, and the methods that
//! change a value.
//!
//! This crate only works with values in memory. It has no files and no database, and its errors never have a value.

pub mod change;
pub mod guess;
pub mod improve;
pub mod invent;
pub mod key;
pub mod links;
pub mod method;
pub mod number;
pub mod shape;
pub mod space;
