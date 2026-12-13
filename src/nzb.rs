use std::collections::BTreeSet;
use std::fs;
#[cfg(feature = "gzip")]
use std::io::Read;
use std::path::Path;
use std::str::FromStr;

#[cfg(feature = "gzip")]
use flate2::read::MultiGzDecoder;

use crate::errors::{NzbFromBytesError, NzbFromFileError, ParseNzbError};
use crate::file::File;
use crate::meta::Meta;
use crate::parser::parse_files;
use crate::xml;

const GZIP_MAGIC: [u8; 2] = [0x1f, 0x8b];
const MAX_DECOMPRESSED_SIZE: usize = 512 * 1024 * 1024;

#[cfg(feature = "gzip")]
fn decompress_gzip(bytes: &[u8], limit: usize) -> Result<Vec<u8>, NzbFromBytesError> {
    let cap = u64::try_from(limit).unwrap_or(u64::MAX).saturating_add(1);
    let mut decoder = MultiGzDecoder::new(bytes).take(cap);
    let mut decompressed = Vec::with_capacity(bytes.len().min(limit));
    decoder
        .read_to_end(&mut decompressed)
        .map_err(NzbFromBytesError::Gzip)?;
    if decompressed.len() > limit {
        return Err(NzbFromBytesError::DecompressedSizeLimit { limit });
    }
    Ok(decompressed)
}

/// Represents an NZB.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Nzb {
    meta: Meta,
    files: Vec<File>,
}

impl FromStr for Nzb {
    type Err = ParseNzbError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let nzb = xml::parse_document(s)?;
        let meta = Meta::parse(&nzb);
        let files = parse_files(&nzb)?;
        Ok(Self { meta, files })
    }
}

impl Nzb {
    /// Parses a string into an [`Nzb`] instance.
    ///
    /// # Errors
    ///
    /// This function returns a [`ParseNzbError`] in the following cases:
    /// - If the XML is malformed and cannot be parsed.
    /// - If the NZB structure is invalid or missing required components.
    ///
    /// # Example
    ///
    /// ```rust
    /// use nzb_rs::{Nzb, ParseNzbError};
    ///
    /// fn main() -> Result<(), ParseNzbError> {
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
    ///     assert_eq!(nzb.file().name(), Some("Big Buck Bunny - S01E01.mkv"));
    ///     Ok(())
    /// }
    /// ```
    pub fn parse(nzb: impl AsRef<str>) -> Result<Self, ParseNzbError> {
        nzb.as_ref().parse()
    }

    fn from_bytes_with_limit(bytes: &[u8], limit: usize) -> Result<Self, NzbFromBytesError> {
        if bytes.starts_with(&GZIP_MAGIC) {
            #[cfg(feature = "gzip")]
            {
                let decompressed = decompress_gzip(bytes, limit)?;
                let xml = std::str::from_utf8(&decompressed)?;
                return Ok(Self::parse(xml)?);
            }
            #[cfg(not(feature = "gzip"))]
            {
                let _ = limit;
                return Err(NzbFromBytesError::GzipUnsupported);
            }
        }

        let xml = std::str::from_utf8(bytes)?;
        Ok(Self::parse(xml)?)
    }

    /// Parses raw UTF-8 or gzip-compressed bytes into an [`Nzb`] instance.
    ///
    /// Gzip-compressed input is detected automatically and decompressed when
    /// the default `gzip` feature is enabled. Decompressed output is capped at
    /// 512 MiB to guard against decompression bombs.
    ///
    /// # Errors
    ///
    /// Returns [`NzbFromBytesError`] if decompression fails, gzip support is
    /// disabled for compressed input, the decompressed size limit is exceeded,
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
    ///     assert_eq!(nzb.file().name(), Some("Big Buck Bunny - S01E01.mkv"));
    ///     Ok(())
    /// }
    /// ```
    pub fn from_bytes(bytes: impl AsRef<[u8]>) -> Result<Self, NzbFromBytesError> {
        Self::from_bytes_with_limit(bytes.as_ref(), MAX_DECOMPRESSED_SIZE)
    }

    /// Reads and parses a file into an [`Nzb`] instance.
    ///
    /// Supports both uncompressed and gzip-compressed NZB files (gzip requires
    /// the default `gzip` feature), detected from the file contents rather than
    /// the file extension.
    ///
    /// # Errors
    ///
    /// Returns [`NzbFromFileError`] if the file cannot be read, decompression
    /// fails, gzip support is disabled for a compressed file, the decompressed
    /// size limit is exceeded, the contents are not valid UTF-8, or the NZB is
    /// invalid.
    ///
    /// # Example
    ///
    /// ```rust
    /// use nzb_rs::{Nzb, NzbFromFileError};
    ///
    /// fn main() -> Result<(), NzbFromFileError> {
    ///     let nzb = Nzb::from_file("tests/nzbs/big_buck_bunny.nzb")?;
    ///     println!("{:#?}", nzb);
    ///     assert_eq!(nzb.file().name(), Some("Big Buck Bunny - S01E01.mkv"));
    ///     Ok(())
    /// }
    /// ```
    pub fn from_file(path: impl AsRef<Path>) -> Result<Self, NzbFromFileError> {
        let path = path.as_ref();
        let bytes = fs::read(path).map_err(|source| NzbFromFileError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::from_bytes(&bytes).map_err(|err| NzbFromFileError::from_bytes_error(err, path.to_path_buf()))
    }

    /// Optional creator-definable metadata for the contents of the NZB.
    #[must_use]
    pub fn meta(&self) -> &Meta {
        &self.meta
    }

    /// File objects representing the files included in the NZB.
    #[must_use]
    pub fn files(&self) -> &[File] {
        &self.files
    }

    /// The main content file (episode, movie, etc) in the NZB.
    /// This is determined by finding the largest non `par2` file in the NZB
    /// (breaking size ties in favor of the first file) and may not always be accurate.
    #[must_use]
    pub fn file(&self) -> &File {
        // self.files is guaranteed to have at least one non-`.par2` file.
        self.files
            .iter()
            .filter(|file| !file.is_par2())
            .map(|file| (file, file.size()))
            .reduce(|best, candidate| if candidate.1 > best.1 { candidate } else { best })
            .map(|(file, _)| file)
            .expect("NZB should have at least one non-`.par2` file")
    }

    /// Total size of all the files in the NZB.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.files.iter().map(File::size).sum()
    }

    /// Iterator over unique file names across all the files in the NZB.
    pub fn filenames(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .filter_map(|f| f.name())
            .collect::<BTreeSet<_>>()
            .into_iter()
    }

    /// Iterator over unique posters across all the files in the NZB.
    pub fn posters(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .map(|f| f.poster())
            .collect::<BTreeSet<_>>()
            .into_iter()
    }

    /// Iterator over unique groups across all the files in the NZB.
    pub fn groups(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .flat_map(|f| f.groups().iter().map(String::as_str))
            .collect::<BTreeSet<_>>()
            .into_iter()
    }

    /// Iterator over `.par2` files in the NZB.
    pub fn par2_files(&self) -> impl Iterator<Item = &File> {
        self.files.iter().filter(|f| f.is_par2())
    }

    /// Total size of all the `.par2` files.
    #[must_use]
    pub fn par2_size(&self) -> u64 {
        self.files
            .iter()
            .filter_map(|f| if f.is_par2() { Some(f.size()) } else { None })
            .sum()
    }

    /// Percentage of the size of all the `.par2` files relative to the total size.
    ///
    /// Returns `0.0` if the total size is `0`.
    #[must_use]
    pub fn par2_percentage(&self) -> f64 {
        let total = self.size();
        if total == 0 {
            return 0.0;
        }
        (self.par2_size() as f64 / total as f64) * 100.0
    }

    /// Return [`true`] if any file in the NZB has the specified extension, [`false`] otherwise.
    ///
    /// This method ensures consistent extension comparison
    /// by normalizing the extension (removing any leading dot) and handling case-folding.
    #[must_use]
    pub fn has_extension(&self, ext: impl AsRef<str>) -> bool {
        self.files.iter().any(|f| f.has_extension(ext.as_ref()))
    }

    /// Return [`true`] if there's at least one `.par2` file in the NZB, [`false`] otherwise.
    #[must_use]
    pub fn has_par2(&self) -> bool {
        self.files.iter().any(File::is_par2)
    }

    /// Return [`true`] if any file in the NZB is a `.rar` file, [`false`] otherwise.
    #[must_use]
    pub fn has_rar(&self) -> bool {
        self.files.iter().any(File::is_rar)
    }

    /// Return [`true`] if every file in the NZB is a `.rar` file, [`false`] otherwise.
    #[must_use]
    pub fn is_rar(&self) -> bool {
        self.files.iter().all(File::is_rar)
    }

    /// Return [`true`] if any file in the NZB is obfuscated, [`false`] otherwise.
    #[must_use]
    pub fn is_obfuscated(&self) -> bool {
        self.files.iter().any(File::is_obfuscated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_file_picks_first_largest_on_size_tie() {
        let nzb = Nzb::parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="[1/3] - &quot;movie.part01.rar&quot; yEnc (1/1) 500">
                    <groups><group>alt.binaries.test</group></groups>
                    <segments><segment bytes="500" number="1">p1@example</segment></segments>
                </file>
                <file poster="poster" date="1071674882" subject="[2/3] - &quot;movie.part02.rar&quot; yEnc (1/1) 500">
                    <groups><group>alt.binaries.test</group></groups>
                    <segments><segment bytes="500" number="1">p2@example</segment></segments>
                </file>
                <file poster="poster" date="1071674882" subject="[3/3] - &quot;movie.part03.rar&quot; yEnc (1/1) 200">
                    <groups><group>alt.binaries.test</group></groups>
                    <segments><segment bytes="200" number="1">p3@example</segment></segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(nzb.file().name(), Some("movie.part01.rar"));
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
        assert_eq!(nzb.par2_percentage(), 0.0);
    }

    #[test]
    fn test_from_bytes_plain_utf8() {
        let bytes = fs::read("tests/nzbs/spec_example.nzb").unwrap();
        let nzb = Nzb::from_bytes(&bytes).unwrap();
        assert_eq!(nzb.file().name(), Some("abc-mr2a.r01"));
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
        assert_eq!(nzb.file().name(), Some("abc-mr2a.r01"));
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

    #[cfg(feature = "gzip")]
    #[test]
    fn test_from_bytes_gzip_decompressed_size_limit() {
        use std::io::Write;
        let xml = fs::read("tests/nzbs/spec_example.nzb").unwrap();
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(&xml).unwrap();
        let compressed = encoder.finish().unwrap();

        let exact = Nzb::from_bytes_with_limit(&compressed, xml.len());
        assert!(exact.is_ok());

        let too_small = xml.len() - 1;
        let err = Nzb::from_bytes_with_limit(&compressed, too_small).unwrap_err();
        assert!(matches!(
            err,
            NzbFromBytesError::DecompressedSizeLimit { limit } if limit == too_small
        ));
    }

    #[cfg(not(feature = "gzip"))]
    #[test]
    fn test_from_bytes_gzip_unsupported() {
        let bytes = fs::read("tests/nzbs/spec_example.nzb.gz").unwrap();
        let err = Nzb::from_bytes(&bytes).unwrap_err();
        assert!(matches!(err, NzbFromBytesError::GzipUnsupported));
    }
}
