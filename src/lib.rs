#![doc = include_str!("../README.md")]
// Kept here instead of `[lints.rust]` in `Cargo.toml` because Cargo applies
// `[lints.rust]` to test targets too, causing `missing_docs` errors in test files.
#![warn(missing_docs)]

mod errors;
mod file;
mod io;
pub mod iter;
mod meta;
mod nzb;
mod parser;
mod segment;
mod subject;
#[cfg(test)]
mod testing;
mod xml;

pub use jiff::Timestamp;

pub use crate::errors::{
    FileAttributeKind, FileError, NzbError, NzbFromBytesError, NzbFromFileError, NzbParseError, SegmentError,
};
pub use crate::file::{File, FilePath};
pub use crate::meta::{Meta, MetaBuilder};
pub use crate::nzb::{Files, Nzb, Par2};
pub use crate::segment::{Gaps, Segment, Segments};
