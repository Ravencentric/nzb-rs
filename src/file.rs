use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZeroUsize;

use jiff::Timestamp;

use crate::errors::FileError;
use crate::segment::{Segment, Segments};
use crate::subject;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct FileCache {
    size: u64,
    path: Option<subject::PathSpan>,
    filenum: Option<(u32, u32)>,
    is_par2: bool,
    is_rar: bool,
}

impl FileCache {
    fn new(subject: &str, size: u64) -> Self {
        let path = subject::file_path_span(subject);
        let ext = path.and_then(|span| span.ext.map(|ext| &subject[span.start + ext.get()..span.end.get()]));
        let is_par2 = ext.is_some_and(subject::is_par2_ext);
        let is_rar = !is_par2 && ext.is_some_and(subject::is_rar_ext);
        Self {
            size,
            path,
            filenum: subject::file_number(subject),
            is_par2,
            is_rar,
        }
    }
}

/// Borrowed view over the file path extracted from a [`File`]'s subject.
///
/// Guaranteed to end in a valid, non-empty file name component. Both `/` and `\`
/// are treated as path separators identically on all platforms.
#[derive(Copy, Clone)]
pub struct FilePath<'a> {
    path: &'a str,
    name: usize,
    ext: Option<NonZeroUsize>,
}

impl<'a> FilePath<'a> {
    /// Full extracted path, including any directory prefix.
    #[inline]
    #[must_use]
    pub fn as_str(&self) -> &'a str {
        self.path
    }

    /// Directory prefix before the final path separator, if any.
    #[inline]
    #[must_use]
    pub fn parent(&self) -> Option<&'a str> {
        if self.name == 0 {
            return None;
        }
        let dir = self.path[..self.name - 1].trim_end_matches(['/', '\\']);
        if dir.is_empty() {
            // Only leading separators preceded the filename (e.g. `"/movie.mkv"` or `"///movie.mkv"`),
            // so return the root separator itself (`"/"` or `r"\"`) instead of an empty string.
            Some(&self.path[..1])
        } else {
            Some(dir)
        }
    }

    /// Final file name component (with its extension), without any directory prefix.
    #[inline]
    #[must_use]
    pub fn name(&self) -> &'a str {
        &self.path[self.name..]
    }

    /// Final file name component without its extension.
    #[inline]
    #[must_use]
    pub fn stem(&self) -> &'a str {
        match self.ext {
            Some(ext) => &self.path[self.name..ext.get() - 1],
            None => self.name(),
        }
    }

    /// Extension of the final file name component (without the leading dot), if any.
    #[inline]
    #[must_use]
    pub fn extension(&self) -> Option<&'a str> {
        self.ext.map(|ext| &self.path[ext.get()..])
    }

    /// Returns [`true`] if the final file name component has the specified extension.
    ///
    /// Compares case-insensitively after trimming whitespace and stripping a single leading dot.
    #[inline]
    #[must_use]
    pub fn has_extension(&self, ext: impl AsRef<str>) -> bool {
        self.extension()
            .is_some_and(|file_ext| subject::ext_matches(file_ext, ext.as_ref()))
    }

    /// Returns [`true`] if the path is absolute on Unix or Windows
    /// (starts with `/`, a UNC/verbatim prefix `\\`, or a drive root like `C:\` or `C:/`).
    #[inline]
    #[must_use]
    pub fn is_absolute(&self) -> bool {
        matches!(
            self.path.as_bytes(),
            [b'/', ..] | [b'\\', b'\\', ..] | [b'a'..=b'z' | b'A'..=b'Z', b':', b'/' | b'\\', ..]
        )
    }
}

impl fmt::Debug for FilePath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("FilePath").field(&self.path).finish()
    }
}

impl fmt::Display for FilePath<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.path)
    }
}

impl PartialEq for FilePath<'_> {
    #[inline]
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for FilePath<'_> {}

impl PartialOrd for FilePath<'_> {
    #[inline]
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FilePath<'_> {
    #[inline]
    fn cmp(&self, other: &Self) -> Ordering {
        self.path.cmp(other.path)
    }
}

impl Hash for FilePath<'_> {
    #[inline]
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.path.hash(state);
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for FilePath<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(self.path)
    }
}

impl AsRef<str> for FilePath<'_> {
    #[inline]
    fn as_ref(&self) -> &str {
        self.path
    }
}

impl<'a> From<FilePath<'a>> for &'a str {
    #[inline]
    fn from(path: FilePath<'a>) -> Self {
        path.path
    }
}

impl PartialEq<str> for FilePath<'_> {
    #[inline]
    fn eq(&self, other: &str) -> bool {
        self.path == other
    }
}

impl PartialEq<&str> for FilePath<'_> {
    #[inline]
    fn eq(&self, other: &&str) -> bool {
        self.path == *other
    }
}

impl PartialEq<String> for FilePath<'_> {
    #[inline]
    fn eq(&self, other: &String) -> bool {
        self.path == other
    }
}

impl PartialEq<FilePath<'_>> for str {
    #[inline]
    fn eq(&self, other: &FilePath<'_>) -> bool {
        self == other.path
    }
}

impl PartialEq<FilePath<'_>> for &str {
    #[inline]
    fn eq(&self, other: &FilePath<'_>) -> bool {
        *self == other.path
    }
}

impl PartialEq<FilePath<'_>> for String {
    #[inline]
    fn eq(&self, other: &FilePath<'_>) -> bool {
        self == other.path
    }
}

/// Represents a single file, consisting of segments that make up a file.
#[derive(Clone, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct File {
    poster: String,
    posted_at: Timestamp,
    subject: String,
    groups: Vec<String>,
    segments: Vec<Segment>,
    #[cfg_attr(feature = "serde", serde(skip))]
    cache: FileCache,
}

#[expect(clippy::missing_fields_in_debug, reason = "omits internal memoized cache")]
impl fmt::Debug for File {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("File")
            .field("poster", &self.poster)
            .field("posted_at", &self.posted_at)
            .field("subject", &self.subject)
            .field("groups", &self.groups)
            .field("segments", &self.segments)
            .finish()
    }
}

impl Ord for File {
    fn cmp(&self, other: &Self) -> Ordering {
        // Order numbered files (`[1/10]`, `[2/10]`, ...) before unnumbered files.
        let numbered = match (self.cache.filenum, other.cache.filenum) {
            (Some(a), Some(b)) => a.cmp(&b),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => Ordering::Equal,
        };

        numbered
            .then_with(|| self.subject.cmp(&other.subject))
            .then_with(|| self.posted_at.cmp(&other.posted_at))
            .then_with(|| self.poster.cmp(&other.poster))
            .then_with(|| self.groups.cmp(&other.groups))
            .then_with(|| self.segments.cmp(&other.segments))
    }
}

impl PartialOrd for File {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for File {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        struct RawFile {
            poster: String,
            posted_at: Timestamp,
            subject: String,
            groups: Vec<String>,
            segments: Vec<Segment>,
        }

        let raw = RawFile::deserialize(deserializer)?;
        Self::new(raw.poster, raw.posted_at, raw.subject, raw.groups, raw.segments).map_err(serde::de::Error::custom)
    }
}

pub(crate) struct ParsedFile<'a> {
    pub(crate) poster: &'a str,
    pub(crate) posted_at: Timestamp,
    pub(crate) subject: &'a str,
    pub(crate) groups: &'a [&'a str],
    pub(crate) segments: Vec<Segment>,
    pub(crate) is_sorted: bool,
    pub(crate) size: u64,
}

impl File {
    /// Creates a new [`File`] instance.
    ///
    /// # Errors
    ///
    /// Returns [`FileError::MissingGroups`] if no valid groups are provided,
    /// or [`FileError::MissingSegments`] if no segments are provided.
    pub fn new(
        poster: impl Into<String>,
        posted_at: Timestamp,
        subject: impl Into<String>,
        groups: impl IntoIterator<Item = impl Into<String>>,
        segments: impl IntoIterator<Item = Segment>,
    ) -> Result<Self, FileError> {
        let mut groups: Vec<String> = groups
            .into_iter()
            .filter_map(|group| {
                let group = group.into();
                let trimmed = group.trim();
                if trimmed.is_empty() {
                    None
                } else if trimmed.len() == group.len() {
                    Some(group)
                } else {
                    Some(trimmed.to_owned())
                }
            })
            .collect();

        if groups.is_empty() {
            return Err(FileError::MissingGroups);
        }

        let mut segments: Vec<Segment> = segments.into_iter().collect();
        if segments.is_empty() {
            return Err(FileError::MissingSegments);
        }

        groups.sort_unstable();
        groups.dedup();
        segments.sort_by_key(Segment::number);

        let subject = subject.into();
        let size = segments
            .iter()
            .fold(0u64, |acc, s| acc.saturating_add(u64::from(s.size())));
        let cache = FileCache::new(&subject, size);

        Ok(Self {
            poster: poster.into(),
            posted_at,
            subject,
            groups,
            segments,
            cache,
        })
    }

    pub(crate) fn from_parsed(parsed: ParsedFile<'_>) -> Self {
        let ParsedFile {
            poster,
            posted_at,
            subject,
            groups,
            mut segments,
            is_sorted,
            size,
        } = parsed;

        debug_assert!(!groups.is_empty());
        debug_assert!(groups.windows(2).all(|pair| pair[0] < pair[1]));
        debug_assert!(!segments.is_empty());
        debug_assert!(!is_sorted || segments.is_sorted_by_key(Segment::number));
        debug_assert_eq!(
            size,
            segments
                .iter()
                .fold(0u64, |acc, s| acc.saturating_add(u64::from(s.size())))
        );

        if !is_sorted {
            segments.sort_by_key(Segment::number);
        }

        Self {
            poster: poster.to_owned(),
            posted_at,
            subject: subject.to_owned(),
            groups: groups.iter().map(|&g| g.to_owned()).collect(),
            segments,
            cache: FileCache::new(subject, size),
        }
    }

    /// Poster of the file.
    #[inline]
    #[must_use]
    pub fn poster(&self) -> &str {
        &self.poster
    }

    /// Date and time the file was posted, in UTC.
    #[inline]
    #[must_use]
    pub fn posted_at(&self) -> Timestamp {
        self.posted_at
    }

    /// Subject associated with the file.
    #[inline]
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Usenet groups listed for the file.
    #[inline]
    #[must_use]
    pub fn groups(&self) -> &[String] {
        &self.groups
    }

    /// Segments that make up the file.
    #[inline]
    #[must_use]
    pub fn segments(&self) -> Segments<'_> {
        Segments::new(&self.segments)
    }

    /// Size of the file calculated from the sum of segment sizes.
    #[inline]
    #[must_use]
    pub fn size(&self) -> u64 {
        self.cache.size
    }

    /// File path extracted from the subject, if a valid filename could be identified.
    #[inline]
    #[must_use]
    pub fn path(&self) -> Option<FilePath<'_>> {
        self.cache.path.map(|span| FilePath {
            path: &self.subject[span.start..span.end.get()],
            name: span.name,
            ext: span.ext,
        })
    }

    /// Returns [`true`] if the file has the specified extension, [`false`] otherwise.
    ///
    /// Compares case-insensitively after trimming whitespace and stripping a single leading dot.
    #[inline]
    #[must_use]
    pub fn has_extension(&self, ext: impl AsRef<str>) -> bool {
        self.path().is_some_and(|path| path.has_extension(ext))
    }

    /// Returns [`true`] if the file is a `.par2` file, [`false`] otherwise.
    #[inline]
    #[must_use]
    pub fn is_par2(&self) -> bool {
        self.cache.is_par2
    }

    /// Returns [`true`] if the file is a `.rar` file, [`false`] otherwise.
    #[inline]
    #[must_use]
    pub fn is_rar(&self) -> bool {
        self.cache.is_rar
    }

    /// Returns [`true`] if the file is obfuscated, [`false`] otherwise.
    #[inline]
    #[must_use]
    pub fn is_obfuscated(&self) -> bool {
        self.path().is_none_or(|path| subject::is_obfuscated(path.stem()))
    }
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::testing::{TIMESTAMP, TestFile, segments};

    #[test]
    fn test_file_validation_and_normalization() {
        assert_eq!(
            File::new("poster", TIMESTAMP, "sub", ["   ", ""], segments([1])),
            Err(FileError::MissingGroups)
        );
        assert_eq!(
            File::new("poster", TIMESTAMP, "sub", ["alt.binaries.test"], []),
            Err(FileError::MissingSegments)
        );

        let file = File::new(
            "",
            TIMESTAMP,
            "",
            [" alt.binaries.b ", "alt.binaries.a", "alt.binaries.b", "   "],
            segments([2, 1]),
        )
        .unwrap();

        assert_eq!(file.poster(), "");
        assert_eq!(file.subject(), "");
        assert_eq!(file.path(), None);
        assert_eq!(file.groups(), ["alt.binaries.a", "alt.binaries.b"]);
        assert_eq!(file.segments().iter().map(Segment::number).collect::<Vec<_>>(), [1, 2]);
    }

    struct ObfuscatedPathCase {
        path: &'static str,
        name: Option<&'static str>,
        is_obfuscated: bool,
    }

    #[rstest]
    #[case::nested_obfuscated_unix(ObfuscatedPathCase {
        path: "A Directory Should Not Count 2020/599c1c9e2bdfb5114044bf25152b7eaa.mkv",
        name: Some("599c1c9e2bdfb5114044bf25152b7eaa.mkv"),
        is_obfuscated: true,
    })]
    #[case::nested_clean_windows(ObfuscatedPathCase {
        path: r"C:\Users\bob\Great Distro (2020).iso",
        name: Some("Great Distro (2020).iso"),
        is_obfuscated: false,
    })]
    #[case::directory_only(ObfuscatedPathCase {
        path: "foo.mkv/",
        name: None,
        is_obfuscated: true,
    })]
    fn test_file_obfuscation_with_directory_prefixes(#[case] case: ObfuscatedPathCase) {
        let file = TestFile::with_path(case.path).build();
        assert_eq!(file.path().map(|p| p.name()), case.name);
        assert_eq!(file.is_obfuscated(), case.is_obfuscated);
    }

    #[derive(Debug, PartialEq, Eq)]
    struct PathParts<'a> {
        parent: Option<&'a str>,
        name: &'a str,
        stem: &'a str,
        extension: Option<&'a str>,
    }

    #[rstest]
    #[case::flat(
        "movie.mkv",
        PathParts {
            parent: None,
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::nested_with_brackets(
        "Season 1/[04/25] - Song (1/2).flac",
        PathParts {
            parent: Some("Season 1"),
            name: "[04/25] - Song (1/2).flac",
            stem: "[04/25] - Song (1/2)",
            extension: Some("flac"),
        }
    )]
    #[case::windows_path(
        r"C:\Users\bob\Great Distro (2020).iso",
        PathParts {
            parent: Some(r"C:\Users\bob"),
            name: "Great Distro (2020).iso",
            stem: "Great Distro (2020)",
            extension: Some("iso"),
        }
    )]
    #[case::unix_root(
        "/movie.mkv",
        PathParts {
            parent: Some("/"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::repeated_root_slashes(
        "///movie.mkv",
        PathParts {
            parent: Some("/"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::repeated_inner_slashes(
        "a/b//movie.mkv",
        PathParts {
            parent: Some("a/b"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::dotfile_in_dir(
        "dir/.hidden",
        PathParts {
            parent: Some("dir"),
            name: ".hidden",
            stem: ".hidden",
            extension: None,
        }
    )]
    #[case::windows_drive_root_backslash(
        r"C:\movie.mkv",
        PathParts {
            parent: Some("C:"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::windows_drive_root_forward_slash(
        "C:/movie.mkv",
        PathParts {
            parent: Some("C:"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::windows_unc(
        r"\\server\share\movie.mkv",
        PathParts {
            parent: Some(r"\\server\share"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::windows_rooted_backslash(
        r"\movie.mkv",
        PathParts {
            parent: Some(r"\"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    #[case::windows_repeated_inner_backslashes(
        r"a\b\\movie.mkv",
        PathParts {
            parent: Some(r"a\b"),
            name: "movie.mkv",
            stem: "movie",
            extension: Some("mkv"),
        }
    )]
    fn test_file_path_components(#[case] raw_path: &str, #[case] expected: PathParts<'_>) {
        let file = TestFile::with_path(raw_path).build();
        let path = file.path().unwrap();
        assert_eq!(path.as_str(), raw_path);
        assert_eq!(
            PathParts {
                parent: path.parent(),
                name: path.name(),
                stem: path.stem(),
                extension: path.extension(),
            },
            expected
        );
    }

    #[test]
    fn test_file_path_traits_and_extension_matching() {
        let flat = TestFile::with_path("movie.mkv").build();
        let nested = TestFile::with_path("Season 1/movie.mkv").build();
        let path = flat.path().unwrap();

        assert_eq!(path, "movie.mkv");
        assert_eq!("movie.mkv", path);
        assert_eq!(path.as_ref(), "movie.mkv");
        assert_eq!(path.to_string(), "movie.mkv");
        assert_eq!(format!("{path:?}"), r#"FilePath("movie.mkv")"#);
        assert!(path > nested.path().unwrap());

        let owned = String::from("movie.mkv");
        assert_eq!(path, owned);
        assert_eq!(owned, path);

        let borrowed: &str = path.into();
        assert_eq!(borrowed, "movie.mkv");

        assert!(path.has_extension("MKV"));
        assert!(path.has_extension(".mkv"));
        assert!(!path.has_extension("mp4"));
    }

    #[rstest]
    #[case::unix_root("/movie.mkv")]
    #[case::unix_nested("/etc/passwd")]
    #[case::windows_backslash(r"C:\Users\bob\movie.mkv")]
    #[case::windows_forward_slash("c:/Users/bob/movie.mkv")]
    #[case::windows_unc(r"\\server\share\movie.mkv")]
    #[case::windows_verbatim(r"\\?\C:\movie.mkv")]
    fn test_file_path_is_absolute(#[case] path: &str) {
        assert!(TestFile::with_path(path).build().path().unwrap().is_absolute());
    }

    #[rstest]
    #[case::flat("movie.mkv")]
    #[case::relative_dir("Season 1/movie.mkv")]
    #[case::parent_traversal("../movie.mkv")]
    #[case::drive_relative("C:movie.mkv")]
    #[case::colon_in_title("V: The Complete Series.mkv")]
    #[case::rooted_backslash(r"\movie.mkv")]
    fn test_file_path_is_relative(#[case] path: &str) {
        assert!(!TestFile::with_path(path).build().path().unwrap().is_absolute());
    }

    #[test]
    fn test_file_ord_matches_file_number_then_subject() {
        let f2_a = TestFile::new(r#"[2/10] - "a.mkv""#).build();
        let f2_b = TestFile::new(r#"[2/10] - "b.mkv""#).build();
        let f10 = TestFile::new(r#"[10/10] - "a.mkv""#).build();
        let unnumbered_a = TestFile::new(r#""a.nfo""#).build();
        let unnumbered_r = TestFile::new(r#""release.nfo""#).build();

        let mut files = [
            unnumbered_r.clone(),
            f10.clone(),
            f2_b.clone(),
            unnumbered_a.clone(),
            f2_a.clone(),
        ];
        files.sort();
        assert_eq!(files, [f2_a, f2_b, f10, unnumbered_a, unnumbered_r]);
    }

    #[test]
    fn test_file_size_sums_past_u32_max() {
        let file = File::new(
            "poster",
            TIMESTAMP,
            r#"[1/1] - "huge.mkv""#,
            ["g"],
            [
                Segment::new(1, u32::MAX, "id1@example").unwrap(),
                Segment::new(2, u32::MAX, "id2@example").unwrap(),
            ],
        )
        .unwrap();

        assert_eq!(file.size(), u64::from(u32::MAX) * 2);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_file_serde_roundtrip_and_cached_fields() {
        let file = TestFile::new(r#"[1/1] - "movie.mkv""#).build();

        let json = serde_json::to_string(&file).unwrap();
        assert!(!json.contains(r#""cache""#));

        let roundtripped: File = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtripped, file);
        assert_eq!(roundtripped.path().unwrap().name(), "movie.mkv");
        assert_eq!(
            serde_json::to_string(&roundtripped.path().unwrap()).unwrap(),
            r#""movie.mkv""#
        );
        assert_eq!(roundtripped.size(), 100);
    }

    #[cfg(feature = "serde")]
    #[rstest]
    #[case::empty_groups(
        r#"{
            "poster": "poster",
            "posted_at": "2024-01-28T10:38:28Z",
            "subject": "subject",
            "groups": [],
            "segments": [
                {
                    "number": 1,
                    "size": 10,
                    "message_id": "a@example"
                }
            ]
        }"#
    )]
    #[case::empty_segments(
        r#"{
            "poster": "poster",
            "posted_at": "2024-01-28T10:38:28Z",
            "subject": "subject",
            "groups": ["alt.binaries.test"],
            "segments": []
        }"#
    )]
    fn test_file_serde_rejects_invalid(#[case] json: &str) {
        assert!(serde_json::from_str::<File>(json).is_err());
    }
}
