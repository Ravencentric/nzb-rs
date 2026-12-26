use std::{
    io,
    path::{Path, PathBuf},
    str::Utf8Error,
};

use thiserror::Error;

/// Represents errors that can occur when constructing a [`Segment`](crate::Segment).
#[derive(Error, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SegmentError {
    /// Indicates that the segment sequence number is zero.
    #[error("The segment number must be greater than zero.")]
    ZeroNumber,

    /// Indicates that the segment `Message-ID` is empty or whitespace-only.
    #[error("The segment Message-ID cannot be empty or whitespace-only.")]
    EmptyMessageId,
}

/// Represents errors that can occur when constructing a [`File`](crate::File).
#[derive(Error, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileError {
    /// Indicates that no valid Usenet groups were provided.
    #[error("A file must belong to at least one valid Usenet group.")]
    MissingGroups,

    /// Indicates that no segments were provided.
    #[error("A file must contain at least one segment.")]
    MissingSegments,
}

/// Represents errors that can occur when constructing an [`Nzb`](crate::Nzb).
#[derive(Error, Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NzbError {
    /// Indicates that no files were provided.
    #[error("An NZB must contain at least one file.")]
    MissingFiles,

    /// Indicates that all provided files are `.par2` files.
    #[error(
        "An NZB cannot contain only `.par2` files. \
        It must include at least one non-`.par2` file."
    )]
    OnlyPar2Files,
}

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

impl std::fmt::Display for FileAttributeKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Poster => write!(f, "poster"),
            Self::Date => write!(f, "date"),
            Self::Subject => write!(f, "subject"),
        }
    }
}

/// Represents errors that can occur during the parsing of an NZB document.
#[derive(Error, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NzbParseError {
    /// Indicates that the NZB document is not valid XML and could not be parsed.
    #[error("The NZB document is not valid XML and could not be parsed: {0}")]
    XmlSyntax(String),

    /// Indicates that the NZB document has an invalid or unsupported XML declaration.
    #[error("The NZB document has an invalid or unsupported XML declaration.")]
    InvalidXmlDeclaration,

    /// Indicates that the NZB document has an invalid or unsupported `DOCTYPE` declaration.
    #[error("The NZB document has an invalid or unsupported DOCTYPE declaration.")]
    InvalidDoctype,

    /// Indicates that the XML root element is not `'nzb'`.
    #[error("The root element of the XML document is not 'nzb'. An NZB document must have an 'nzb' root element.")]
    InvalidRootElement,

    /// Indicates an invalid or missing required attribute in a `'file'` element.
    #[error("Invalid or missing required attribute '{kind}' in 'file' element at index {index}.")]
    InvalidFileAttribute {
        /// The attribute that was invalid or missing.
        kind: FileAttributeKind,
        /// Zero-based index of the `'file'` element in the document.
        index: usize,
    },

    /// Indicates an invalid or missing `'groups'` element within a `'file'` element.
    #[error(
        "Invalid or missing 'groups' element in 'file' element at index {index}. \
        Each 'file' element must contain at least one valid 'group' element."
    )]
    MissingGroups {
        /// Zero-based index of the `'file'` element in the document.
        index: usize,
    },

    /// Indicates an invalid or missing `'segments'` element within a `'file'` element.
    #[error(
        "Invalid or missing 'segments' element in 'file' element at index {index}. \
        Each 'file' element must contain at least one valid 'segment' element."
    )]
    MissingSegments {
        /// Zero-based index of the `'file'` element in the document.
        index: usize,
    },

    /// Indicates that the NZB document contains no `'file'` elements.
    #[error(
        "Invalid or missing 'file' element in the NZB document. \
        The NZB document must contain at least one valid 'file' element."
    )]
    MissingFiles,

    /// Indicates that the NZB document contains only `.par2` files.
    #[error(
        "The NZB document contains only `.par2` files. \
        It must include at least one non-`.par2` file."
    )]
    OnlyPar2Files,
}

impl From<NzbError> for NzbParseError {
    fn from(err: NzbError) -> Self {
        match err {
            NzbError::MissingFiles => Self::MissingFiles,
            NzbError::OnlyPar2Files => Self::OnlyPar2Files,
        }
    }
}

/// Represents errors that can occur when parsing an NZB from raw bytes.
#[derive(Error, Debug)]
pub enum NzbFromBytesError {
    /// Indicates that the input bytes are not valid UTF-8.
    #[error("The NZB input is not valid UTF-8 and could not be decoded: {0}")]
    Utf8(#[from] Utf8Error),

    /// Indicates that Gzip decompression of the input failed.
    #[error("The Gzip-compressed NZB input could not be decompressed: {0}")]
    Gzip(#[source] io::Error),

    /// Indicates that the input is Gzip-compressed, but the `gzip` feature is disabled.
    #[error(
        "The NZB input is Gzip-compressed, but the `gzip` feature is not enabled. \
        Enable the `gzip` feature to parse compressed NZBs."
    )]
    GzipUnsupported,

    /// Indicates that the NZB input (or its gzip-decompressed contents) exceeded the maximum allowed size.
    #[error("The NZB input exceeds the maximum allowed size of {limit} bytes.")]
    SizeLimit {
        /// The maximum allowed size in bytes.
        limit: usize,
    },

    /// Indicates that the NZB document could not be parsed.
    #[error("The NZB document could not be parsed: {0}")]
    Parse(#[from] NzbParseError),
}

/// Represents errors that can occur when loading and parsing an NZB from a file path.
#[derive(Error, Debug)]
pub enum NzbFromFileError {
    /// Indicates an I/O error while reading the NZB file.
    #[error("The NZB file '{}' could not be read: {source}", path.display())]
    Io {
        /// The path to the file that was being accessed.
        path: PathBuf,
        /// The underlying I/O error.
        #[source]
        source: io::Error,
    },

    /// Indicates that the file contents are not valid UTF-8.
    #[error(
        "The NZB file '{}' is not valid UTF-8 and could not be decoded: {source}",
        path.display()
    )]
    Utf8 {
        /// The path to the file.
        path: PathBuf,
        /// The underlying UTF-8 validation error.
        #[source]
        source: Utf8Error,
    },

    /// Indicates that Gzip decompression of the file failed.
    #[error(
        "The Gzip-compressed NZB file '{}' could not be decompressed: {source}",
        path.display()
    )]
    Gzip {
        /// The path to the file.
        path: PathBuf,
        /// The underlying I/O error reported during Gzip decompression.
        #[source]
        source: io::Error,
    },

    /// Indicates that the file is Gzip-compressed, but the `gzip` feature is disabled.
    #[error(
        "The NZB file '{}' is Gzip-compressed, but the `gzip` feature is not enabled. \
        Enable the `gzip` feature to parse compressed NZBs.",
        path.display()
    )]
    GzipUnsupported {
        /// The path to the file.
        path: PathBuf,
    },

    /// Indicates that the NZB file (or its gzip-decompressed contents) exceeded the maximum allowed size.
    #[error(
        "The NZB file '{}' exceeds the maximum allowed size of {limit} bytes.",
        path.display()
    )]
    SizeLimit {
        /// The path to the file.
        path: PathBuf,
        /// The maximum allowed size in bytes.
        limit: usize,
    },

    /// Indicates that the NZB file could not be parsed.
    #[error("The NZB file '{}' could not be parsed: {source}", path.display())]
    Parse {
        /// The path to the file.
        path: PathBuf,
        /// The underlying NZB parsing error.
        #[source]
        source: NzbParseError,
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
            | Self::SizeLimit { path, .. }
            | Self::Parse { path, .. } => path,
        }
    }

    pub(crate) fn from_bytes_error(err: NzbFromBytesError, path: PathBuf) -> Self {
        match err {
            NzbFromBytesError::Utf8(source) => Self::Utf8 { path, source },
            NzbFromBytesError::Gzip(source) => Self::Gzip { path, source },
            NzbFromBytesError::GzipUnsupported => Self::GzipUnsupported { path },
            NzbFromBytesError::SizeLimit { limit } => Self::SizeLimit { path, limit },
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
}
