use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Index;
use std::path::Path;
use std::slice::{self, SliceIndex};
use std::str::FromStr;

use crate::errors::{NzbError, NzbFromBytesError, NzbFromFileError, NzbParseError};
use crate::file::File;
use crate::io;
use crate::iter;
use crate::meta::Meta;
use crate::parser::parse_files;
use crate::subject;
use crate::xml;

/// An NZB document containing metadata and file entries.
///
/// An `Nzb` always contains at least one non-`.par2` file (accessible via
/// [`files`](Self::files)), alongside any optional `.par2` recovery files
/// (accessible via [`par2`](Self::par2)) and `<head>` metadata
/// ([`meta`](Self::meta)).
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Nzb {
    meta: Meta,
    files: Vec<File>,
    #[cfg_attr(feature = "serde", serde(skip))]
    split: usize,
}

#[expect(clippy::missing_fields_in_debug, reason = "omits internal partition index")]
impl fmt::Debug for Nzb {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Nzb")
            .field("meta", &self.meta)
            .field("files", &self.files)
            .finish()
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Nzb {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        struct RawNzb {
            #[serde(default)]
            meta: Meta,
            files: Vec<File>,
        }

        let raw = RawNzb::deserialize(deserializer)?;
        Self::new(raw.meta, raw.files).map_err(serde::de::Error::custom)
    }
}

fn parse_with_limit(s: &str, limit: usize) -> Result<Nzb, NzbParseError> {
    if s.len() > limit {
        return Err(NzbParseError::SizeLimitExceeded { limit });
    }
    let nzb = xml::parse_document(s)?;
    if !nzb.root_element().has_tag_name("nzb") {
        return Err(NzbParseError::InvalidRootElement);
    }
    let meta = Meta::parse(&nzb);
    let files = parse_files(&nzb)?;
    Ok(Nzb::new(meta, files)?)
}

impl FromStr for Nzb {
    type Err = NzbParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_with_limit(s, io::MAX_INPUT_SIZE)
    }
}

impl Nzb {
    /// Creates a new [`Nzb`] instance.
    ///
    /// # Errors
    ///
    /// Returns [`NzbError::MissingFiles`] if no files are provided, or
    /// [`NzbError::OnlyPar2Files`] if all provided files are `.par2` files.
    pub fn new(meta: Meta, files: impl IntoIterator<Item = File>) -> Result<Self, NzbError> {
        let mut files: Vec<File> = files.into_iter().collect();
        if files.is_empty() {
            return Err(NzbError::MissingFiles);
        }

        files.sort_by(|a, b| a.is_par2().cmp(&b.is_par2()).then_with(|| a.cmp(b)));
        let split = files.partition_point(|f| !f.is_par2());
        if split == 0 {
            return Err(NzbError::OnlyPar2Files);
        }

        Ok(Self { meta, files, split })
    }

    /// Parses a string into an [`Nzb`] instance.
    ///
    /// Input is capped at 512 MiB to guard against excessive memory use.
    ///
    /// # Errors
    ///
    /// This function returns an [`NzbParseError`] in the following cases:
    /// - If the input exceeds the 512 MiB size limit.
    /// - If the XML is malformed and cannot be parsed.
    /// - If the NZB structure is invalid or missing required components.
    ///
    /// # Example
    ///
    /// ```rust
    /// use nzb_rs::{Nzb, NzbParseError};
    ///
    /// fn main() -> Result<(), NzbParseError> {
    ///     let xml = r#"
    ///         <?xml version="1.0" encoding="UTF-8"?>
    ///         <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    ///         <nzb
    ///             xmlns="http://www.newzbin.com/DTD/2003/nzb">
    ///             <file poster="John &lt;nzb@nowhere.example&gt;" date="1706440708" subject="[1/1] - &quot;Big Buck Bunny - S01E01.mkv&quot; yEnc (1/2) 1478616">
    ///                 <groups>
    ///                     <group>alt.binaries.boneless</group>
    ///                 </groups>
    ///                 <segments>
    ///                     <segment bytes="739067" number="1">9cacde4c986547369becbf97003fb2c5-9483514693959@example</segment>
    ///                     <segment bytes="739549" number="2">70a3a038ce324e618e2751e063d6a036-7285710986748@example</segment>
    ///                 </segments>
    ///             </file>
    ///         </nzb>
    ///         "#;
    ///     let nzb = Nzb::parse(xml)?;
    ///     println!("{:#?}", nzb);
    ///     assert_eq!(nzb.files().primary().path().map(|p| p.name()), Some("Big Buck Bunny - S01E01.mkv"));
    ///     Ok(())
    /// }
    /// ```
    pub fn parse(nzb: impl AsRef<str>) -> Result<Self, NzbParseError> {
        nzb.as_ref().parse()
    }

    /// Parses raw UTF-8 or gzip-compressed bytes into an [`Nzb`] instance.
    ///
    /// Gzip-compressed input is detected automatically and decompressed when
    /// the default `gzip` feature is enabled. Input (both raw and decompressed)
    /// is capped at 512 MiB to guard against excessive memory use and
    /// decompression bombs, and must be valid UTF-8 regardless of any `encoding`
    /// attribute in the XML declaration.
    ///
    /// # Errors
    ///
    /// Returns [`NzbFromBytesError`] if the input size limit is exceeded,
    /// decompression fails, gzip support is disabled for compressed input,
    /// the input is not valid UTF-8, or the NZB is invalid.
    ///
    /// # Example
    ///
    /// ```rust
    /// use nzb_rs::Nzb;
    ///
    /// fn main() -> Result<(), Box<dyn std::error::Error>> {
    ///     let bytes = std::fs::read("tests/nzbs/big_buck_bunny.nzb")?;
    ///     let nzb = Nzb::from_bytes(&bytes)?;
    ///     assert_eq!(nzb.files().primary().path().map(|p| p.name()), Some("Big Buck Bunny - S01E01.mkv"));
    ///     Ok(())
    /// }
    /// ```
    pub fn from_bytes(bytes: impl AsRef<[u8]>) -> Result<Self, NzbFromBytesError> {
        let xml = io::decode_bytes(bytes.as_ref())?;
        Ok(Self::parse(xml)?)
    }

    /// Reads and parses a file into an [`Nzb`] instance.
    ///
    /// Supports both uncompressed and gzip-compressed NZB files (gzip requires
    /// the default `gzip` feature), detected from the file contents rather than
    /// the file extension. Input (both raw file size and decompressed size) is
    /// capped at 512 MiB, and must be valid UTF-8 regardless of any `encoding`
    /// attribute in the XML declaration.
    ///
    /// # Errors
    ///
    /// Returns [`NzbFromFileError`] if the file cannot be read, the size limit
    /// is exceeded, decompression fails, gzip support is disabled for a
    /// compressed file, the contents are not valid UTF-8, or the NZB is invalid.
    ///
    /// # Example
    ///
    /// ```rust
    /// use nzb_rs::{Nzb, NzbFromFileError};
    ///
    /// fn main() -> Result<(), NzbFromFileError> {
    ///     let nzb = Nzb::from_file("tests/nzbs/big_buck_bunny.nzb")?;
    ///     println!("{:#?}", nzb);
    ///     assert_eq!(nzb.files().primary().path().map(|p| p.name()), Some("Big Buck Bunny - S01E01.mkv"));
    ///     Ok(())
    /// }
    /// ```
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, NzbFromFileError> {
        let path = path.as_ref();
        let bytes = io::read_file(path)?;
        Self::from_bytes(&bytes).map_err(|err| NzbFromFileError::from_bytes_error(err, path.to_path_buf()))
    }

    /// Optional creator-definable metadata for the contents of the NZB.
    #[inline]
    #[must_use]
    pub fn meta(&self) -> &Meta {
        &self.meta
    }

    /// All `<file>` entries in the NZB, with non-`.par2` content files first followed by `.par2` files.
    #[inline]
    #[must_use]
    pub fn entries(&self) -> &[File] {
        &self.files
    }

    /// Borrowed view over the non-`.par2` content files in the NZB.
    #[inline]
    #[must_use]
    pub fn files(&self) -> Files<'_> {
        debug_assert!(self.split > 0);
        Files(&self.files[..self.split])
    }

    /// Borrowed view over the `.par2` repair files in the NZB.
    #[inline]
    #[must_use]
    pub fn par2(&self) -> Par2<'_> {
        Par2(self)
    }

    /// Total size of all entries (content and `.par2` files) in bytes.
    #[inline]
    #[must_use]
    pub fn size(&self) -> u64 {
        self.files.iter().fold(0u64, |acc, f| acc.saturating_add(f.size()))
    }

    /// Iterator over extracted [`FilePath`](crate::FilePath) values across all entries in the NZB.
    ///
    /// Entries whose subject does not contain an extractable file path are skipped.
    #[inline]
    pub fn paths(&self) -> iter::PathsIter<'_> {
        iter::PathsIter::new(&self.files)
    }

    /// Iterator over unique posters across all entries in the NZB.
    pub fn posters(&self) -> iter::PostersIter<'_> {
        iter::PostersIter::new(&self.files)
    }

    /// Iterator over unique groups across all entries in the NZB.
    pub fn groups(&self) -> iter::GroupsIter<'_> {
        iter::GroupsIter::new(&self.files)
    }
}

/// Borrowed view over the non-empty, sorted non-`.par2` content files of an [`Nzb`],
/// returned by [`Nzb::files`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Files<'a>(&'a [File]);

impl<'a> Files<'a> {
    /// Returns the underlying slice of content files.
    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &'a [File] {
        self.0
    }

    /// Returns an iterator over the content files.
    #[inline]
    pub fn iter(&self) -> slice::Iter<'a, File> {
        self.0.iter()
    }

    /// Number of content files. Always at least `1`.
    #[expect(clippy::len_without_is_empty, reason = "Files is always non-empty")]
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns a content file or subslice depending on the index, or [`None`] if out of bounds.
    #[inline]
    #[must_use]
    pub fn get<I: SliceIndex<[File]>>(&self, index: I) -> Option<&'a I::Output> {
        self.0.get(index)
    }

    /// First content file in sort order.
    #[inline]
    #[must_use]
    pub fn first(&self) -> &'a File {
        self.0.first().expect("files should be non-empty")
    }

    /// Last content file in sort order.
    #[inline]
    #[must_use]
    pub fn last(&self) -> &'a File {
        self.0.last().expect("files should be non-empty")
    }

    /// The main content file (episode, movie, etc.) in the NZB.
    ///
    /// Determined by finding the largest non-`.par2` file, breaking size ties
    /// in favor of the first file.
    #[inline]
    #[must_use]
    pub fn primary(&self) -> &'a File {
        self.0
            .iter()
            .map(|file| (file, file.size()))
            .reduce(|best, candidate| if candidate.1 > best.1 { candidate } else { best })
            .map(|(file, _)| file)
            .expect("files should be non-empty")
    }

    /// Total size of all content files in bytes.
    #[inline]
    #[must_use]
    pub fn size(&self) -> u64 {
        self.0.iter().fold(0u64, |acc, f| acc.saturating_add(f.size()))
    }

    /// Iterator over extracted [`FilePath`](crate::FilePath) values across the content files.
    ///
    /// Entries whose subject does not contain an extractable file path are skipped.
    #[inline]
    pub fn paths(&self) -> iter::PathsIter<'a> {
        iter::PathsIter::new(self.0)
    }

    /// Iterator over unique posters across the content files.
    pub fn posters(&self) -> iter::PostersIter<'a> {
        iter::PostersIter::new(self.0)
    }

    /// Iterator over unique groups across the content files.
    pub fn groups(&self) -> iter::GroupsIter<'a> {
        iter::GroupsIter::new(self.0)
    }

    /// Returns [`true`] if any content file has the specified extension.
    ///
    /// Compares case-insensitively after trimming whitespace and stripping a single leading dot.
    #[must_use]
    pub fn has_extension(&self, ext: impl AsRef<str>) -> bool {
        let ext = subject::normalize_ext(ext.as_ref());
        if ext.is_empty() {
            return false;
        }
        self.paths()
            .filter_map(|p| p.extension())
            .any(|file_ext| file_ext.eq_ignore_ascii_case(ext))
    }

    /// Returns [`true`] if files matching `predicate` make up at least 50% of the
    /// content size (or at least 50% of the content file count when total content size is `0`).
    fn has_majority(&self, mut predicate: impl FnMut(&File) -> bool) -> bool {
        let total = self.size();

        if total == 0 {
            let true_at = self.0.len().div_ceil(2);
            let false_at = self.0.len() / 2 + 1;
            let mut matched = 0usize;
            let mut unmatched = 0usize;

            for file in self.0 {
                if predicate(file) {
                    matched += 1;
                    if matched >= true_at {
                        return true;
                    }
                } else {
                    unmatched += 1;
                    if unmatched >= false_at {
                        return false;
                    }
                }
            }
            return matched >= unmatched;
        }

        // Only early-exit when `total` did not saturate at `u64::MAX`, so the
        // threshold matches the exact saturating comparison `matched >= unmatched`.
        let can_early_exit = total < u64::MAX;
        let true_at = total.div_ceil(2);
        let false_at = total / 2 + 1;
        let mut matched: u64 = 0;
        let mut unmatched: u64 = 0;

        for file in self.0 {
            let size = file.size();
            if size == 0 {
                continue;
            }
            if predicate(file) {
                matched = matched.saturating_add(size);
                if can_early_exit && matched >= true_at {
                    return true;
                }
            } else {
                unmatched = unmatched.saturating_add(size);
                if can_early_exit && unmatched >= false_at {
                    return false;
                }
            }
        }

        matched >= unmatched
    }

    /// Returns [`true`] if `.rar` files make up at least 50% of the content size
    /// (or at least 50% of the content file count when total content size is `0`).
    #[must_use]
    pub fn is_rar(&self) -> bool {
        self.has_majority(File::is_rar)
    }

    /// Returns [`true`] if obfuscated files make up at least 50% of the content size
    /// (or at least 50% of the content file count when total content size is `0`).
    #[must_use]
    pub fn is_obfuscated(&self) -> bool {
        self.has_majority(File::is_obfuscated)
    }
}

impl AsRef<[File]> for Files<'_> {
    #[inline]
    fn as_ref(&self) -> &[File] {
        self.0
    }
}

impl<'a> From<Files<'a>> for &'a [File] {
    #[inline]
    fn from(files: Files<'a>) -> Self {
        files.0
    }
}

impl<I: SliceIndex<[File]>> Index<I> for Files<'_> {
    type Output = I::Output;

    #[inline]
    fn index(&self, index: I) -> &Self::Output {
        &self.0[index]
    }
}

impl<'a> IntoIterator for Files<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &Files<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Borrowed view over the sorted `.par2` repair files of an [`Nzb`],
/// returned by [`Nzb::par2`].
#[derive(Copy, Clone)]
pub struct Par2<'a>(&'a Nzb);

impl<'a> Par2<'a> {
    /// Returns the underlying slice of `.par2` files.
    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &'a [File] {
        &self.0.files[self.0.split..]
    }

    /// Returns an iterator over the `.par2` files.
    #[inline]
    pub fn iter(&self) -> slice::Iter<'a, File> {
        self.as_slice().iter()
    }

    /// Number of `.par2` files.
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// Returns [`true`] if the NZB contains no `.par2` files.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// Returns a `.par2` file or subslice depending on the index, or [`None`] if out of bounds.
    #[inline]
    #[must_use]
    pub fn get<I: SliceIndex<[File]>>(&self, index: I) -> Option<&'a I::Output> {
        self.as_slice().get(index)
    }

    /// First `.par2` file in sort order, or [`None`] if empty.
    #[inline]
    #[must_use]
    pub fn first(&self) -> Option<&'a File> {
        self.as_slice().first()
    }

    /// Last `.par2` file in sort order, or [`None`] if empty.
    #[inline]
    #[must_use]
    pub fn last(&self) -> Option<&'a File> {
        self.as_slice().last()
    }

    /// Total size of all `.par2` files in bytes.
    #[inline]
    #[must_use]
    pub fn size(&self) -> u64 {
        self.as_slice().iter().fold(0u64, |acc, f| acc.saturating_add(f.size()))
    }

    /// Percentage of the total NZB size made up by `.par2` files.
    ///
    /// Returns `0.0` if the total NZB size is `0`.
    #[inline]
    #[must_use]
    pub fn percentage(&self) -> f64 {
        let par2 = self.size();
        if par2 == 0 {
            return 0.0;
        }
        let par2 = par2 as f64;
        let total = par2 + self.0.files().size() as f64;
        (par2 / total) * 100.0
    }

    /// Iterator over extracted [`FilePath`](crate::FilePath) values across the `.par2` files.
    ///
    /// Entries whose subject does not contain an extractable file path are skipped.
    #[inline]
    pub fn paths(&self) -> iter::PathsIter<'a> {
        iter::PathsIter::new(self.as_slice())
    }

    /// Iterator over unique posters across the `.par2` files.
    pub fn posters(&self) -> iter::PostersIter<'a> {
        iter::PostersIter::new(self.as_slice())
    }

    /// Iterator over unique groups across the `.par2` files.
    pub fn groups(&self) -> iter::GroupsIter<'a> {
        iter::GroupsIter::new(self.as_slice())
    }
}

impl fmt::Debug for Par2<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Par2").field(&self.as_slice()).finish()
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Par2<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.as_slice().serialize(serializer)
    }
}

impl PartialEq for Par2<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for Par2<'_> {}

impl PartialOrd for Par2<'_> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Par2<'_> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_slice().cmp(other.as_slice())
    }
}

impl Hash for Par2<'_> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

impl AsRef<[File]> for Par2<'_> {
    #[inline]
    fn as_ref(&self) -> &[File] {
        self.as_slice()
    }
}

impl<'a> From<Par2<'a>> for &'a [File] {
    #[inline]
    fn from(par2: Par2<'a>) -> Self {
        par2.as_slice()
    }
}

impl<I: SliceIndex<[File]>> Index<I> for Par2<'_> {
    type Output = I::Output;

    #[inline]
    fn index(&self, index: I) -> &Self::Output {
        &self.as_slice()[index]
    }
}

impl<'a> IntoIterator for Par2<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a> IntoIterator for &Par2<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;
    use crate::segment::Segment;
    #[cfg(feature = "gzip")]
    use crate::testing::gzip;
    use crate::testing::{Fixture, TestFile, nzb};
    use crate::timestamp::Timestamp;

    #[test]
    fn test_primary_picks_first_largest_on_size_tie() {
        let nzb = nzb([
            TestFile::new(r#"[1/3] - "movie.part01.rar" yEnc (1/1) 500"#).size(500),
            TestFile::new(r#"[2/3] - "movie.part02.rar" yEnc (1/1) 500"#).size(500),
            TestFile::new(r#"[3/3] - "movie.part03.rar" yEnc (1/1) 200"#).size(200),
        ]);

        assert_eq!(nzb.files().primary().path().unwrap().name(), "movie.part01.rar");
    }

    #[test]
    fn test_par2_percentage_zero_total_size_returns_zero() {
        let nzb = nzb([
            TestFile::new(r#""movie.mkv""#).size(0),
            TestFile::new(r#""movie.par2""#).size(0),
        ]);

        assert_eq!(nzb.size(), 0);
        assert_eq!(nzb.par2().percentage(), 0.0);
    }

    #[rstest]
    #[case::plain("spec_example.nzb")]
    #[cfg_attr(feature = "gzip", case::gzip("spec_example.nzb.gz"))]
    fn test_from_bytes_valid(#[case] name: &str) {
        let bytes = Fixture::new(name).bytes();
        let nzb = Nzb::from_bytes(&bytes).unwrap();
        assert_eq!(nzb.files().primary().path().unwrap().name(), "abc-mr2a.r01");
    }

    #[rstest]
    #[case::plain(b"<not-nzb/>".to_vec())]
    #[cfg_attr(feature = "gzip", case::gzip(gzip(b"<not-nzb/>")))]
    fn test_from_bytes_parse_error(#[case] bytes: Vec<u8>) {
        let err = Nzb::from_bytes(&bytes).unwrap_err();
        assert!(matches!(
            err,
            NzbFromBytesError::Parse(NzbParseError::InvalidRootElement)
        ));
    }

    #[test]
    fn test_from_bytes_invalid_utf8() {
        let err = Nzb::from_bytes([0xff, 0xfe]).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::Utf8(_)));
    }

    #[cfg(feature = "gzip")]
    #[test]
    fn test_from_bytes_corrupt_gzip() {
        let corrupt = [0x1f, 0x8b, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03, 0xff, 0xff];
        let err = Nzb::from_bytes(corrupt).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::Gzip(_)));
    }

    #[cfg(feature = "gzip")]
    #[test]
    fn test_from_bytes_gzip_invalid_utf8() {
        let compressed = gzip([0xff, 0xfe, 0xfd]);

        let err = Nzb::from_bytes(&compressed).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::Utf8(_)));
    }

    #[cfg(not(feature = "gzip"))]
    #[test]
    fn test_from_bytes_gzip_unsupported() {
        let bytes = Fixture::new("spec_example.nzb.gz").bytes();
        let err = Nzb::from_bytes(&bytes).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::GzipUnsupported));
    }

    #[test]
    fn test_nzb_new_validation_partitioning_and_par2_view() {
        let par2_first = TestFile::new(r#"[1/4] - "movie.par2""#)
            .poster("p-par")
            .group("g.par")
            .size(100)
            .build();
        let par2_vol = TestFile::new(r#"[3/4] - "movie.vol00+01.par2""#)
            .poster("p-par")
            .group("g.par")
            .size(200)
            .build();
        let mkv = TestFile::new(r#"[4/4] - "movie.mkv""#)
            .poster("p-main")
            .group("g.main")
            .size(1000)
            .build();
        let nfo = TestFile::new(r#"[2/4] - "movie.nfo""#)
            .poster("p-nfo")
            .group("g.nfo")
            .size(50)
            .build();

        assert_eq!(Nzb::new(Meta::new(), []), Err(NzbError::MissingFiles));
        assert_eq!(
            Nzb::new(Meta::new(), [par2_first.clone()]),
            Err(NzbError::OnlyPar2Files)
        );

        let nzb = nzb([par2_vol, mkv, par2_first, nfo]);

        // Entries are partitioned: content files sorted first, then par2 files sorted.
        assert_eq!(
            nzb.paths().collect::<Vec<_>>(),
            ["movie.nfo", "movie.mkv", "movie.par2", "movie.vol00+01.par2"]
        );
        assert_eq!(
            nzb.paths().rev().collect::<Vec<_>>(),
            ["movie.vol00+01.par2", "movie.par2", "movie.mkv", "movie.nfo"]
        );
        assert_eq!(nzb.entries().len(), 4);
        assert_eq!(nzb.size(), 1350);
        assert_eq!(nzb.posters().len(), 3);
        assert_eq!(nzb.posters().collect::<Vec<_>>(), ["p-main", "p-nfo", "p-par"]);
        assert_eq!(nzb.groups().len(), 3);
        assert_eq!(nzb.groups().collect::<Vec<_>>(), ["g.main", "g.nfo", "g.par"]);

        let files = nzb.files();
        assert_eq!(files.len(), 2);
        assert_eq!(files.size(), 1050);
        assert_eq!(files.first().path().unwrap().name(), "movie.nfo");
        assert_eq!(files.last().path().unwrap().name(), "movie.mkv");
        assert_eq!(files.primary().path().unwrap().name(), "movie.mkv");
        assert_eq!(files.get(1).unwrap().path().unwrap().name(), "movie.mkv");
        assert_eq!(files.get(2), None);
        assert_eq!(files.get(..2).unwrap().len(), 2);
        assert_eq!(files[0].path().unwrap().name(), "movie.nfo");
        assert_eq!(files[..2].len(), 2);
        assert_eq!(files.as_ref().len(), 2);
        let files_slice: &[File] = nzb.files().into();
        assert_eq!(files_slice.len(), 2);
        assert_eq!(files.into_iter().count(), 2);
        assert_eq!((&files).into_iter().count(), 2);
        assert!(files.has_extension("mkv"));
        assert!(!files.has_extension("par2"));
        assert_eq!(files.paths().collect::<Vec<_>>(), ["movie.nfo", "movie.mkv"]);
        assert_eq!(files.posters().collect::<Vec<_>>(), ["p-main", "p-nfo"]);
        assert_eq!(files.groups().collect::<Vec<_>>(), ["g.main", "g.nfo"]);

        let par2 = nzb.par2();
        assert!(!par2.is_empty());
        assert_eq!(par2.len(), 2);
        assert_eq!(par2.size(), 300);
        assert!((par2.percentage() - (300.0 / 1350.0 * 100.0)).abs() < 1e-12);
        assert_eq!(par2.first().unwrap().path().unwrap().name(), "movie.par2");
        assert_eq!(par2.last().unwrap().path().unwrap().name(), "movie.vol00+01.par2");
        assert_eq!(par2.get(1).unwrap().path().unwrap().name(), "movie.vol00+01.par2");
        assert_eq!(par2.get(2), None);
        assert_eq!(par2.get(..2).unwrap().len(), 2);
        assert_eq!(par2[0].path().unwrap().name(), "movie.par2");
        assert_eq!(par2[1..2].len(), 1);
        assert_eq!(par2.as_ref().len(), 2);
        let par2_slice: &[File] = nzb.par2().into();
        assert_eq!(par2_slice.len(), 2);
        assert_eq!(par2.into_iter().count(), 2);
        assert_eq!((&par2).into_iter().count(), 2);
        assert_eq!(par2.paths().collect::<Vec<_>>(), ["movie.par2", "movie.vol00+01.par2"]);
        assert_eq!(
            par2.paths().rev().collect::<Vec<_>>(),
            ["movie.vol00+01.par2", "movie.par2"]
        );
        assert_eq!(par2.posters().collect::<Vec<_>>(), ["p-par"]);
        assert_eq!(par2.groups().collect::<Vec<_>>(), ["g.par"]);

        // Debug omits internal partition offset and Par2 formats as a tuple of its slice.
        assert!(!format!("{nzb:?}").contains("split"));
        assert!(format!("{par2:?}").starts_with("Par2(["));
    }

    #[test]
    fn test_empty_par2_view() {
        let nzb = nzb([TestFile::new(r#""movie.mkv""#).size(500)]);

        let par2 = nzb.par2();
        assert!(par2.is_empty());
        assert_eq!(par2.len(), 0);
        assert_eq!(par2.first(), None);
        assert_eq!(par2.last(), None);
        assert_eq!(par2.get(0), None);
        assert_eq!(par2.size(), 0);
        assert_eq!(par2.percentage(), 0.0);
        assert_eq!(par2.paths().count(), 0);
        assert_eq!(par2.posters().len(), 0);
        assert_eq!(par2.groups().len(), 0);
    }

    #[rstest]
    #[case::scene_release(vec![
        TestFile::new(r#"[1/4] - "release.rar""#).size(500_000),
        TestFile::new(r#"[2/4] - "release.r00""#).size(500_000),
        TestFile::new(r#"[3/4] - "release.nfo""#).size(2_000),
        TestFile::new(r#"[4/4] - "release.par2""#).size(200_000),
    ])]
    #[case::exact_half_split(vec![
        TestFile::new(r#""archive.rar""#).size(100),
        TestFile::new(r#""video.mkv""#).size(100),
    ])]
    #[case::odd_majority(vec![
        TestFile::new(r#""archive.rar""#).size(51),
        TestFile::new(r#""video.mkv""#).size(50),
    ])]
    #[case::late_tie(vec![
        TestFile::new(r#"[1/3] - "video.mkv""#).size(100),
        TestFile::new(r#"[2/3] - "a.rar""#).size(50),
        TestFile::new(r#"[3/3] - "b.r00""#).size(50),
    ])]
    #[case::zero_size_half(vec![
        TestFile::new(r#""archive.rar""#).size(0),
        TestFile::new(r#""video.mkv""#).size(0),
    ])]
    fn test_files_is_rar_true(#[case] files: Vec<TestFile>) {
        assert!(nzb(files).files().is_rar());
    }

    #[rstest]
    #[case::odd_minority(vec![
        TestFile::new(r#""archive.rar""#).size(50),
        TestFile::new(r#""video.mkv""#).size(51),
    ])]
    #[case::mixed_zero_bytes(vec![
        TestFile::new(r#""video.mkv""#).size(100),
        TestFile::new(r#""a.rar""#).size(0),
        TestFile::new(r#""b.r00""#).size(0),
    ])]
    #[case::zero_size_minority(vec![
        TestFile::new(r#""archive.rar""#).size(0),
        TestFile::new(r#""video1.mkv""#).size(0),
        TestFile::new(r#""video2.mkv""#).size(0),
    ])]
    fn test_files_is_rar_false(#[case] files: Vec<TestFile>) {
        assert!(!nzb(files).files().is_rar());
    }

    #[rstest]
    #[case::mostly_obfuscated(vec![
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(10_000),
        TestFile::new(r#""Big Buck Bunny - S01E01.nfo""#).size(100),
    ])]
    #[case::exact_half_split(vec![
        TestFile::new(r#""Big Buck Bunny - S01E01.mkv""#).size(100),
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(100),
    ])]
    #[case::odd_majority(vec![
        TestFile::new(r#""Big Buck Bunny - S01E01.mkv""#).size(50),
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(51),
    ])]
    #[case::zero_size_half(vec![
        TestFile::new(r#""Big Buck Bunny - S01E01.mkv""#).size(0),
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(0),
    ])]
    #[case::obfuscated_multipart_rar(vec![
        TestFile::new(r#"[1/2] - "599c1c9e2bdfb5114044bf25152b7eaa.part01.rar""#).size(50_000_000),
        TestFile::new(r#"[2/2] - "599c1c9e2bdfb5114044bf25152b7eaa.part02.rar""#).size(50_000_000),
    ])]
    #[case::obfuscated_split_7z(vec![
        TestFile::new(r#"[1/2] - "MUGNjK3zi65TtN.7z.001""#).size(50_000_000),
        TestFile::new(r#"[2/2] - "MUGNjK3zi65TtN.7z.002""#).size(50_000_000),
    ])]
    fn test_files_is_obfuscated_true(#[case] files: Vec<TestFile>) {
        assert!(nzb(files).files().is_obfuscated());
    }

    #[rstest]
    #[case::mostly_clean(vec![
        TestFile::new(r#""Big Buck Bunny - S01E01.mkv""#).size(10_000),
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(100),
    ])]
    #[case::odd_minority(vec![
        TestFile::new(r#""Big Buck Bunny - S01E01.mkv""#).size(51),
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(50),
    ])]
    #[case::mixed_zero_bytes(vec![
        TestFile::new(r#""Big Buck Bunny - S01E01.mkv""#).size(100),
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(0),
        TestFile::new(r#""b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6.bin""#).size(0),
    ])]
    #[case::zero_size_minority(vec![
        TestFile::new(r#""Big Buck Bunny - S01E01.mkv""#).size(0),
        TestFile::new(r#""Big Buck Bunny - S01E02.mkv""#).size(0),
        TestFile::new(r#""a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin""#).size(0),
    ])]
    #[case::bdmv_disc(vec![
        TestFile::new(r#"[1/3] - "BDMV/index.bdmv""#).size(280),
        TestFile::new(r#"[2/3] - "BDMV/PLAYLIST/00000.mpls""#).size(1_024),
        TestFile::new(r#"[3/3] - "BDMV/STREAM/00000.m2ts""#).size(40_000_000),
    ])]
    #[case::dvd_disc(vec![
        TestFile::new(r#"[1/3] - "VIDEO_TS/VIDEO_TS.IFO""#).size(12_288),
        TestFile::new(r#"[2/3] - "VIDEO_TS/VTS_01_0.IFO""#).size(65_536),
        TestFile::new(r#"[3/3] - "VIDEO_TS/VTS_01_1.VOB""#).size(1_073_709_056),
    ])]
    #[case::clean_multipart_rar(vec![
        TestFile::new(r#"[1/2] - "Big Buck Bunny - S01E01.part01.rar""#).size(50_000_000),
        TestFile::new(r#"[2/2] - "Big Buck Bunny - S01E01.part02.rar""#).size(50_000_000),
    ])]
    fn test_files_is_obfuscated_false(#[case] files: Vec<TestFile>) {
        assert!(!nzb(files).files().is_obfuscated());
    }

    #[test]
    fn test_parse_size_limit() {
        let xml = crate::testing::Fixture::new("spec_example.nzb").text();

        assert!(parse_with_limit(&xml, xml.len()).is_ok());

        let too_small = xml.len() - 1;
        assert_eq!(
            parse_with_limit(&xml, too_small).unwrap_err(),
            NzbParseError::SizeLimitExceeded { limit: too_small }
        );
    }

    /// Exact `u128` oracle for `Files::has_majority` (falls back to file count when total size is 0).
    fn expected_majority(files: Files<'_>, pred: impl Fn(&File) -> bool) -> bool {
        let total: u128 = files.iter().map(|f| u128::from(f.size())).sum();
        if total == 0 {
            let matched = files.iter().filter(|f| pred(f)).count();
            let unmatched = files.len() - matched;
            return matched >= unmatched;
        }

        let mut matched: u128 = 0;
        let mut unmatched: u128 = 0;
        for file in files {
            let size = u128::from(file.size());
            if pred(file) {
                matched += size;
            } else {
                unmatched += size;
            }
        }
        matched >= unmatched
    }

    /// Generates valid `File` entries spanning clean, RAR, obfuscated, disc,
    /// extensionless, and `.par2` subjects with zero, normal, and `u32::MAX` sizes.
    fn arbitrary_nzb_file() -> impl Strategy<Value = File> {
        const SUBJECTS: &[&str] = &[
            r#"[1/4] - "Big Buck Bunny - S01E01.mkv" yEnc (1/1) 100"#,
            r#"[1/4] - "Big Buck Bunny.rar" yEnc (1/1) 100"#,
            r#"[2/4] - "Big Buck Bunny.r00" yEnc (1/1) 100"#,
            r#"[3/4] - "Big Buck Bunny.part01.rar" yEnc (1/1) 100"#,
            r#"[1/4] - "599c1c9e2bdfb5114044bf25152b7eaa.bin" yEnc (1/1) 100"#,
            r#"[2/4] - "599c1c9e2bdfb5114044bf25152b7eaa.part01.rar" yEnc (1/1) 100"#,
            r#"[1/4] - "BDMV/STREAM/00000.m2ts" yEnc (1/1) 100"#,
            "no extractable filename here",
            r#"[4/4] - "Big Buck Bunny.par2" yEnc (1/1) 100"#,
            r#"[5/5] - "Big Buck Bunny.vol00+01.par2" yEnc (1/1) 100"#,
        ];

        (
            prop::sample::select(SUBJECTS),
            prop_oneof![Just(0u32), 1u32..=10_000, Just(u32::MAX)],
        )
            .prop_map(|(subject, size)| {
                let seg = Segment::new(1, size, "id@example").unwrap();
                File::new("poster", Timestamp::MIN, subject, ["alt.binaries.test"], [seg]).unwrap()
            })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        /// Verifies `Nzb` partitioning, sort order, size totals, PAR2 percentage bounds,
        /// majority predicates (against a `u128` oracle), and serde roundtrip fidelity.
        #[test]
        fn test_nzb_partition_size_and_majority_invariants(
            files in prop::collection::vec(arbitrary_nzb_file(), 1..=16)
        ) {
            let all_par2 = files.iter().all(File::is_par2);

            match Nzb::new(Meta::new(), files) {
                Err(NzbError::OnlyPar2Files) => {
                    prop_assert!(all_par2);
                }
                Err(other) => {
                    prop_assert!(false, "unexpected error: {other:?}");
                }
                Ok(nzb) => {
                    prop_assert!(!all_par2);
                    prop_assert_eq!(nzb.entries().len(), nzb.files().len() + nzb.par2().len());
                    prop_assert!(nzb.files().iter().all(|f| !f.is_par2()));
                    prop_assert!(nzb.files().as_slice().is_sorted());
                    prop_assert!(nzb.par2().iter().all(File::is_par2));
                    prop_assert!(nzb.par2().as_slice().is_sorted());
                    prop_assert_eq!(nzb.size(), nzb.files().size().saturating_add(nzb.par2().size()));

                    let pct = nzb.par2().percentage();
                    prop_assert!(!pct.is_nan());
                    prop_assert!((0.0..=100.0).contains(&pct));
                    prop_assert_eq!(nzb.par2().size() == 0, pct == 0.0);

                    let max_file_size = nzb.files().iter().map(File::size).max().unwrap();
                    prop_assert_eq!(nzb.files().primary().size(), max_file_size);

                    prop_assert_eq!(nzb.files().is_rar(), expected_majority(nzb.files(), File::is_rar));
                    prop_assert_eq!(
                        nzb.files().is_obfuscated(),
                        expected_majority(nzb.files(), File::is_obfuscated)
                    );

                    #[cfg(feature = "serde")]
                    {
                        let json = serde_json::to_string(&nzb).unwrap();
                        let roundtripped: Nzb = serde_json::from_str(&json).unwrap();
                        prop_assert_eq!(roundtripped, nzb);
                    }
                }
            }
        }

        /// Verifies that `Nzb::parse` never panics on arbitrary UTF-8 input.
        #[test]
        fn test_nzb_parse_never_panics_on_arbitrary_input(input in any::<String>()) {
            let _ = Nzb::parse(&input);
        }
    }
}
