use std::{
    io,
    path::{Path, PathBuf},
    str::Utf8Error,
};

use thiserror::Error;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// Represents the attributes that can be present in a 'file' element of an NZB document.
pub enum FileAttributeKind {
    Poster,
    Date,
    Subject,
}

impl std::fmt::Display for FileAttributeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Poster => write!(f, "poster"),
            Self::Date => write!(f, "date"),
            Self::Subject => write!(f, "subject"),
        }
    }
}

#[derive(Error, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
/// Represents errors that can occur during the parsing of an NZB document.
pub enum ParseNzbError {
    /// Indicates an invalid or missing 'groups' element within a 'file' element.
    /// Each 'file' element must contain at least one valid 'groups' element.
    #[error(
        "Invalid or missing 'groups' element within a 'file' element. \
        Each 'file' element must contain at least one valid 'groups' element."
    )]
    GroupsElement,

    /// Indicates an invalid or missing 'segments' element within a 'file' element.
    /// Each 'file' element must contain at least one valid 'segments' element.
    #[error(
        "Invalid or missing 'segments' element within a 'file' element. \
        Each 'file' element must contain at least one valid 'segments' element."
    )]
    SegmentsElement,

    /// Indicates an invalid or missing 'file' element in the NZB document.
    /// The NZB document must contain at least one valid 'file' element.
    #[error(
        "Invalid or missing 'file' element in the NZB document. \
        The NZB document must contain at least one valid 'file' element."
    )]
    FileElement,

    /// Indicates that the NZB document contains only `.par2` files.
    /// The NZB document must include at least one non-`.par2` file.
    #[error(
        "The NZB document contains only `.par2` files. \
        It must include at least one non-`.par2` file."
    )]
    OnlyPar2Files,

    /// Indicates an invalid or missing required attribute in a 'file' element.
    #[error("Invalid or missing required attribute '{0}' in a 'file' element.")]
    FileAttribute(FileAttributeKind),

    /// Indicates that the NZB document is not valid XML and could not be parsed.
    ///
    /// The contained string is the error message provided by the underlying
    /// XML parsing library ([`roxmltree`](https://crates.io/crates/roxmltree) in this case).
    #[error("The NZB document is not valid XML and could not be parsed: {0}")]
    XmlSyntax(String),
}

impl From<roxmltree::Error> for ParseNzbError {
    fn from(error: roxmltree::Error) -> Self {
        ParseNzbError::XmlSyntax(error.to_string())
    }
}

/// Errors that can occur when parsing an NZB from raw bytes.
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum NzbFromBytesError {
    /// Input bytes are not valid UTF-8.
    #[error("Input is not valid UTF-8: {0}")]
    Utf8(#[from] Utf8Error),

    /// Gzip decompression failed.
    #[error("Gzip decompression error: {0}")]
    Gzip(#[source] io::Error),

    /// Input is gzip-compressed, but the `gzip` crate feature is disabled.
    #[error("Input is gzip-compressed, but the `gzip` feature is not enabled.")]
    GzipUnsupported,

    /// Gzip-decompressed input exceeded the maximum allowed size.
    #[error("Decompressed input exceeds the {limit} byte limit.")]
    DecompressedSizeLimit {
        /// The maximum allowed decompressed size in bytes.
        limit: usize,
    },

    /// NZB XML or structural parsing failed.
    #[error("NZB parsing error: {0}")]
    Parse(#[from] ParseNzbError),
}

/// Errors that can occur when loading and parsing an NZB from a file path.
#[derive(Error, Debug)]
#[non_exhaustive]
pub enum NzbFromFileError {
    /// Reading the file failed.
    #[error("I/O error while reading file '{}': {source}", path.display())]
    Io {
        /// The path to the file that was being accessed.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },

    /// File contents are not valid UTF-8.
    #[error("File '{}' is not valid UTF-8: {source}", path.display())]
    Utf8 {
        /// The path to the file.
        path: PathBuf,
        /// The underlying UTF-8 validation error.
        #[source]
        source: Utf8Error,
    },

    /// Gzip decompression of the file failed.
    #[error("Gzip decompression error for file '{}': {source}", path.display())]
    Gzip {
        /// The path to the file.
        path: PathBuf,
        /// The underlying I/O error reported during gzip decompression.
        #[source]
        source: io::Error,
    },

    /// The file is gzip-compressed, but the `gzip` crate feature is disabled.
    #[error("File '{}' is gzip-compressed, but the `gzip` feature is not enabled.", path.display())]
    GzipUnsupported {
        /// The path to the file.
        path: PathBuf,
    },

    /// Gzip-decompressed file contents exceeded the maximum allowed size.
    #[error("Decompressed file '{}' exceeds the {limit} byte limit.", path.display())]
    DecompressedSizeLimit {
        /// The path to the file.
        path: PathBuf,
        /// The maximum allowed decompressed size in bytes.
        limit: usize,
    },

    /// NZB XML or structural parsing failed.
    #[error("NZB parsing error for file '{}': {source}", path.display())]
    Parse {
        /// The path to the file.
        path: PathBuf,
        /// The underlying NZB parsing error.
        #[source]
        source: ParseNzbError,
    },
}

impl NzbFromFileError {
    /// Returns the path of the file associated with this error.
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Self::Io { path, .. }
            | Self::Utf8 { path, .. }
            | Self::Gzip { path, .. }
            | Self::GzipUnsupported { path }
            | Self::DecompressedSizeLimit { path, .. }
            | Self::Parse { path, .. } => path,
        }
    }

    pub(crate) fn from_bytes_error(err: NzbFromBytesError, path: PathBuf) -> Self {
        match err {
            NzbFromBytesError::Utf8(source) => Self::Utf8 { path, source },
            NzbFromBytesError::Gzip(source) => Self::Gzip { path, source },
            NzbFromBytesError::GzipUnsupported => Self::GzipUnsupported { path },
            NzbFromBytesError::DecompressedSizeLimit { limit } => Self::DecompressedSizeLimit { path, limit },
            NzbFromBytesError::Parse(source) => Self::Parse { path, source },
        }
    }
}
