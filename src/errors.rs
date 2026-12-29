use std::error::Error;
use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::str::Utf8Error;

/// Represents errors that can occur when constructing or parsing a [`Timestamp`](crate::Timestamp).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TimestampError {
    /// Indicates that the timestamp is outside the representable range
    /// (`1970-01-01T00:00:00Z` through `9999-12-31T23:59:59Z`).
    OutOfRange,

    /// Indicates that the input is not a valid whole-second UTC RFC 3339 timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    InvalidFormat,
}

impl fmt::Display for TimestampError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutOfRange => f.write_str("timestamp is out of range"),
            Self::InvalidFormat => f.write_str("invalid RFC 3339 timestamp"),
        }
    }
}

impl Error for TimestampError {}

/// Represents errors that can occur when constructing a [`Segment`](crate::Segment).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SegmentError {
    /// Indicates that the segment sequence number is zero.
    ZeroNumber,

    /// Indicates that the segment `Message-ID` is empty or contains whitespace,
    /// control characters, or angle brackets.
    InvalidMessageId,
}

impl fmt::Display for SegmentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ZeroNumber => f.write_str("segment number must be greater than zero"),
            Self::InvalidMessageId => f.write_str(
                "segment Message-ID must be non-empty and cannot contain whitespace, control characters, or angle brackets",
            ),
        }
    }
}

impl Error for SegmentError {}

/// Represents errors that can occur when constructing a [`File`](crate::File).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileError {
    /// Indicates that no valid Usenet groups were provided.
    MissingGroups,

    /// Indicates that no segments were provided.
    MissingSegments,
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingGroups => f.write_str("file must belong to at least one valid Usenet group"),
            Self::MissingSegments => f.write_str("file must contain at least one segment"),
        }
    }
}

impl Error for FileError {}

/// Represents errors that can occur when constructing an [`Nzb`](crate::Nzb).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NzbError {
    /// Indicates that no files were provided.
    MissingFiles,

    /// Indicates that all provided files are `.par2` files.
    OnlyPar2Files,
}

impl fmt::Display for NzbError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingFiles => f.write_str("NZB must contain at least one file"),
            Self::OnlyPar2Files => f.write_str("NZB cannot contain only .par2 files"),
        }
    }
}

impl Error for NzbError {}

/// Represents the required attributes of a `<file>` element in an NZB document.
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileAttributeKind {
    /// The `poster` attribute.
    Poster,
    /// The `date` attribute.
    Date,
    /// The `subject` attribute.
    Subject,
}

impl fmt::Display for FileAttributeKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Poster => f.write_str("poster"),
            Self::Date => f.write_str("date"),
            Self::Subject => f.write_str("subject"),
        }
    }
}

/// Represents errors that can occur during the parsing of an NZB document.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NzbParseError {
    /// Indicates that the NZB input exceeded the maximum allowed size.
    SizeLimitExceeded {
        /// The maximum allowed size in bytes.
        limit: usize,
    },

    /// Indicates that the NZB document is not valid XML and could not be parsed.
    InvalidXml(String),

    /// Indicates that the NZB document has an invalid or unsupported XML declaration.
    InvalidXmlDeclaration,

    /// Indicates that the NZB document has an invalid or unsupported `DOCTYPE` declaration.
    InvalidDoctype,

    /// Indicates that the XML root element is not `<nzb>`.
    InvalidRootElement,

    /// Indicates an invalid or missing required attribute in a `<file>` element.
    InvalidFileAttribute {
        /// The attribute that was invalid or missing.
        kind: FileAttributeKind,
        /// Zero-based index of the `<file>` element in the document.
        index: usize,
    },

    /// Indicates an invalid or missing `<groups>` element within a `<file>` element.
    MissingGroups {
        /// Zero-based index of the `<file>` element in the document.
        index: usize,
    },

    /// Indicates an invalid or missing `<segments>` element within a `<file>` element.
    MissingSegments {
        /// Zero-based index of the `<file>` element in the document.
        index: usize,
    },

    /// Indicates that the NZB document contains no `<file>` elements.
    MissingFiles,

    /// Indicates that the NZB document contains only `.par2` files.
    OnlyPar2Files,
}

impl fmt::Display for NzbParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SizeLimitExceeded { limit } => {
                write!(f, "NZB input exceeds maximum allowed size of {limit} bytes")
            }
            Self::InvalidXml(err) => write!(f, "invalid XML: {err}"),
            Self::InvalidXmlDeclaration => f.write_str("invalid or unsupported XML declaration"),
            Self::InvalidDoctype => f.write_str("invalid or unsupported DOCTYPE declaration"),
            Self::InvalidRootElement => f.write_str("XML root element is not 'nzb'"),
            Self::InvalidFileAttribute { kind, index } => {
                write!(
                    f,
                    "invalid or missing '{kind}' attribute in 'file' element at index {index}"
                )
            }
            Self::MissingGroups { index } => {
                write!(f, "missing valid 'groups' element in 'file' element at index {index}")
            }
            Self::MissingSegments { index } => {
                write!(f, "missing valid 'segments' element in 'file' element at index {index}")
            }
            Self::MissingFiles => f.write_str("NZB document contains no valid 'file' elements"),
            Self::OnlyPar2Files => f.write_str("NZB document contains only .par2 files"),
        }
    }
}

impl Error for NzbParseError {}

impl From<NzbError> for NzbParseError {
    #[inline]
    fn from(err: NzbError) -> Self {
        match err {
            NzbError::MissingFiles => Self::MissingFiles,
            NzbError::OnlyPar2Files => Self::OnlyPar2Files,
        }
    }
}

/// Represents errors that can occur when parsing an NZB from raw bytes.
#[derive(Debug)]
pub enum NzbFromBytesError {
    /// Indicates that the input bytes are not valid UTF-8.
    Utf8(Utf8Error),

    /// Indicates that gzip decompression of the input failed.
    Gzip(io::Error),

    /// Indicates that the input is gzip-compressed, but the `gzip` feature is disabled.
    GzipUnsupported,

    /// Indicates that the NZB input (or its gzip-decompressed contents) exceeded the maximum allowed size.
    SizeLimitExceeded {
        /// The maximum allowed size in bytes.
        limit: usize,
    },

    /// Indicates that the NZB document could not be parsed.
    Parse(NzbParseError),
}

impl fmt::Display for NzbFromBytesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Utf8(_) => f.write_str("NZB input is not valid UTF-8"),
            Self::Gzip(_) => f.write_str("failed to decompress gzipped NZB input"),
            Self::GzipUnsupported => f.write_str("NZB input is gzip-compressed, but the 'gzip' feature is not enabled"),
            Self::SizeLimitExceeded { limit } => {
                write!(f, "NZB input exceeds maximum allowed size of {limit} bytes")
            }
            Self::Parse(_) => f.write_str("failed to parse NZB document"),
        }
    }
}

impl Error for NzbFromBytesError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Utf8(err) => Some(err),
            Self::Gzip(err) => Some(err),
            Self::Parse(err) => Some(err),
            Self::GzipUnsupported | Self::SizeLimitExceeded { .. } => None,
        }
    }
}

impl From<Utf8Error> for NzbFromBytesError {
    #[inline]
    fn from(err: Utf8Error) -> Self {
        Self::Utf8(err)
    }
}

impl From<NzbParseError> for NzbFromBytesError {
    #[inline]
    fn from(err: NzbParseError) -> Self {
        match err {
            NzbParseError::SizeLimitExceeded { limit } => Self::SizeLimitExceeded { limit },
            err => Self::Parse(err),
        }
    }
}

/// Represents errors that can occur when loading and parsing an NZB from a file path.
#[derive(Debug)]
pub enum NzbFromFileError {
    /// Indicates an I/O error while reading the NZB file.
    Io {
        /// The path to the file that was being accessed.
        path: PathBuf,
        /// The underlying I/O error.
        source: io::Error,
    },

    /// Indicates that the file contents are not valid UTF-8.
    Utf8 {
        /// The path to the file.
        path: PathBuf,
        /// The underlying UTF-8 validation error.
        source: Utf8Error,
    },

    /// Indicates that gzip decompression of the file failed.
    Gzip {
        /// The path to the file.
        path: PathBuf,
        /// The underlying I/O error reported during gzip decompression.
        source: io::Error,
    },

    /// Indicates that the file is gzip-compressed, but the `gzip` feature is disabled.
    GzipUnsupported {
        /// The path to the file.
        path: PathBuf,
    },

    /// Indicates that the NZB file (or its gzip-decompressed contents) exceeded the maximum allowed size.
    SizeLimitExceeded {
        /// The path to the file.
        path: PathBuf,
        /// The maximum allowed size in bytes.
        limit: usize,
    },

    /// Indicates that the NZB file could not be parsed.
    Parse {
        /// The path to the file.
        path: PathBuf,
        /// The underlying NZB parsing error.
        source: NzbParseError,
    },
}

impl fmt::Display for NzbFromFileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, .. } => write!(f, "failed to read NZB file '{}'", path.display()),
            Self::Utf8 { path, .. } => write!(f, "NZB file '{}' is not valid UTF-8", path.display()),
            Self::Gzip { path, .. } => write!(f, "failed to decompress gzipped NZB file '{}'", path.display()),
            Self::GzipUnsupported { path } => write!(
                f,
                "NZB file '{}' is gzip-compressed, but the 'gzip' feature is not enabled",
                path.display()
            ),
            Self::SizeLimitExceeded { path, limit } => write!(
                f,
                "NZB file '{}' exceeds maximum allowed size of {limit} bytes",
                path.display()
            ),
            Self::Parse { path, .. } => write!(f, "failed to parse NZB file '{}'", path.display()),
        }
    }
}

impl Error for NzbFromFileError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } | Self::Gzip { source, .. } => Some(source),
            Self::Utf8 { source, .. } => Some(source),
            Self::Parse { source, .. } => Some(source),
            Self::GzipUnsupported { .. } | Self::SizeLimitExceeded { .. } => None,
        }
    }
}

impl NzbFromFileError {
    /// Returns the path of the file associated with this error.
    #[inline]
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Self::Io { path, .. }
            | Self::Utf8 { path, .. }
            | Self::Gzip { path, .. }
            | Self::GzipUnsupported { path }
            | Self::SizeLimitExceeded { path, .. }
            | Self::Parse { path, .. } => path,
        }
    }

    pub(crate) fn from_bytes_error(err: NzbFromBytesError, path: PathBuf) -> Self {
        match err {
            NzbFromBytesError::Utf8(source) => Self::Utf8 { path, source },
            NzbFromBytesError::Gzip(source) => Self::Gzip { path, source },
            NzbFromBytesError::GzipUnsupported => Self::GzipUnsupported { path },
            NzbFromBytesError::SizeLimitExceeded { limit } => Self::SizeLimitExceeded { path, limit },
            NzbFromBytesError::Parse(source) => Self::Parse { path, source },
        }
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::missing_files(NzbError::MissingFiles, NzbParseError::MissingFiles)]
    #[case::only_par2_files(NzbError::OnlyPar2Files, NzbParseError::OnlyPar2Files)]
    fn test_from_nzb_error_for_nzb_parse_error(#[case] err: NzbError, #[case] expected: NzbParseError) {
        assert_eq!(NzbParseError::from(err), expected);
    }

    fn invalid_utf8_error() -> Utf8Error {
        String::from_utf8(vec![0xff]).unwrap_err().utf8_error()
    }

    #[test]
    fn test_from_bytes_error_source() {
        let utf8 = NzbFromBytesError::from(invalid_utf8_error());
        assert!(utf8.source().is_some());

        let gzip = NzbFromBytesError::Gzip(io::Error::other("bad gzip"));
        assert!(gzip.source().is_some());

        let parse = NzbFromBytesError::from(NzbParseError::MissingFiles);
        assert!(parse.source().is_some());

        let size_limit = NzbFromBytesError::from(NzbParseError::SizeLimitExceeded { limit: 10 });
        assert!(matches!(size_limit, NzbFromBytesError::SizeLimitExceeded { limit: 10 }));
        assert!(size_limit.source().is_none());

        assert!(NzbFromBytesError::GzipUnsupported.source().is_none());
        assert!(NzbFromBytesError::SizeLimitExceeded { limit: 10 }.source().is_none());
    }

    #[test]
    fn test_from_file_error_source() {
        let path = PathBuf::from("test.nzb");

        let io_err = NzbFromFileError::Io {
            path: path.clone(),
            source: io::Error::other("io"),
        };
        assert!(io_err.source().is_some());

        let utf8 = NzbFromFileError::Utf8 {
            path: path.clone(),
            source: invalid_utf8_error(),
        };
        assert!(utf8.source().is_some());

        let gzip = NzbFromFileError::Gzip {
            path: path.clone(),
            source: io::Error::other("gzip"),
        };
        assert!(gzip.source().is_some());

        let parse = NzbFromFileError::Parse {
            path: path.clone(),
            source: NzbParseError::MissingFiles,
        };
        assert!(parse.source().is_some());

        assert!(
            NzbFromFileError::GzipUnsupported { path: path.clone() }
                .source()
                .is_none()
        );
        assert!(
            NzbFromFileError::SizeLimitExceeded { path, limit: 10 }
                .source()
                .is_none()
        );
    }

    #[test]
    fn test_error_display_conventions() {
        let path = PathBuf::from("test.nzb");
        let errors: Vec<Box<dyn Error>> = vec![
            Box::new(TimestampError::OutOfRange),
            Box::new(TimestampError::InvalidFormat),
            Box::new(SegmentError::ZeroNumber),
            Box::new(SegmentError::InvalidMessageId),
            Box::new(FileError::MissingGroups),
            Box::new(FileError::MissingSegments),
            Box::new(NzbError::MissingFiles),
            Box::new(NzbError::OnlyPar2Files),
            Box::new(NzbParseError::SizeLimitExceeded { limit: 10 }),
            Box::new(NzbParseError::InvalidXml("unexpected EOF".to_owned())),
            Box::new(NzbParseError::InvalidXmlDeclaration),
            Box::new(NzbParseError::InvalidDoctype),
            Box::new(NzbParseError::InvalidRootElement),
            Box::new(NzbParseError::InvalidFileAttribute {
                kind: FileAttributeKind::Poster,
                index: 0,
            }),
            Box::new(NzbParseError::MissingGroups { index: 0 }),
            Box::new(NzbParseError::MissingSegments { index: 0 }),
            Box::new(NzbParseError::MissingFiles),
            Box::new(NzbParseError::OnlyPar2Files),
            Box::new(NzbFromBytesError::from(invalid_utf8_error())),
            Box::new(NzbFromBytesError::Gzip(io::Error::other("bad gzip"))),
            Box::new(NzbFromBytesError::GzipUnsupported),
            Box::new(NzbFromBytesError::SizeLimitExceeded { limit: 10 }),
            Box::new(NzbFromBytesError::from(NzbParseError::MissingFiles)),
            Box::new(NzbFromFileError::Io {
                path: path.clone(),
                source: io::Error::other("io error"),
            }),
            Box::new(NzbFromFileError::Utf8 {
                path: path.clone(),
                source: invalid_utf8_error(),
            }),
            Box::new(NzbFromFileError::Gzip {
                path: path.clone(),
                source: io::Error::other("bad gzip"),
            }),
            Box::new(NzbFromFileError::GzipUnsupported { path: path.clone() }),
            Box::new(NzbFromFileError::SizeLimitExceeded {
                path: path.clone(),
                limit: 10,
            }),
            Box::new(NzbFromFileError::Parse {
                path,
                source: NzbParseError::InvalidDoctype,
            }),
        ];

        for err in errors {
            let msg = err.to_string();
            assert!(!msg.is_empty());
            assert!(!msg.ends_with('.'), "trailing period in error message: {msg}");
            if let Some(source) = err.source() {
                assert!(
                    !msg.contains(&source.to_string()),
                    "error message duplicates source: {msg:?} contains {:?}",
                    source.to_string()
                );
            }
        }
    }
}
