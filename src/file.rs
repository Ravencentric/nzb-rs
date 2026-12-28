use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::num::NonZeroUsize;

use crate::errors::FileError;
use crate::segment::{Segment, Segments};
use crate::subject;
use crate::timestamp::Timestamp;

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

/// Borrowed view over the file path extracted from a [`File`]'s subject,
/// returned by [`File::path`] (and iterated by [`Nzb::paths`](crate::Nzb::paths),
/// [`Files::paths`](crate::Files::paths), and [`Par2::paths`](crate::Par2::paths)).
///
/// Guaranteed to end in a valid, non-empty file name component. Both `/` and `\`
/// are treated as path separators identically on all platforms.
///
/// Many real-world NZBs (particularly BDMV and multi-folder releases, e.g.
/// `BDMV/STREAM/00000.m2ts`) include a relative directory prefix rather than
/// just a bare file name. Use [`parent`](Self::parent) and [`name`](Self::name)
/// if you need those components separately.
///
/// Regardless of structure, this is raw text extracted from an untrusted
/// subject string and can be any arbitrary string or path (such as an absolute
/// path like `/evil.sh`, parent traversal like `../../evil.sh`, `/` inside
/// bracketed counters like `[04/25]`, or OS-reserved characters). Handle it
/// with care and sanitize it before passing it to filesystem APIs.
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
    ///
    /// Note that this is raw subject text and may still contain `/` or `\` inside
    /// bracketed groups (e.g. `[04/25] - Song.flac`) or other OS-invalid characters;
    /// sanitize it before passing to filesystem APIs.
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

impl File {
    /// Creates a new [`File`] instance.
    ///
    /// Groups are trimmed, sorted, and deduplicated (whitespace-only entries are
    /// dropped). Segments are sorted and deduplicated by sequence number, keeping
    /// the first segment seen for each number.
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
        segments.dedup_by_key(|s| s.number());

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
    ///
    /// See [`FilePath`] for details on directory prefixes (common in BDMV releases)
    /// and handling untrusted paths safely.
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
        self.path()
            .is_none_or(|path| subject::is_obfuscated(path.stem(), path.extension()))
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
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
            [
                Segment::new(2, 200, "second-first@example").unwrap(),
                Segment::new(1, 100, "first@example").unwrap(),
                Segment::new(2, 999, "second-dup@example").unwrap(),
            ],
        )
        .unwrap();

        assert_eq!(file.poster(), "");
        assert_eq!(file.subject(), "");
        assert_eq!(file.path(), None);
        assert_eq!(file.groups(), ["alt.binaries.a", "alt.binaries.b"]);
        assert_eq!(
            file.segments().as_slice(),
            [
                Segment::new(1, 100, "first@example").unwrap(),
                Segment::new(2, 200, "second-first@example").unwrap(),
            ]
        );
        assert_eq!(file.size(), 300);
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

    /// Generates a mix of arbitrary UTF-8 strings and token-assembled paths/subjects
    /// exercising separators, dot segments, disc/archive names, brackets, and UTF-8.
    fn subject_strategy() -> impl Strategy<Value = String> {
        const TOKENS: &[&str] = &[
            "/",
            "\\",
            ".",
            "..",
            "BDMV",
            "STREAM",
            "00000.m2ts",
            "movie.part01.rar",
            "a.par2",
            "[04/25]",
            "\"",
            "é",
            "🦀",
            " ",
            " - ",
            "yEnc",
        ];

        prop_oneof![
            any::<String>(),
            prop::collection::vec(prop::sample::select(TOKENS), 0..=16).prop_map(|parts| parts.concat()),
        ]
    }

    /// Generates valid `File` instances with varied posters, timestamps, subjects,
    /// groups, and segments for checking `Ord` and `Eq` laws.
    fn arbitrary_file() -> impl Strategy<Value = File> {
        const POSTERS: &[&str] = &["alice", "bob", "poster@example", ""];
        const SUBJECTS: &[&str] = &[
            r#"[1/10] - "movie.mkv" yEnc (1/1) 100"#,
            r#"[2/10] - "movie.mkv" yEnc (1/1) 100"#,
            r#"[10/10] - "movie.mkv" yEnc (1/1) 100"#,
            r#"[2/10] - "other.rar" yEnc (1/1) 100"#,
            r#"(1/5) - "archive.par2" yEnc (1/1) 100"#,
            r#""readme.nfo" yEnc (1/1) 100"#,
            "no extractable filename",
        ];
        const GROUPS: &[&str] = &["alt.binaries.a", "alt.binaries.b", " alt.binaries.a ", "alt.binaries.c"];

        (
            prop::sample::select(POSTERS),
            0u64..=Timestamp::MAX.as_secs(),
            prop::sample::select(SUBJECTS),
            prop::collection::vec(prop::sample::select(GROUPS), 1..=3),
            prop::collection::vec((1u32..=20, 0u32..=10_000), 1..=4),
        )
            .prop_map(|(poster, secs, subject, groups, segs)| {
                let segments = segs
                    .into_iter()
                    .enumerate()
                    .map(|(i, (num, size))| Segment::new(num, size, format!("id{num}-{i}@example")).unwrap());
                File::new(poster, Timestamp::from_secs(secs).unwrap(), subject, groups, segments).unwrap()
            })
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1_000))]

        /// Verifies that `File::path` and `FilePath` accessors never panic and
        /// maintain consistent name, stem, extension, parent, and type flags.
        #[test]
        fn test_file_path_invariants(subject in subject_strategy()) {
            let file = File::new("poster", TIMESTAMP, subject, ["alt.binaries.test"], segments([1])).unwrap();
            prop_assert!(!(file.is_par2() && file.is_rar()));

            if let Some(path) = file.path() {
                prop_assert!(!path.as_str().is_empty());
                prop_assert!(!path.name().is_empty());
                prop_assert!(!matches!(path.name(), "." | ".."));
                prop_assert!(path.as_str().ends_with(path.name()));

                if let Some(ext) = path.extension() {
                    let stem = path.stem();
                    let expected_name = format!("{stem}.{ext}");
                    let dotted_ext = format!(".{ext}");
                    prop_assert_eq!(expected_name, path.name());
                    prop_assert!(path.has_extension(ext));
                    prop_assert!(path.has_extension(dotted_ext));
                    prop_assert!(file.has_extension(ext));
                } else {
                    prop_assert_eq!(path.stem(), path.name());
                    prop_assert!(!file.is_par2());
                    prop_assert!(!file.is_rar());
                }

                if let Some(parent) = path.parent() {
                    prop_assert!(!parent.is_empty());
                    prop_assert!(path.as_str().starts_with(parent));
                }
            }

            let _ = file.is_obfuscated();
        }
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        /// Verifies reflexivity, `Eq` consistency, antisymmetry, and transitivity
        /// for `File`'s custom `Ord` implementation.
        #[test]
        fn test_file_ord_and_eq_laws(a in arbitrary_file(), b in arbitrary_file(), c in arbitrary_file()) {
            prop_assert_eq!(a.cmp(&a), Ordering::Equal);
            prop_assert_eq!(a.cmp(&b) == Ordering::Equal, a == b);
            prop_assert_eq!(a.cmp(&b), b.cmp(&a).reverse());

            let mut sorted = [a, b, c];
            sorted.sort();
            prop_assert!(sorted[0] <= sorted[1]);
            prop_assert!(sorted[1] <= sorted[2]);
            prop_assert!(sorted[0] <= sorted[2]);
        }
    }
}
