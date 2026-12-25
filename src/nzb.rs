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

/// Represents an NZB.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Nzb {
    meta: Meta,
    files: Vec<File>,
    #[cfg_attr(feature = "serde", serde(skip))]
    split: usize,
}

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

impl FromStr for Nzb {
    type Err = NzbParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let nzb = xml::parse_document(s)?;
        if !nzb.root_element().has_tag_name("nzb") {
            return Err(NzbParseError::InvalidRootElement);
        }
        let meta = Meta::parse(&nzb);
        let files = parse_files(&nzb)?;
        Ok(Self::new(meta, files)?)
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
    /// # Errors
    ///
    /// This function returns an [`NzbParseError`] in the following cases:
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
    /// use nzb_rs::{Nzb, NzbFromBytesError};
    ///
    /// fn main() -> Result<(), NzbFromBytesError> {
    ///     let bytes = std::fs::read("tests/nzbs/big_buck_bunny.nzb").unwrap();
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
    #[must_use]
    pub fn meta(&self) -> &Meta {
        &self.meta
    }

    /// All `<file>` entries in the NZB, with non-`.par2` content files first followed by `.par2` files.
    #[must_use]
    pub fn entries(&self) -> &[File] {
        &self.files
    }

    /// Borrowed view over the non-`.par2` content files in the NZB.
    #[must_use]
    pub fn files(&self) -> Files<'_> {
        debug_assert!(self.split > 0);
        Files(&self.files[..self.split])
    }

    /// Borrowed view over the `.par2` repair files in the NZB.
    #[must_use]
    pub fn par2(&self) -> Par2<'_> {
        Par2(self)
    }

    /// Total size of all the files in the NZB.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.files.iter().fold(0u64, |acc, f| acc.saturating_add(f.size()))
    }

    /// Iterator over file names across all entries in the NZB.
    pub fn names(&self) -> iter::NamesIter<'_> {
        iter::NamesIter::new(&self.files)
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

/// Borrowed view over the non-empty, sorted non-`.par2` content files of an [`Nzb`].
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Files<'a>(&'a [File]);

impl<'a> Files<'a> {
    /// Returns the underlying slice of content files.
    #[must_use]
    pub fn as_slice(&self) -> &'a [File] {
        self.0
    }

    /// Returns an iterator over the content files.
    pub fn iter(&self) -> slice::Iter<'a, File> {
        self.0.iter()
    }

    /// Number of content files. Always at least `1`.
    #[allow(clippy::len_without_is_empty)]
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns a content file or subslice depending on the index, or [`None`] if out of bounds.
    #[must_use]
    pub fn get<I: SliceIndex<[File]>>(&self, index: I) -> Option<&'a I::Output> {
        self.0.get(index)
    }

    /// First content file in sort order.
    #[must_use]
    pub fn first(&self) -> &'a File {
        self.0.first().expect("files should be non-empty")
    }

    /// Last content file in sort order.
    #[must_use]
    pub fn last(&self) -> &'a File {
        self.0.last().expect("files should be non-empty")
    }

    /// The main content file (episode, movie, etc.) in the NZB.
    ///
    /// Determined by finding the largest non-`.par2` file, breaking size ties
    /// in favor of the first file.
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
    #[must_use]
    pub fn size(&self) -> u64 {
        self.0.iter().fold(0u64, |acc, f| acc.saturating_add(f.size()))
    }

    /// Iterator over file names across the content files.
    pub fn names(&self) -> iter::NamesIter<'a> {
        iter::NamesIter::new(self.0)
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
        self.0.iter().any(|f| {
            f.path()
                .and_then(|p| p.extension())
                .is_some_and(|file_ext| file_ext.eq_ignore_ascii_case(ext))
        })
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
    fn as_ref(&self) -> &[File] {
        self.0
    }
}

impl<'a> From<Files<'a>> for &'a [File] {
    fn from(files: Files<'a>) -> Self {
        files.0
    }
}

impl<I: SliceIndex<[File]>> Index<I> for Files<'_> {
    type Output = I::Output;

    fn index(&self, index: I) -> &Self::Output {
        &self.0[index]
    }
}

impl<'a> IntoIterator for Files<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &Files<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

/// Borrowed view over the sorted `.par2` repair files of an [`Nzb`].
#[derive(Copy, Clone)]
pub struct Par2<'a>(&'a Nzb);

impl<'a> Par2<'a> {
    /// Returns the underlying slice of `.par2` files.
    #[must_use]
    pub fn as_slice(&self) -> &'a [File] {
        &self.0.files[self.0.split..]
    }

    /// Returns an iterator over the `.par2` files.
    pub fn iter(&self) -> slice::Iter<'a, File> {
        self.as_slice().iter()
    }

    /// Number of `.par2` files.
    #[must_use]
    pub fn len(&self) -> usize {
        self.as_slice().len()
    }

    /// Returns [`true`] if the NZB contains no `.par2` files.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.as_slice().is_empty()
    }

    /// Returns a `.par2` file or subslice depending on the index, or [`None`] if out of bounds.
    #[must_use]
    pub fn get<I: SliceIndex<[File]>>(&self, index: I) -> Option<&'a I::Output> {
        self.as_slice().get(index)
    }

    /// First `.par2` file in sort order, or [`None`] if empty.
    #[must_use]
    pub fn first(&self) -> Option<&'a File> {
        self.as_slice().first()
    }

    /// Last `.par2` file in sort order, or [`None`] if empty.
    #[must_use]
    pub fn last(&self) -> Option<&'a File> {
        self.as_slice().last()
    }

    /// Total size of all `.par2` files in bytes.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.as_slice().iter().fold(0u64, |acc, f| acc.saturating_add(f.size()))
    }

    /// Percentage of the total NZB size made up by `.par2` files.
    ///
    /// Returns `0.0` if the total NZB size is `0`.
    #[must_use]
    pub fn percentage(&self) -> f64 {
        let total = self.0.size();
        if total == 0 {
            return 0.0;
        }
        (self.size() as f64 / total as f64) * 100.0
    }

    /// Iterator over file names across the `.par2` files.
    pub fn names(&self) -> iter::NamesIter<'a> {
        iter::NamesIter::new(self.as_slice())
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
    fn eq(&self, other: &Self) -> bool {
        self.as_slice() == other.as_slice()
    }
}

impl Eq for Par2<'_> {}

impl PartialOrd for Par2<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Par2<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_slice().cmp(other.as_slice())
    }
}

impl Hash for Par2<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_slice().hash(state);
    }
}

impl AsRef<[File]> for Par2<'_> {
    fn as_ref(&self) -> &[File] {
        self.as_slice()
    }
}

impl<'a> From<Par2<'a>> for &'a [File] {
    fn from(par2: Par2<'a>) -> Self {
        par2.as_slice()
    }
}

impl<I: SliceIndex<[File]>> Index<I> for Par2<'_> {
    type Output = I::Output;

    fn index(&self, index: I) -> &Self::Output {
        &self.as_slice()[index]
    }
}

impl<'a> IntoIterator for Par2<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

impl<'a> IntoIterator for &Par2<'a> {
    type Item = &'a File;
    type IntoIter = slice::Iter<'a, File>;

    fn into_iter(self) -> Self::IntoIter {
        self.as_slice().iter()
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn test_primary_picks_first_largest_on_size_tie() {
        let nzb = Nzb::parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="[1/3] - &quot;movie.part01.rar&quot; yEnc (1/1) 500">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="500" number="1">p1@example</segment>
                    </segments>
                </file>
                <file poster="poster" date="1071674882" subject="[2/3] - &quot;movie.part02.rar&quot; yEnc (1/1) 500">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="500" number="1">p2@example</segment>
                    </segments>
                </file>
                <file poster="poster" date="1071674882" subject="[3/3] - &quot;movie.part03.rar&quot; yEnc (1/1) 200">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="200" number="1">p3@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(nzb.files().primary().path().unwrap().name(), "movie.part01.rar");
    }

    #[test]
    fn test_par2_percentage_zero_total_size_returns_zero() {
        let nzb = Nzb::parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups><group>alt.binaries.test</group></groups>
                    <segments><segment bytes="0" number="1">m1@example</segment></segments>
                </file>
                <file poster="poster" date="1071674882" subject="&quot;movie.par2&quot;">
                    <groups><group>alt.binaries.test</group></groups>
                    <segments><segment bytes="0" number="1">p1@example</segment></segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(nzb.size(), 0);
        assert_eq!(nzb.par2().percentage(), 0.0);
    }

    #[test]
    fn test_from_bytes_plain_utf8() {
        let bytes = fs::read("tests/nzbs/spec_example.nzb").unwrap();
        let nzb = Nzb::from_bytes(&bytes).unwrap();
        assert_eq!(nzb.files().primary().path().unwrap().name(), "abc-mr2a.r01");
    }

    #[test]
    fn test_from_bytes_invalid_utf8() {
        let err = Nzb::from_bytes([0xff, 0xfe]).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::Utf8(_)));
    }

    #[cfg(feature = "gzip")]
    #[test]
    fn test_from_bytes_gzip() {
        let bytes = fs::read("tests/nzbs/spec_example.nzb.gz").unwrap();
        let nzb = Nzb::from_bytes(&bytes).unwrap();
        assert_eq!(nzb.files().primary().path().unwrap().name(), "abc-mr2a.r01");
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
        use std::io::Write;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&[0xff, 0xfe, 0xfd]).unwrap();
        let compressed = encoder.finish().unwrap();

        let err = Nzb::from_bytes(&compressed).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::Utf8(_)));
    }

    #[cfg(not(feature = "gzip"))]
    #[test]
    fn test_from_bytes_gzip_unsupported() {
        let bytes = fs::read("tests/nzbs/spec_example.nzb.gz").unwrap();
        let err = Nzb::from_bytes(&bytes).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::GzipUnsupported));
    }

    #[test]
    fn test_nzb_new_validation_partitioning_and_par2_view() {
        use crate::Segment;
        use jiff::Timestamp;

        let ts = Timestamp::from_second(1_706_440_708).unwrap();
        let make_file = |poster: &str, subject: &str, group: &str, size: u32| {
            let seg = Segment::new(1, size, "id@example").unwrap();
            File::new(poster, ts, subject, [group], [seg]).unwrap()
        };

        let par2_first = make_file("p-par", "[1/4] - \"movie.par2\"", "g.par", 100);
        let par2_vol = make_file("p-par", "[3/4] - \"movie.vol00+01.par2\"", "g.par", 200);
        let mkv = make_file("p-main", "[4/4] - \"movie.mkv\"", "g.main", 1000);
        let nfo = make_file("p-nfo", "[2/4] - \"movie.nfo\"", "g.nfo", 50);

        assert_eq!(Nzb::new(Meta::new(), []), Err(NzbError::MissingFiles));
        assert_eq!(
            Nzb::new(Meta::new(), [par2_first.clone()]),
            Err(NzbError::OnlyPar2Files)
        );

        let nzb = Nzb::new(Meta::new(), [par2_vol, mkv, par2_first, nfo]).unwrap();

        // Entries are partitioned: content files sorted first, then par2 files sorted.
        assert_eq!(
            nzb.names().collect::<Vec<_>>(),
            vec!["movie.nfo", "movie.mkv", "movie.par2", "movie.vol00+01.par2"]
        );
        assert_eq!(
            nzb.names().rev().collect::<Vec<_>>(),
            vec!["movie.vol00+01.par2", "movie.par2", "movie.mkv", "movie.nfo"]
        );
        assert_eq!(nzb.entries().len(), 4);
        assert_eq!(nzb.size(), 1350);
        assert_eq!(nzb.posters().len(), 3);
        assert_eq!(nzb.posters().collect::<Vec<_>>(), vec!["p-main", "p-nfo", "p-par"]);
        assert_eq!(nzb.groups().len(), 3);
        assert_eq!(nzb.groups().collect::<Vec<_>>(), vec!["g.main", "g.nfo", "g.par"]);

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
        let file_names = nzb.files().names();
        assert_eq!(file_names.collect::<Vec<_>>(), vec!["movie.nfo", "movie.mkv"]);
        assert_eq!(files.posters().collect::<Vec<_>>(), vec!["p-main", "p-nfo"]);
        assert_eq!(files.groups().collect::<Vec<_>>(), vec!["g.main", "g.nfo"]);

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

        let par2_names = nzb.par2().names();
        assert_eq!(
            par2_names.collect::<Vec<_>>(),
            vec!["movie.par2", "movie.vol00+01.par2"]
        );
        assert_eq!(
            par2.names().rev().collect::<Vec<_>>(),
            vec!["movie.vol00+01.par2", "movie.par2"]
        );
        assert_eq!(par2.posters().collect::<Vec<_>>(), vec!["p-par"]);
        assert_eq!(par2.groups().collect::<Vec<_>>(), vec!["g.par"]);

        // Debug omits internal partition offset and Par2 formats as a tuple of its slice.
        assert!(!format!("{nzb:?}").contains("split"));
        assert!(format!("{par2:?}").starts_with("Par2(["));
    }

    #[test]
    fn test_empty_par2_view() {
        use crate::Segment;
        use jiff::Timestamp;

        let ts = Timestamp::from_second(1_706_440_708).unwrap();
        let seg = Segment::new(1, 500, "id@example").unwrap();
        let mkv = File::new("poster", ts, "\"movie.mkv\"", ["g"], [seg]).unwrap();
        let nzb = Nzb::new(Meta::new(), [mkv]).unwrap();

        let par2 = nzb.par2();
        assert!(par2.is_empty());
        assert_eq!(par2.len(), 0);
        assert_eq!(par2.first(), None);
        assert_eq!(par2.last(), None);
        assert_eq!(par2.get(0), None);
        assert_eq!(par2.size(), 0);
        assert_eq!(par2.percentage(), 0.0);
        assert_eq!(par2.names().count(), 0);
        assert_eq!(par2.posters().len(), 0);
        assert_eq!(par2.groups().len(), 0);
    }

    #[test]
    fn test_files_is_rar_byte_weighted_and_zero_fallback() {
        use crate::Segment;
        use jiff::Timestamp;

        let ts = Timestamp::from_second(1_706_440_708).unwrap();
        let make_file = |subject: &str, size: u32| {
            let seg = Segment::new(1, size, "id@example").unwrap();
            File::new("poster", ts, subject, ["g"], [seg]).unwrap()
        };

        // Scene RAR release with small .nfo and .par2 files.
        let scene = Nzb::new(
            Meta::new(),
            [
                make_file("[1/4] - \"release.rar\"", 500_000),
                make_file("[2/4] - \"release.r00\"", 500_000),
                make_file("[3/4] - \"release.nfo\"", 2_000),
                make_file("[4/4] - \"release.par2\"", 200_000),
            ],
        )
        .unwrap();
        assert!(scene.files().is_rar());

        // Exact 50/50 byte split is treated as RAR (>= 50%).
        let half = Nzb::new(
            Meta::new(),
            [make_file("\"archive.rar\"", 100), make_file("\"video.mkv\"", 100)],
        )
        .unwrap();
        assert!(half.files().is_rar());

        // Odd total boundaries: 51 vs 50 is RAR, 50 vs 51 is not.
        let odd_majority = Nzb::new(
            Meta::new(),
            [make_file("\"archive.rar\"", 51), make_file("\"video.mkv\"", 50)],
        )
        .unwrap();
        assert!(odd_majority.files().is_rar());

        let minority = Nzb::new(
            Meta::new(),
            [make_file("\"archive.rar\"", 50), make_file("\"video.mkv\"", 51)],
        )
        .unwrap();
        assert!(!minority.files().is_rar());

        // Zero-byte files do not affect byte-weighted outcome when total > 0.
        let mixed_zero = Nzb::new(
            Meta::new(),
            [
                make_file("\"video.mkv\"", 100),
                make_file("\"a.rar\"", 0),
                make_file("\"b.r00\"", 0),
            ],
        )
        .unwrap();
        assert!(!mixed_zero.files().is_rar());

        // Tie reached on the final file after a large non-RAR file.
        let late_tie = Nzb::new(
            Meta::new(),
            [
                make_file("[1/3] - \"video.mkv\"", 100),
                make_file("[2/3] - \"a.rar\"", 50),
                make_file("[3/3] - \"b.r00\"", 50),
            ],
        )
        .unwrap();
        assert!(late_tie.files().is_rar());

        // Zero-size fallback uses >= 50% of count.
        let zero_half = Nzb::new(
            Meta::new(),
            [make_file("\"archive.rar\"", 0), make_file("\"video.mkv\"", 0)],
        )
        .unwrap();
        assert!(zero_half.files().is_rar());

        let zero_minority = Nzb::new(
            Meta::new(),
            [
                make_file("\"archive.rar\"", 0),
                make_file("\"video1.mkv\"", 0),
                make_file("\"video2.mkv\"", 0),
            ],
        )
        .unwrap();
        assert!(!zero_minority.files().is_rar());
    }

    #[test]
    fn test_files_is_obfuscated_byte_weighted_and_zero_fallback() {
        use crate::Segment;
        use jiff::Timestamp;

        let ts = Timestamp::from_second(1_706_440_708).unwrap();
        let make_file = |subject: &str, size: u32| {
            let seg = Segment::new(1, size, "id@example").unwrap();
            File::new("poster", ts, subject, ["g"], [seg]).unwrap()
        };

        // Mostly readable payload with one tiny obfuscated file is not obfuscated.
        let mostly_clean = Nzb::new(
            Meta::new(),
            [
                make_file("\"Big Buck Bunny - S01E01.mkv\"", 10_000),
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 100),
            ],
        )
        .unwrap();
        assert!(!mostly_clean.files().is_obfuscated());

        // Mostly obfuscated payload with a tiny readable .nfo is obfuscated.
        let mostly_obf = Nzb::new(
            Meta::new(),
            [
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 10_000),
                make_file("\"Big Buck Bunny - S01E01.nfo\"", 100),
            ],
        )
        .unwrap();
        assert!(mostly_obf.files().is_obfuscated());

        // Exact 50/50 byte split is obfuscated (>= 50%).
        let half = Nzb::new(
            Meta::new(),
            [
                make_file("\"Big Buck Bunny - S01E01.mkv\"", 100),
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 100),
            ],
        )
        .unwrap();
        assert!(half.files().is_obfuscated());

        // Odd total boundaries: 51 vs 50 is obfuscated, 50 vs 51 is not.
        let odd_majority = Nzb::new(
            Meta::new(),
            [
                make_file("\"Big Buck Bunny - S01E01.mkv\"", 50),
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 51),
            ],
        )
        .unwrap();
        assert!(odd_majority.files().is_obfuscated());

        let odd_minority = Nzb::new(
            Meta::new(),
            [
                make_file("\"Big Buck Bunny - S01E01.mkv\"", 51),
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 50),
            ],
        )
        .unwrap();
        assert!(!odd_minority.files().is_obfuscated());

        // Zero-byte files do not affect byte-weighted outcome when total > 0.
        let mixed_zero = Nzb::new(
            Meta::new(),
            [
                make_file("\"Big Buck Bunny - S01E01.mkv\"", 100),
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 0),
                make_file("\"b1c2d3e4f5a6b7c8d9e0f1a2b3c4d5e6.bin\"", 0),
            ],
        )
        .unwrap();
        assert!(!mixed_zero.files().is_obfuscated());

        // Zero-size fallback uses >= 50% of count.
        let zero_half = Nzb::new(
            Meta::new(),
            [
                make_file("\"Big Buck Bunny - S01E01.mkv\"", 0),
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 0),
            ],
        )
        .unwrap();
        assert!(zero_half.files().is_obfuscated());

        let zero_minority = Nzb::new(
            Meta::new(),
            [
                make_file("\"Big Buck Bunny - S01E01.mkv\"", 0),
                make_file("\"Big Buck Bunny - S01E02.mkv\"", 0),
                make_file("\"a1b2c3d4e5f6a7b8c9d0e1f2a3b4c5d6.bin\"", 0),
            ],
        )
        .unwrap();
        assert!(!zero_minority.files().is_obfuscated());
    }
}
