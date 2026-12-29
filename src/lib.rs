#![doc = include_str!("../README.md")]
// Kept here instead of `[lints.rust]` in `Cargo.toml` because Cargo applies
// `[lints.rust]` to test targets too, causing `missing_docs` errors in test files.
#![warn(missing_docs)]
#![cfg_attr(docsrs, feature(doc_cfg))]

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
mod timestamp;
mod xml;

pub use crate::errors::{
    FileAttributeKind, FileError, NzbError, NzbFromBytesError, NzbFromFileError, NzbParseError, SegmentError,
    TimestampError,
};
pub use crate::file::{File, FilePath};
pub use crate::meta::{Meta, MetaBuilder};
pub use crate::nzb::{Files, Nzb, Par2};
pub use crate::segment::{Gaps, Segment, Segments};
pub use crate::timestamp::Timestamp;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_public_types_are_send_and_sync() {
        fn assert_send_sync<T: Send + Sync>() {}

        assert_send_sync::<Nzb>();
        assert_send_sync::<Files<'_>>();
        assert_send_sync::<Par2<'_>>();
        assert_send_sync::<File>();
        assert_send_sync::<FilePath<'_>>();
        assert_send_sync::<Segment>();
        assert_send_sync::<Segments<'_>>();
        assert_send_sync::<Gaps<'_>>();
        assert_send_sync::<Meta>();
        assert_send_sync::<MetaBuilder>();
        assert_send_sync::<Timestamp>();

        assert_send_sync::<iter::PathsIter<'_>>();
        assert_send_sync::<iter::PostersIter<'_>>();
        assert_send_sync::<iter::GroupsIter<'_>>();
        assert_send_sync::<iter::ExtrasIter<'_>>();
        assert_send_sync::<iter::GapsIter<'_>>();

        assert_send_sync::<TimestampError>();
        assert_send_sync::<SegmentError>();
        assert_send_sync::<FileError>();
        assert_send_sync::<NzbError>();
        assert_send_sync::<FileAttributeKind>();
        assert_send_sync::<NzbParseError>();
        assert_send_sync::<NzbFromBytesError>();
        assert_send_sync::<NzbFromFileError>();
    }
}
