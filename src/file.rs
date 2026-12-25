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
    #[must_use]
    pub fn as_str(&self) -> &'a str {
        self.path
    }

    /// Directory prefix before the final path separator, if any.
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
    #[must_use]
    pub fn name(&self) -> &'a str {
        &self.path[self.name..]
    }

    /// Final file name component without its extension.
    #[must_use]
    pub fn stem(&self) -> &'a str {
        match self.ext {
            Some(ext) => &self.path[self.name..ext.get() - 1],
            None => self.name(),
        }
    }

    /// Extension of the final file name component (without the leading dot), if any.
    #[must_use]
    pub fn extension(&self) -> Option<&'a str> {
        self.ext.map(|ext| &self.path[ext.get()..])
    }

    /// Returns [`true`] if the final file name component has the specified extension.
    ///
    /// Compares case-insensitively after trimming whitespace and stripping a single leading dot.
    #[must_use]
    pub fn has_extension(&self, ext: impl AsRef<str>) -> bool {
        self.extension()
            .is_some_and(|file_ext| subject::ext_matches(file_ext, ext.as_ref()))
    }

    /// Returns [`true`] if the path is absolute on Unix or Windows
    /// (starts with `/`, a UNC/verbatim prefix `\\`, or a drive root like `C:\` or `C:/`).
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
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
    }
}

impl Eq for FilePath<'_> {}

impl PartialOrd for FilePath<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for FilePath<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.path.cmp(other.path)
    }
}

impl Hash for FilePath<'_> {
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
    fn as_ref(&self) -> &str {
        self.path
    }
}

impl<'a> From<FilePath<'a>> for &'a str {
    fn from(path: FilePath<'a>) -> Self {
        path.path
    }
}

impl PartialEq<str> for FilePath<'_> {
    fn eq(&self, other: &str) -> bool {
        self.path == other
    }
}

impl PartialEq<&str> for FilePath<'_> {
    fn eq(&self, other: &&str) -> bool {
        self.path == *other
    }
}

impl PartialEq<String> for FilePath<'_> {
    fn eq(&self, other: &String) -> bool {
        self.path == other
    }
}

impl PartialEq<FilePath<'_>> for str {
    fn eq(&self, other: &FilePath<'_>) -> bool {
        self == other.path
    }
}

impl PartialEq<FilePath<'_>> for &str {
    fn eq(&self, other: &FilePath<'_>) -> bool {
        *self == other.path
    }
}

impl PartialEq<FilePath<'_>> for String {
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
        let cache = FileCache {
            size: segments
                .iter()
                .fold(0u64, |acc, s| acc.saturating_add(u64::from(s.size()))),
            path: subject::file_path_span(&subject),
            filenum: subject::file_number(&subject),
        };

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
    #[must_use]
    pub fn poster(&self) -> &str {
        &self.poster
    }

    /// Date and time the file was posted, in UTC.
    #[must_use]
    pub fn posted_at(&self) -> Timestamp {
        self.posted_at
    }

    /// Subject associated with the file.
    #[must_use]
    pub fn subject(&self) -> &str {
        &self.subject
    }

    /// Usenet groups listed for the file.
    #[must_use]
    pub fn groups(&self) -> &[String] {
        &self.groups
    }

    /// Segments that make up the file.
    #[must_use]
    pub fn segments(&self) -> Segments<'_> {
        Segments::new(&self.segments)
    }

    /// Size of the file calculated from the sum of segment sizes.
    #[must_use]
    pub fn size(&self) -> u64 {
        self.cache.size
    }

    /// File path extracted from the subject, if a valid filename could be identified.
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
    #[must_use]
    pub fn has_extension(&self, ext: impl AsRef<str>) -> bool {
        self.path().is_some_and(|path| path.has_extension(ext))
    }

    /// Returns [`true`] if the file is a `.par2` file, [`false`] otherwise.
    #[must_use]
    pub fn is_par2(&self) -> bool {
        self.path()
            .and_then(|path| path.extension())
            .is_some_and(subject::is_par2_ext)
    }

    /// Returns [`true`] if the file is a `.rar` file, [`false`] otherwise.
    #[must_use]
    pub fn is_rar(&self) -> bool {
        self.path()
            .and_then(|path| path.extension())
            .is_some_and(subject::is_rar_ext)
    }

    /// Returns [`true`] if the file is obfuscated, [`false`] otherwise.
    #[must_use]
    pub fn is_obfuscated(&self) -> bool {
        self.path().is_none_or(|path| subject::is_obfuscated(path.stem()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(number: u32) -> Segment {
        Segment::new(number, 100, format!("id{number}@example")).unwrap()
    }

    #[test]
    fn test_file_validation_and_normalization() {
        let ts = Timestamp::from_second(1_706_440_708).unwrap();

        assert_eq!(
            File::new("poster", ts, "sub", ["   ", ""], [seg(1)]),
            Err(FileError::MissingGroups)
        );
        assert_eq!(
            File::new("poster", ts, "sub", ["alt.binaries.test"], []),
            Err(FileError::MissingSegments)
        );

        let file = File::new(
            "",
            ts,
            "",
            [" alt.binaries.b ", "alt.binaries.a", "alt.binaries.b", "   "],
            [seg(2), seg(1)],
        )
        .unwrap();

        assert_eq!(file.poster(), "");
        assert_eq!(file.subject(), "");
        assert_eq!(file.path(), None);
        assert_eq!(file.groups(), ["alt.binaries.a", "alt.binaries.b"]);
        assert_eq!(file.segments().iter().map(Segment::number).collect::<Vec<_>>(), [1, 2]);
    }

    #[test]
    fn test_file_name_and_obfuscation_with_directory_prefixes() {
        let ts = Timestamp::from_second(1_706_440_708).unwrap();

        let nested_obf = File::new(
            "p",
            ts,
            r#"[1/1] - "A Directory Should Not Count 2020/599c1c9e2bdfb5114044bf25152b7eaa.mkv" yEnc (1/1) 100"#,
            ["g"],
            [seg(1)],
        )
        .unwrap();
        let path = nested_obf.path().unwrap();
        assert_eq!(path.name(), "599c1c9e2bdfb5114044bf25152b7eaa.mkv");
        assert_eq!(path.stem(), "599c1c9e2bdfb5114044bf25152b7eaa");
        assert_eq!(path.extension(), Some("mkv"));
        assert!(nested_obf.is_obfuscated());

        let win = File::new(
            "p",
            ts,
            r#"[1/1] - "C:\Users\bob\Great Distro (2020).iso" yEnc (1/1) 100"#,
            ["g"],
            [seg(1)],
        )
        .unwrap();
        let path = win.path().unwrap();
        assert_eq!(path.name(), "Great Distro (2020).iso");
        assert_eq!(path.stem(), "Great Distro (2020)");
        assert_eq!(path.extension(), Some("iso"));
        assert!(!win.is_obfuscated());

        let dir_only = File::new("p", ts, r#"[1/1] - "foo.mkv/" yEnc (1/1) 100"#, ["g"], [seg(1)]).unwrap();
        assert_eq!(dir_only.path(), None);
        assert!(!dir_only.has_extension("mkv"));
        assert!(dir_only.is_obfuscated());
    }

    #[test]
    fn test_file_path_view_components_and_traits() {
        let ts = Timestamp::from_second(1_706_440_708).unwrap();

        let flat = File::new("p", ts, r#"[1/1] - "movie.mkv" yEnc (1/1) 100"#, ["g"], [seg(1)]).unwrap();
        let path = flat.path().unwrap();
        assert_eq!(path, "movie.mkv");
        assert_eq!("movie.mkv", path);
        assert_eq!(path.as_str(), "movie.mkv");
        assert_eq!(path.as_ref(), "movie.mkv");
        assert_eq!(path.to_string(), "movie.mkv");
        assert_eq!(path.parent(), None);
        assert_eq!(path.name(), "movie.mkv");
        assert_eq!(path.stem(), "movie");
        assert_eq!(path.extension(), Some("mkv"));

        let nested = File::new(
            "p",
            ts,
            r#"[1/1] - "Season 1/[04/25] - Song (1/2).flac" yEnc (1/1) 100"#,
            ["g"],
            [seg(1)],
        )
        .unwrap();
        let path = nested.path().unwrap();
        assert_eq!(path.as_str(), "Season 1/[04/25] - Song (1/2).flac");
        assert_eq!(path.parent(), Some("Season 1"));
        assert_eq!(path.name(), "[04/25] - Song (1/2).flac");
        assert_eq!(path.stem(), "[04/25] - Song (1/2)");
        assert_eq!(path.extension(), Some("flac"));

        let win = File::new(
            "p",
            ts,
            r#"[1/1] - "C:\Users\bob\Great Distro (2020).iso" yEnc (1/1) 100"#,
            ["g"],
            [seg(1)],
        )
        .unwrap();
        let path = win.path().unwrap();
        assert_eq!(path.parent(), Some(r"C:\Users\bob"));
        assert_eq!(path.name(), "Great Distro (2020).iso");
        assert_eq!(path.stem(), "Great Distro (2020)");
        assert_eq!(path.extension(), Some("iso"));

        let rooted = File::new("p", ts, r#"[1/1] - "/movie.mkv" yEnc (1/1) 100"#, ["g"], [seg(1)]).unwrap();
        assert_eq!(rooted.path().unwrap().parent(), Some("/"));
        assert_eq!(rooted.path().unwrap().name(), "movie.mkv");

        let multi_root = File::new("p", ts, r#"[1/1] - "///movie.mkv" yEnc (1/1) 100"#, ["g"], [seg(1)]).unwrap();
        assert_eq!(multi_root.path().unwrap().parent(), Some("/"));
        assert_eq!(multi_root.path().unwrap().name(), "movie.mkv");

        let repeated_sep = File::new("p", ts, r#"[1/1] - "a/b//movie.mkv" yEnc (1/1) 100"#, ["g"], [seg(1)]).unwrap();
        assert_eq!(repeated_sep.path().unwrap().parent(), Some("a/b"));

        let dotfile = File::new("p", ts, r#"[1/1] - "dir/.hidden" yEnc (1/1) 100"#, ["g"], [seg(1)]).unwrap();
        let dotpath = dotfile.path().unwrap();
        assert_eq!(dotpath.parent(), Some("dir"));
        assert_eq!(dotpath.name(), ".hidden");
        assert_eq!(dotpath.stem(), ".hidden");
        assert_eq!(dotpath.extension(), None);

        let dir_only = File::new("p", ts, r#"[1/1] - "foo.mkv/" yEnc (1/1) 100"#, ["g"], [seg(1)]).unwrap();
        assert_eq!(dir_only.path(), None);

        // Additional trait conversions, Debug, Ord, Hash, equality, and extension check.
        let flat_path = flat.path().unwrap();
        assert_eq!(format!("{flat_path:?}"), r#"FilePath("movie.mkv")"#);
        assert!(flat_path > nested.path().unwrap());
        let owned = String::from("movie.mkv");
        assert_eq!(flat_path, owned);
        assert_eq!(owned, flat_path);
        let borrowed: &str = flat_path.into();
        assert_eq!(borrowed, "movie.mkv");
        assert!(flat_path.has_extension("MKV"));
        assert!(flat_path.has_extension(".mkv"));
        assert!(!flat_path.has_extension("mp4"));
    }

    #[rstest::rstest]
    #[case::unix_root("/movie.mkv", true)]
    #[case::unix_nested("/etc/passwd", true)]
    #[case::windows_backslash(r"C:\Users\bob\movie.mkv", true)]
    #[case::windows_forward_slash("c:/Users/bob/movie.mkv", true)]
    #[case::windows_unc(r"\\server\share\movie.mkv", true)]
    #[case::windows_verbatim(r"\\?\C:\movie.mkv", true)]
    #[case::flat("movie.mkv", false)]
    #[case::relative_dir("Season 1/movie.mkv", false)]
    #[case::parent_traversal("../movie.mkv", false)]
    #[case::drive_relative("C:movie.mkv", false)]
    #[case::colon_in_title("V: The Complete Series.mkv", false)]
    #[case::rooted_backslash(r"\movie.mkv", false)]
    fn test_file_path_is_absolute(#[case] raw: &str, #[case] expected: bool) {
        let ts = Timestamp::from_second(1_706_440_708).unwrap();
        let subject = format!(r#"[1/1] - "{raw}" yEnc (1/1) 100"#);
        let file = File::new("p", ts, subject, ["g"], [seg(1)]).unwrap();
        assert_eq!(file.path().unwrap().is_absolute(), expected);
    }

    #[test]
    fn test_file_ord_matches_file_number_then_subject() {
        let ts = Timestamp::from_second(1_706_440_708).unwrap();
        let f2 = File::new("a", ts, "[2/10] - \"b.mkv\"", ["g"], [seg(1)]).unwrap();
        let f10 = File::new("a", ts, "[10/10] - \"a.mkv\"", ["g"], [seg(1)]).unwrap();
        let unnumbered_a = File::new("a", ts, "\"a.nfo\"", ["g"], [seg(1)]).unwrap();
        let unnumbered_r = File::new("a", ts, "\"release.nfo\"", ["g"], [seg(1)]).unwrap();

        let mut files = [unnumbered_r.clone(), f10.clone(), unnumbered_a.clone(), f2.clone()];
        files.sort();
        assert_eq!(files, [f2, f10, unnumbered_a, unnumbered_r]);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_file_serde_validation_and_cached_fields() {
        let ts = Timestamp::from_second(1_706_440_708).unwrap();
        let file = File::new("poster", ts, "[1/1] - \"movie.mkv\"", ["g"], [seg(1)]).unwrap();

        let json = serde_json::to_string(&file).unwrap();
        assert!(!json.contains("\"cache\""));
        let roundtripped: File = serde_json::from_str(&json).unwrap();
        assert_eq!(roundtripped, file);
        assert_eq!(roundtripped.path().unwrap().name(), "movie.mkv");
        assert_eq!(
            serde_json::to_string(&roundtripped.path().unwrap()).unwrap(),
            r#""movie.mkv""#
        );
        assert_eq!(roundtripped.size(), 100);

        let empty_groups = r#"{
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
        }"#;
        assert!(serde_json::from_str::<File>(empty_groups).is_err());

        let empty_segments = r#"{
            "poster": "poster",
            "posted_at": "2024-01-28T10:38:28Z",
            "subject": "subject",
            "groups": ["alt.binaries.test"],
            "segments": []
        }"#;
        assert!(serde_json::from_str::<File>(empty_segments).is_err());
    }
}
