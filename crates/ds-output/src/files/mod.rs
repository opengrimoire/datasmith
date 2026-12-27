//! Files that a person opens in a spreadsheet, or that another program reads.
//!
//! A workbook is one file. The other formats have one file for each table, in a folder that only has them. The new
//! files are written beside the destination and get its name at the end, so nobody sees a part of them. A folder cannot
//! replace another one in one step, so the old one is put aside first. [`put_back`] and [`remove_aside`] complete what a
//! crash left between the two steps.
//!
//! The app only removes files that it wrote and that nobody changed.

mod csv;
mod excel;
mod place;
mod writer;

pub use excel::{Extent, Misfit, is_exact, misfit, unfit};
pub use place::{Found, aside, look, put_back, remove_aside};
pub use writer::{Ready, TableFile, Writer};

#[cfg(test)]
mod tests;
