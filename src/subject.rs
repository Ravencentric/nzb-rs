use std::num::NonZeroUsize;

/// Splits a string once on `delimiter`, trimming whitespace from both results.
///
/// Returns `None` if the delimiter is not present.
fn split_once_trimmed<'a>(s: &'a str, delimiter: &str) -> Option<(&'a str, &'a str)> {
    let (left, right) = s.split_once(delimiter)?;
    Some((left.trim(), right.trim()))
}

/// Splits a string once on the last occurrence of `delimiter`, trimming whitespace from both results.
///
/// Returns `None` if the delimiter is not present.
fn rsplit_once_trimmed<'a>(s: &'a str, delimiter: &str) -> Option<(&'a str, &'a str)> {
    let (left, right) = s.rsplit_once(delimiter)?;
    Some((left.trim(), right.trim()))
}

/// Returns `true` if the string represents a valid unsigned integer.
///
/// Leading and trailing whitespace is ignored.
fn is_number(s: &str) -> bool {
    let s = s.as_bytes().trim_ascii();

    if s.is_empty() {
        return false;
    }

    s.iter().all(u8::is_ascii_digit)
}

/// Returns `true` if the string matches a counter format.
///
/// Accepted forms are `[x/y]` or `(x/y)`, where both values must be numeric.
fn is_counter(s: &str) -> bool {
    let mut chars = s.trim().chars();

    let close = match chars.next() {
        Some('[') => ']',
        Some('(') => ')',
        _ => return false,
    };

    if chars.next_back() != Some(close) {
        return false;
    }

    let interior = chars.as_str();

    if let Some((left, right)) = interior.split_once('/') {
        is_number(left) && is_number(right)
    } else {
        false
    }
}

/// Returns `true` if the string contains at least 30 consecutive hexdigits
///
/// The run must be uninterrupted, any non-hexdigit resets the count.
/// Equivalent to the regex `[a-fA-F0-9]{30}`.
fn has_30_consecutive_hexdigits(s: &str) -> bool {
    let mut run = 0;

    for char in s.as_bytes() {
        if char.is_ascii_hexdigit() {
            run += 1;
            if run >= 30 {
                return true;
            }
        } else {
            run = 0;
        }
    }

    false
}

/// Returns `true` if `c` is a word character (`\w`: alphanumeric or `_`).
fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Returns `true` if the string contains at least two bracketed words
///
/// Each word matches `\[\w+\]` (non-empty alphanumeric or underscore content
/// enclosed in square brackets).
fn has_two_bracketed_words(s: &str) -> bool {
    s.split('[')
        .skip(1)
        .filter_map(|part| part.split_once(']'))
        .filter(|(inside, _)| !inside.is_empty() && inside.chars().all(is_word_char))
        .take(2)
        .count()
        == 2
}

/// Byte offsets of an extracted file path and its components within a subject string.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct PathSpan {
    /// Start byte offset of the full path within `subject`.
    pub(crate) start: usize,
    /// End byte offset of the full path within `subject` (`end > start`).
    pub(crate) end: NonZeroUsize,
    /// Byte index of the final file name component relative to `start`.
    pub(crate) name: usize,
    /// Byte index of the extension (after the `.`) relative to `start`, if any.
    pub(crate) ext: Option<NonZeroUsize>,
}

/// Attempts to extract the byte offsets of the file path and its components within `subject`.
///
/// Returns `None` if no valid file path can be identified (including directory-only
/// strings ending in `/` or `\`, or ending in `.` or `..`).
pub(crate) fn file_path_span(subject: &str) -> Option<PathSpan> {
    let path = file_path(subject)?;
    let name = match find_path_sep(path) {
        Some(sep) => sep + 1,
        None => 0,
    };
    let filename = &path[name..];
    if filename.is_empty() || matches!(filename, "." | "..") {
        return None;
    }

    let start = path.as_ptr().addr() - subject.as_ptr().addr();
    let ext = split_stem_extension(filename)
        .map(|(_, ext)| NonZeroUsize::new(path.len() - ext.len()).expect("extension offset should be non-zero"));
    let end = NonZeroUsize::new(start + path.len()).expect("path end offset should be non-zero");

    debug_assert_eq!(&subject[start..end.get()], path);
    Some(PathSpan { start, end, name, ext })
}

/// Finds the byte index of the last `/` or `\` outside `[...]` and `(...)` groups
/// (so counters like `[04/25]` or `(04/25)` are not mistaken for directory separators).
fn find_path_sep(path: &str) -> Option<usize> {
    let mut square: usize = 0;
    let mut paren: usize = 0;
    let mut last_sep = None;
    for (i, b) in path.bytes().enumerate() {
        match b {
            b'[' => square += 1,
            b']' => square = square.saturating_sub(1),
            b'(' => paren += 1,
            b')' => paren = paren.saturating_sub(1),
            b'/' | b'\\' if square == 0 && paren == 0 => last_sep = Some(i),
            _ => {}
        }
    }
    last_sep
}

/// Attempts to extract a candidate file path (or filename) from the subject.
///
/// This function is based on SABnzbd’s [`subject_name_extractor`],
/// but is not an exact port and intentionally diverges in some cases.
///
/// Notably, it returns `None` when no valid filename is found,
/// whereas SABnzbd’s [`subject_name_extractor`] returns the original subject string.
///
/// [`subject_name_extractor`]: https://github.com/sabnzbd/sabnzbd/blob/b5dda7c52d9055a3557e7f5fc6e76fe86c4c4365/sabnzbd/misc.py#L1642-L1655
fn file_path(subject: &str) -> Option<&str> {
    // The extraction logic is intentionally ordered from most specific to most
    // general to avoid false positives.

    // ---------------------------------------------------------------------
    // Case 1: Filename enclosed in quotes
    // ---------------------------------------------------------------------
    //
    // Based on SABnzbd’s [`RE_SUBJECT_FILENAME_QUOTES`][0], but
    // slightly more relaxed, as used in [`subject_name_extractor`][1].
    //
    // [0]: https://github.com/sabnzbd/sabnzbd/blob/448c034f79eb0c02c34d0da5e546926d7bec0d61/sabnzbd/misc.py#L90
    // [1]: https://github.com/sabnzbd/sabnzbd/blob/448c034f79eb0c02c34d0da5e546926d7bec0d61/sabnzbd/misc.py#L1623-L1628
    if let Some(start) = subject.find('"')
        && let Some(end) = subject.rfind('"')
    {
        let start = start + 1;
        if start < end {
            let s = subject[start..end].trim_matches(|c: char| c.is_whitespace() || c == '"');
            if !s.is_empty() {
                return Some(s);
            }
        }
    }

    // ---------------------------------------------------------------------
    // Case 2: Structured multipart yEnc subject
    // ---------------------------------------------------------------------
    //
    // This matches a common Usenet pattern of:
    //   [part/total] - <filename> yEnc (chunk/total) <digits>
    //
    // Example:
    //   [011/116] - [Foobar] Violet Evergarden - 01.mkv yEnc (1/2401) 1720916370
    //
    // Parsed as:
    // - part: "[011/116]"
    // - filename: "[Foobar] Violet Evergarden - 01.mkv"
    // - chunk: "(1/2401)"
    // - trailing digits: "1720916370"
    if let Some((part, rest)) = split_once_trimmed(subject, "-")
        && is_counter(part)
        && let Some((filename, rest)) = rsplit_once_trimmed(rest, "yEnc")
        && let Some((chunk, digits)) = split_once_trimmed(rest, " ")
        && is_counter(chunk)
        && is_number(digits)
        && !filename.is_empty()
    {
        return Some(filename);
    }

    // ---------------------------------------------------------------------
    // Case 3: Best-effort filename extraction
    // ---------------------------------------------------------------------
    //
    // Matches the same pattern as SABnzbd's [`RE_SUBJECT_BASIC_FILENAME`][0],
    // as used in [`subject_name_extractor`][1]:
    //   \b([\w\-+()' .,]+(?:\[[\w\-/+()' .,]*][\w\-+()' .,]*)*\.[A-Za-z0-9]{2,4})\b
    //
    // [0]: https://github.com/sabnzbd/sabnzbd/blob/448c034f79eb0c02c34d0da5e546926d7bec0d61/sabnzbd/misc.py#L91
    // [1]: https://github.com/sabnzbd/sabnzbd/blob/448c034f79eb0c02c34d0da5e546926d7bec0d61/sabnzbd/misc.py#L1630-L1633
    find_basic_filename(subject)
}

/// Best-effort filename extractor matching SABnzbd's `RE_SUBJECT_BASIC_FILENAME`:
/// `\b([\w\-+()' .,]+(?:\[[\w\-/+()' .,]*][\w\-+()' .,]*)*\.[A-Za-z0-9]{2,4})\b`
fn find_basic_filename(subject: &str) -> Option<&str> {
    let mut best = None;
    let mut remaining = subject;

    // Samples:
    // 1. "[N3wZ]::Show.S01E01.1080p[eztv.re].mkv - yEnc" -> "Show.S01E01.1080p[eztv.re].mkv"
    // 2. "Re: Singer - Album [04/25] - Song.flac (1/1)"  -> "Singer - Album [04/25] - Song.flac"
    // 3. "[1/2] - Bla [Now it's done.exe] - sample.1080p" -> "Now it's done.exe"
    //
    // Scan dots right-to-left so the first valid extension in a span is the rightmost (greedy) one.
    while let Some(dot) = remaining.rfind('.') {
        let before_dot = &subject[..dot];
        let after_dot = &subject[dot + 1..];
        remaining = before_dot;

        // 1: "mkv - yEnc" -> Some("mkv").
        // 2: "flac (1/1)" -> Some("flac").
        // 3: "1080p" rejected (5 chars)
        //    "exe] - sample.1080p" -> Some("exe").
        let Some(ext) = extract_extension_at_start(after_dot) else {
            continue;
        };

        // 1: "[N3wZ]::Show.S01E01.1080p[eztv.re]" -> stops at ':', returns Some(8) ('S').
        // 2: "Re: Singer - Album [04/25] - Song"  -> stops at ':', returns Some(4) ('S').
        // 3: "[1/2] - Bla [Now it's done"         -> stops at '[', returns Some(13) ('N').
        let Some(start) = find_filename_start_from_end(before_dot) else {
            continue;
        };

        // Any dot inside `start..dot` can only give a shorter match at `start` or a match further right,
        // so jump straight to `subject[..start]`.
        // 1: jumps straight to "[N3wZ]::", skipping ".re", ".1080p", and ".S01E01" in one step.
        // 2: jumps to "Re: " (done).
        // 3: jumps to "[1/2] - Bla [" (done).
        best = Some(&subject[start..dot + 1 + ext.len()]);
        remaining = &subject[..start];
    }

    best
}

/// Returns `true` if `s` starts with a word character (`\w`).
fn starts_with_word_char(s: &str) -> bool {
    s.chars().next().is_some_and(is_word_char)
}

/// Returns `true` if `c` is punctuation allowed inside a fallback filename (`[\-+()' .,]`).
fn is_filename_punctuation(c: char) -> bool {
    matches!(c, '-' | '+' | '(' | ')' | '\'' | ' ' | '.' | ',')
}

/// Returns `true` if `c` is allowed inside a `[...]` block in a fallback filename (`[\w\-/+()' .,]`).
fn is_allowed_inside_brackets(c: char) -> bool {
    is_word_char(c) || is_filename_punctuation(c) || c == '/'
}

/// Extracts the leading extension if `after_dot` starts with `[A-Za-z0-9]{2,4}\b`.
fn extract_extension_at_start(after_dot: &str) -> Option<&str> {
    // 1: "mkv - yEnc" -> len = 3.
    // 2: "flac (1/1)" -> len = 4.
    // 3: "1080p" -> len = 5 (rejected)
    //    "exe] - sample.1080p" -> len = 3.
    let len = after_dot.bytes().take_while(u8::is_ascii_alphanumeric).count();
    if !(2..=4).contains(&len) {
        return None;
    }

    // Trailing `\b`: since `ext` ends on a word char, the next char must not be a word char
    // (e.g. "_extra" starts with '_' and is rejected).
    // 1: " - yEnc" starts with ' ' -> ok.
    // 2: " (1/1)" starts with ' ' -> ok.
    // 3: "] - sample.1080p" starts with ']' -> ok.
    let (ext, rest) = after_dot.split_at(len);
    if starts_with_word_char(rest) {
        return None;
    }

    Some(ext)
}

/// Walks backwards from the end of `before_dot` over allowed filename characters (`[\w\-+()' .,]`)
/// and `[...]` blocks (`\[[\w\-/+()' .,]*]`), returning the earliest word-character byte index (`\b`).
fn find_filename_start_from_end(before_dot: &str) -> Option<usize> {
    // 1: "[N3wZ]::Show.S01E01.1080p[eztv.re]"
    // 2: "Re: Singer - Album [04/25] - Song"
    // 3: "[1/2] - Bla [Now it's done"
    let mut prefix = before_dot;
    let mut start = None;

    while let Some((index, ch)) = prefix.char_indices().next_back() {
        let before_char = &prefix[..index];

        if is_word_char(ch) {
            // Word characters are allowed and can start the filename.
            // 1: walks down to 'S' in "Show" (8).
            // 2: "Song" (29), then "Singer" (4).
            // 3: walks down to 'N' in "Now" (13).
            start = Some(index);
            prefix = before_char;
        } else if is_filename_punctuation(ch) {
            // Allowed punctuation can sit inside the filename, but cannot start it.
            // 1: '.'.
            // 2: " - ", ' '.
            // 3: '\'', ' '.
            prefix = before_char;
        } else if ch == ']' {
            // Jump backwards over `[...]` if its contents match `[\w\-/+()' .,]`.
            // 1: "[eztv.re]".
            // 2: "[04/25]" (allows '/').
            let Some(before_bracket) = before_char
                .trim_end_matches(is_allowed_inside_brackets)
                .strip_suffix('[')
            else {
                break;
            };
            prefix = before_bracket;
        } else {
            // Disallowed character: stop here.
            // 1: ':'.
            // 2: ':'.
            // 3: '['.
            break;
        }
    }

    start
}

/// Splits a filename into `(stem, extension)` if it has a valid extension.
///
/// Attempts to filter out common false positives found in P2P and obfuscated
/// file or folder names (where dots are often used without indicating an actual
/// extension).
fn split_stem_extension(name: &str) -> Option<(&str, &str)> {
    let (stem, ext) = name.rsplit_once('.')?;

    // Reject dotfiles (e.g. ".hidden") and path-prefixed dotfiles (e.g. "dir/.hidden", "dir\.hidden").
    if stem.is_empty() || stem.ends_with(['/', '\\']) {
        return None;
    }

    const COMMON_EXTENSION_MAX_LEN: usize = 8;

    if ext.is_empty() || ext.len() > COMMON_EXTENSION_MAX_LEN {
        return None;
    }

    if !ext.as_bytes().iter().all(u8::is_ascii_alphanumeric) {
        return None;
    }

    Some((stem, ext))
}

/// Trims whitespace and strips a single leading dot from an extension query.
pub(crate) fn normalize_ext(ext: &str) -> &str {
    let ext = ext.trim();
    ext.strip_prefix('.').unwrap_or(ext)
}

/// Returns `true` if `file_ext` matches `ext` case-insensitively after trimming
/// whitespace and stripping a single leading dot from `ext`.
pub(crate) fn ext_matches(file_ext: &str, ext: &str) -> bool {
    file_ext.eq_ignore_ascii_case(normalize_ext(ext))
}

/// Returns `true` if `ext` is a recognized RAR-related extension (case-insensitive).
///
/// This is a reimplementation of the `RAR_RE` used in SABnzbd:
/// https://github.com/sabnzbd/sabnzbd/blob/5b3a8fcd3f8586c00c8d38b45f3d4d65d5bd122a/sabnzbd/filesystem.py#L479
///
/// Recognized RAR-related extensions (case-insensitive):
///
///  - rar
///  - r00, r01, r02, ...
///  - s00, s01, s02, ...
///  - t00, t01, t02, ...
///  - u00, u01, u02, ...
///  - v00, v01, v02, ...
pub(crate) fn is_rar_ext(ext: &str) -> bool {
    if ext.eq_ignore_ascii_case("rar") {
        return true;
    }

    // Match multi-part RAR volume extensions ("xNN")
    matches!(
        ext.as_bytes(),
        [
            b'r' | b'R' | b's' | b'S' | b't' | b'T' | b'u' | b'U' | b'v' | b'V', // r, s, t, u, v (case-insensitive)
            b'0'..=b'9',                                                         // digit
            b'0'..=b'9'                                                          // digit
        ]
    )
}

/// Returns `true` if `ext` is `"par2"` (case-insensitive).
pub(crate) fn is_par2_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case("par2")
}

/// Returns `true` if the file stem appears to be obfuscated, `false` otherwise.
///
/// Based on SABnzbd’s [`is_probably_obfuscated`][0]. Unlike the original, this
/// expects only the file stem (basename without extension) and does not handle
/// paths or extensions, so passing anything else will yield incorrect results.
///
/// [0]: <https://github.com/sabnzbd/sabnzbd/blob/d21a1119932896c1f7fea1b804e99c70f05dbd19/sabnzbd/deobfuscate_filenames.py#L103>
pub(crate) fn is_obfuscated(filestem: &str) -> bool {
    // In a lot of cases, we do not care about anything other than ASCII characters.
    // So, we can work on the byte level for minor performance gains.
    let filestem_bytes = filestem.as_bytes();
    let length = filestem_bytes.len();

    // First, the patterns that are certainly obfuscated:

    // /some/thing/abc.xyz.a4c567edbcbf27.BLA is certainly obfuscated
    if filestem_bytes.starts_with(b"abc.xyz") {
        return true;
    }

    // 32-character hex strings, e.g.
    // ...blabla.H.264/b082fa0beaa644d3aa01045d5b8d0b36.mkv is certainly obfuscated
    if length == 32 && filestem_bytes.iter().all(u8::is_ascii_hexdigit) {
        return true;
    }

    // 40+ chars consisting only of hex digits and dots, e.g.
    // 0675e29e9abfd2.f7d069dab0b853283cc1b069a25f82.6547
    if length >= 40 && filestem_bytes.iter().all(|b| b.is_ascii_hexdigit() || *b == b'.') {
        return true;
    }

    // "[BlaBla] something [More] something 5937bc5e32146e.bef89a622e4a23f07b0d3757ad5e8a.a02b264e [Brrr]"
    // So: square brackets plus 30+ hex digits (at least 35 bytes: `[<30 hex>][<1 char>]`)
    if length >= 35 && has_two_bracketed_words(filestem) && has_30_consecutive_hexdigits(filestem) {
        return true;
    }

    // Then, patterns that are not obfuscated but typical, clear names:

    // these are signals for the obfuscation versus non-obfuscation
    let mut decimals: usize = 0;
    let mut upperchars: usize = 0;
    let mut lowerchars: usize = 0;
    let mut spacesdots: usize = 0;

    // Avoid UTF-8 decoding and Unicode case table lookups on the common ASCII fast path.
    if filestem.is_ascii() {
        for &b in filestem_bytes {
            if b.is_ascii_digit() {
                decimals += 1;
            } else if b.is_ascii_uppercase() {
                upperchars += 1;
            } else if b.is_ascii_lowercase() {
                lowerchars += 1;
            } else if matches!(b, b' ' | b'.' | b'_') {
                spacesdots += 1;
            }
        }
    } else {
        for ch in filestem.chars() {
            if ch.is_ascii_digit() {
                decimals += 1;
            } else if ch.is_uppercase() {
                upperchars += 1;
            } else if ch.is_lowercase() {
                lowerchars += 1;
            } else if ch == ' ' || ch == '.' || ch == '_' {
                spacesdots += 1;
            }
        }
    }

    // Example: "Great Distro"
    if upperchars >= 2 && lowerchars >= 2 && spacesdots >= 1 {
        return false;
    }

    // Example: "this is a download"
    if spacesdots >= 3 {
        return false;
    }

    // Example: "Beast 2020"
    if (upperchars + lowerchars >= 4) && decimals >= 4 && spacesdots >= 1 {
        return false;
    }

    // Example: "Catullus", starts with a capital, and most letters are lower case (upper / lower <= 0.25)
    if lowerchars > 2
        && upperchars.saturating_mul(4) <= lowerchars
        && filestem.chars().next().is_some_and(char::is_uppercase)
    {
        return false;
    }
    // Finally: default to obfuscated
    true
}

/// Extracts the file number from a subject, if present.
///
/// This is used to avoid lexicographic sorting errors when numbers are not
/// zero-padded (e.g. `[1/10]`, `[2/10]`, `[10/10]` or `(1/10)`, `(2/10)`, `(10/10)`).
///
/// Not all subjects include such a number. If no valid `[current/total]` or
/// `(current/total)` prefix is found, `None` is returned.
///
/// # Example
/// Input: `"[27/141] - \"index.bdmv\" yEnc (1/1) 280"`
/// Output: `Some((27, 141))`
pub(crate) fn file_number(subject: &str) -> Option<(u32, u32)> {
    let s = subject.trim_start();
    let (rest, close) = if let Some(rest) = s.strip_prefix('[') {
        (rest, ']')
    } else {
        (s.strip_prefix('(')?, ')')
    };
    let (counter, _) = rest.split_once(close)?;
    let (current, total) = counter.split_once('/')?;
    let current = current.trim().parse::<u32>().ok()?;
    let total = total.trim().parse::<u32>().ok()?;
    Some((current, total))
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::LazyLock;

    use proptest::prelude::*;
    use regex::Regex;
    use rstest::rstest;

    use super::*;

    /// SABnzbd's original `RE_SUBJECT_BASIC_FILENAME` regex, kept for testing our implementation against it.
    ///
    /// Source:
    /// <https://github.com/sabnzbd/sabnzbd/blob/448c034f79eb0c02c34d0da5e546926d7bec0d61/sabnzbd/misc.py#L91>
    static SABNZBD_SUBJECT_BASIC_FILENAME: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"\b([\w\-+()' .,]+(?:\[[\w\-/+()' .,]*][\w\-+()' .,]*)*\.[A-Za-z0-9]{2,4})\b").unwrap()
    });

    #[derive(Debug, PartialEq)]
    struct NameParts<'a> {
        filename: Option<&'a str>,
        stem: Option<&'a str>,
        extension: Option<&'a str>,
    }

    #[rstest]
    // These test cases were sourced from:
    // https://github.com/sabnzbd/sabnzbd/blob/33aa4f1199371b1cf262028a0aae53d0766e82b6/tests/test_misc.py#L871-L926
    // with a few additional cases added at the end.
    //
    // ---- SABnzbd-derived test cases START ----
    #[case(
        r#"Great stuff (001/143) - "Filename.txt" yEnc (1/1)"#,
        NameParts {
            filename: Some("Filename.txt"),
            stem: Some("Filename"),
            extension: Some("txt"),
        }
    )]
    #[case(
        r#""910a284f98ebf57f6a531cd96da48838.vol01-03.par2" yEnc (1/3)"#,
        NameParts {
            filename: Some("910a284f98ebf57f6a531cd96da48838.vol01-03.par2"),
            stem: Some("910a284f98ebf57f6a531cd96da48838.vol01-03"),
            extension: Some("par2"),
        }
    )]
    #[case(
        r#"Subject-KrzpfTest [02/30] - ""KrzpfTest.part.nzb"" yEnc"#,
        NameParts {
            filename: Some("KrzpfTest.part.nzb"),
            stem: Some("KrzpfTest.part"),
            extension: Some("nzb"),
        }
    )]
    #[case(
        r#"[PRiVATE]-[WtFnZb]-[Supertje-_S03E11-12_-blabla_+_blabla_WEBDL-480p.mkv]-[4/12] - "" yEnc 9786 (1/1366)"#,
        NameParts {
            filename: Some("Supertje-_S03E11-12_-blabla_+_blabla_WEBDL-480p.mkv"),
            stem: Some("Supertje-_S03E11-12_-blabla_+_blabla_WEBDL-480p"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"[N3wZ] MAlXD245333\\::[PRiVATE]-[WtFnZb]-[Show.S04E04.720p.AMZN.WEBRip.x264-GalaxyTV.mkv]-[1/2] - "" yEnc  293197257 (1/573)"#,
        NameParts {
            filename: Some("Show.S04E04.720p.AMZN.WEBRip.x264-GalaxyTV.mkv"),
            stem: Some("Show.S04E04.720p.AMZN.WEBRip.x264-GalaxyTV"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"reftestnzb bf1664007a71 [1/6] - "20b9152c-57eb-4d02-9586-66e30b8e3ac2" yEnc (1/22) 15728640"#,
        NameParts {
            filename: Some("20b9152c-57eb-4d02-9586-66e30b8e3ac2"),
            stem: Some("20b9152c-57eb-4d02-9586-66e30b8e3ac2"),
            extension: None,
        }
    )]
    #[case(
        r#"Re: REQ Author Child's The Book-Thanks much - Child, Lee - Author - The Book.epub (1/1)"#,
        NameParts {
            filename: Some("REQ Author Child's The Book-Thanks much - Child, Lee - Author - The Book.epub"),
            stem: Some("REQ Author Child's The Book-Thanks much - Child, Lee - Author - The Book"),
            extension: Some("epub"),
        }
    )]
    #[case(
        r#"63258-0[001/101] - "63258-2.0" yEnc (1/250) (1/250)"#,
        NameParts {
            filename: Some("63258-2.0"),
            stem: Some("63258-2"),
            extension: Some("0"),
        }
    )]
    #[case(
        r#"63258-0[001/101] - "63258-2.0toolong" yEnc (1/250) (1/250)"#,
        NameParts {
            filename: Some("63258-2.0toolong"),
            stem: Some("63258-2"),
            extension: Some("0toolong"),
        }
    )]
    #[case(
        r#"Singer - A Album (2005) - [04/25] - 02 Sweetest Somebody (I Know).flac"#,
        NameParts {
            filename: Some("Singer - A Album (2005) - [04/25] - 02 Sweetest Somebody (I Know).flac"),
            stem: Some("Singer - A Album (2005) - [04/25] - 02 Sweetest Somebody (I Know)"),
            extension: Some("flac"),
        }
    )]
    #[case(
        "<>random!>",
        // No valid filename can be extracted from this subject.
        // SABnzbd falls back to returning the original subject string,
        // but our implementation treats that as a failed extraction.
        //
        // Corresponding SABnzbd test:
        // https://github.com/sabnzbd/sabnzbd/blob/33aa4f1199371b1cf262028a0aae53d0766e82b6/tests/test_misc.py#L903
        NameParts {
            filename: None, // Sabnzbd: "<>random!>"
            stem: None,
            extension: None,
        }
    )]
    #[case(
        "nZb]-[Supertje-_S03E11-12_",
        // No valid filename can be extracted from this subject.
        // SABnzbd falls back to returning the original subject string,
        // but our implementation treats that as a failed extraction.
        //
        // Corresponding SABnzbd test:
        // https://github.com/sabnzbd/sabnzbd/blob/33aa4f1199371b1cf262028a0aae53d0766e82b6/tests/test_misc.py#L904
        NameParts {
            filename: None, // Sabnzbd: "nZb]-[Supertje-_S03E11-12_"
            stem: None,
            extension: None,
        }
    )]
    #[case(
        r#"Bla [Now it's done.exe]"#,
        NameParts {
            filename: Some("Now it's done.exe"),
            stem: Some("Now it's done"),
            extension: Some("exe"),
        }
    )]
    #[case(
        r#"Bla [Now it's done.123nonsense]"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case(
        r#"[PRiVATE]-[WtFnZb]-[00000.clpi]-[1/46] - "" yEnc  788 (1/1)"#,
        NameParts {
            filename: Some("00000.clpi"),
            stem: Some("00000"),
            extension: Some("clpi"),
        }
    )]
    #[case(
        r#"[PRiVATE]-[WtFnZb]-[Video_(2001)_AC5.1_-RELEASE_[TAoE].mkv]-[1/23] - "" yEnc 1234567890 (1/23456)"#,
        NameParts {
            filename: Some("Video_(2001)_AC5.1_-RELEASE_[TAoE].mkv"),
            stem: Some("Video_(2001)_AC5.1_-RELEASE_[TAoE]"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"[PRiVATE]-[WtFnZb]-[219]-[1/series.name.s01e01.1080p.web.h264-group.mkv] -  yEnc (1/[PRiVATE] \\c2b510b594\\::686ea969999193.155368eba4965e56a8cd263382e012.f2712fdc::/97bd201cf931/) 1 (1/0)"#,
        NameParts {
            filename: Some("series.name.s01e01.1080p.web.h264-group.mkv"),
            stem: Some("series.name.s01e01.1080p.web.h264-group"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"[PRiVATE]-[WtFnZb]-[/More.Bla.S02E01.1080p.WEB.h264-EDITH[eztv.re].mkv-WtF[nZb]/More.Bla.S02E01.1080p.WEB.h264-EDITH.mkv]-[1/2] - "" yEnc  2990558544 (1/4173)"#,
        NameParts {
            filename: Some("More.Bla.S02E01.1080p.WEB.h264-EDITH[eztv.re].mkv"),
            stem: Some("More.Bla.S02E01.1080p.WEB.h264-EDITH[eztv.re]"),
            extension: Some("mkv"),
        }
    )]
    // ---- SABnzbd-derived test cases END ----
    #[case(
        "[011/116] - [AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv yEnc (1/2401) 1720916370",
        NameParts {
            filename: Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv"),
            stem: Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446]"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        "[010/108] - [SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv yEnc (1/2014) 1443366873",
        NameParts {
            filename: Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv"),
            stem: Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065]"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"[1/8] - "TenPuru - No One Can Live on Loneliness v05 {+ "Book of Earthly Desires" pamphlet} (2021) (Digital) (KG Manga).cbz" yEnc (1/230) 164676947"#,
        NameParts {
            filename: Some(r#"TenPuru - No One Can Live on Loneliness v05 {+ "Book of Earthly Desires" pamphlet} (2021) (Digital) (KG Manga).cbz"#),
            stem: Some(r#"TenPuru - No One Can Live on Loneliness v05 {+ "Book of Earthly Desires" pamphlet} (2021) (Digital) (KG Manga)"#),
            extension: Some("cbz"),
        }
    )]
    #[case(
        r#"[1/10] - "ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG" yEnc (1/1277) 915318101"#,
        NameParts {
            filename: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG"),
            stem: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG"),
            extension: None,
        }
    )]
    #[case(
        r#"[1/10] - "ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG.mkv" yEnc (1/1277) 915318101"#,
        NameParts {
            filename: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG.mkv"),
            stem: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"[27/141] - "index.bdmv" yEnc (1/1) 280"#,
        NameParts {
            filename: Some("index.bdmv"),
            stem: Some("index"),
            extension: Some("bdmv"),
        }
    )]
    #[case(
        "[01/10] - My yEnc Test.mkv yEnc (1/100) 123456",
        NameParts {
            filename: Some("My yEnc Test.mkv"),
            stem: Some("My yEnc Test"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"[1/1] - "foo.mkv/" yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case(
        r#"[1/1] - "foo.mkv/." yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case(
        r#"[1/1] - "foo.mkv\" yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case(
        r#"[1/1] - ".hidden" yEnc (1/1) 100"#,
        NameParts {
            filename: Some(".hidden"),
            stem: Some(".hidden"),
            extension: None,
        }
    )]
    #[case(
        r#"[1/1] - "dir/.hidden" yEnc (1/1) 100"#,
        NameParts {
            filename: Some(".hidden"),
            stem: Some(".hidden"),
            extension: None,
        }
    )]
    #[case(
        r#"[1/1] - "Season 1/movie.mkv" yEnc (1/1) 100"#,
        NameParts {
            filename: Some("movie.mkv"),
            stem: Some("movie"),
            extension: Some("mkv"),
        }
    )]
    #[case(
        r#"[1/1] - "Season 1/[04/25] - Song (1/2).flac" yEnc (1/1) 100"#,
        NameParts {
            filename: Some("[04/25] - Song (1/2).flac"),
            stem: Some("[04/25] - Song (1/2)"),
            extension: Some("flac"),
        }
    )]
    fn test_name_stem_extension_extraction(#[case] subject: &str, #[case] expected: NameParts) {
        let actual = match file_path_span(subject) {
            Some(span) => {
                let path = &subject[span.start..span.end.get()];
                let filename = &path[span.name..];
                let stem = match span.ext {
                    Some(ext) => &path[span.name..ext.get() - 1],
                    None => filename,
                };
                let extension = span.ext.map(|ext| &path[ext.get()..]);
                NameParts {
                    filename: Some(filename),
                    stem: Some(stem),
                    extension,
                }
            }
            None => NameParts {
                filename: None,
                stem: None,
                extension: None,
            },
        };

        assert_eq!(actual, expected);
    }

    #[rstest]
    #[case::ext_too_short("movie.a", None)]
    #[case::ext_min_len("movie.ts", Some("movie.ts"))]
    #[case::ext_max_len("movie.flac", Some("movie.flac"))]
    #[case::ext_too_long("movie.12345", None)]
    #[case::trailing_underscore_breaks_boundary("movie.mkv_extra", None)]
    #[case::trailing_unicode_word_breaks_boundary("movie.mkv\u{00e9}", None)]
    #[case::trailing_bracket_allows_boundary("movie.mkv[tag]", Some("movie.mkv"))]
    #[case::greedy_across_brackets("Show.S01[eztv.re].mkv-WtF", Some("Show.S01[eztv.re].mkv"))]
    #[case::fallback_inside_brackets("Bla [Now it's done.exe]", Some("Now it's done.exe"))]
    #[case::nested_brackets("foo [bar[baz.mkv]]", Some("baz.mkv"))]
    #[case::leftmost_of_two_bracketed("[first.mkv] [second.txt]", Some("first.mkv"))]
    #[case::disallowed_char_in_brackets("a[b:c] d.mkv", Some("d.mkv"))]
    #[case::no_word_before_dot("[foo] .mkv", None)]
    #[case::dot_only(".mkv", None)]
    #[case::non_ascii_filename("\u{00c9}t\u{00e9}.mkv", Some("\u{00c9}t\u{00e9}.mkv"))]
    #[case::doc_example_1(
        "[N3wZ]::Show.S01E01.1080p[eztv.re].mkv - yEnc",
        Some("Show.S01E01.1080p[eztv.re].mkv")
    )]
    #[case::doc_example_2(
        "Re: Singer - Album [04/25] - Song.flac (1/1)",
        Some("Singer - Album [04/25] - Song.flac")
    )]
    #[case::doc_example_3("[1/2] - Bla [Now it's done.exe] - sample.1080p", Some("Now it's done.exe"))]
    fn test_find_basic_filename(#[case] subject: &str, #[case] expected: Option<&str>) {
        let actual = find_basic_filename(subject);
        let regex_match = SABNZBD_SUBJECT_BASIC_FILENAME.find(subject).map(|m| m.as_str());
        assert_eq!(actual, expected);
        assert_eq!(actual, regex_match);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(2_000))]

        #[test]
        fn test_find_basic_filename_matches_sabnzbd_regex(
            // Small representative alphabet so dots, brackets, slashes, and boundaries
            // appear frequently, while avoiding Unicode combining marks (`\p{M}`) that
            // `regex`'s `\w` treats as word characters.
            subject in concat!(
                "[",
                r"aA12",     // representative ASCII letters & digits (`[A-Za-z0-9]`)
                r"_",        // `\w` char that breaks `[A-Za-z0-9]{2,4}\b`
                r".",        // dot separator and allowed filename punctuation
                r"\-+()' ,", // remaining `is_filename_punctuation` chars
                r"/",        // allowed only inside `[...]` blocks
                r"\[\]",     // bracket delimiters (closed, unclosed, nested)
                r"!:\\",     // disallowed chars that stop filename scanning
                r"éÜ",       // multi-byte UTF-8 `\w` chars
                "]{0,48}",
            )
        ) {
            let actual = find_basic_filename(&subject);
            let expected = SABNZBD_SUBJECT_BASIC_FILENAME.find(&subject).map(|m| m.as_str());
            prop_assert_eq!(actual, expected);
        }
    }

    // Test cases copied from SABnzbd’s filename deobfuscation tests.
    // Thanks to the SABnzbd project for these examples.
    //
    // The original tests are split here into two functions
    // (test_sabnzbd_is_obfuscated_true / test_sabnzbd_is_obfuscated_false) for convenience.
    //
    // Source:
    // https://github.com/sabnzbd/sabnzbd/blob/11ba9ae12ade8c8f2abb42d44ea35efdd361fae5/tests/test_deobfuscate_filenames.py#L43
    #[rstest]
    #[case("599c1c9e2bdfb5114044bf25152b7eaa.mkv")]
    #[case("/my/blabla/directory/stuff/599c1c9e2bdfb5114044bf25152b7eaa.mkv")]
    #[case("/my/blabla/directory/A Directory Should Not Count 2020/599c1c9e2bdfb5114044bf25152b7eaa.mkv")]
    #[case("/my/blabla/directory/stuff/afgm.avi")]
    #[case("/my/blabla/directory/stuff/afgm2020.avi")]
    #[case("MUGNjK3zi65TtN.mkv")]
    #[case("T306077.avi")]
    #[case("bar10nmbkkjjdfr.mkv")]
    #[case("4rFF-fdtd480p.bin")]
    #[case("e0nFmxBNTprpbQiVQ44WeEwSrBkLlJ7IgaSj3uzFu455FVYG3q.bin")]
    #[case("e0nFmxBNTprpbQiVQ44WeEwSrBkLlJ7IgaSj3uzFu455FVYG3q")] // no ext
    #[case("greatdistro.iso")]
    #[case("my.download.2020")]
    #[case("abc.xyz.a4c567edbcbf27.BLA")] // by definition
    #[case("abc.xyz.iso")] // lazy brother
    #[case("0675e29e9abfd2.f7d069dab0b853283cc1b069a25f82.6547")]
    #[case("[BlaBla] something [More] something b2.bef89a622e4a23f07b0d3757ad5e8a.a0 [Brrr]")]
    #[case("[0123456789abcdef0123456789abcd][a].mkv")] // exact 35-byte minimum for 30 hex + 2 bracketed words
    #[case("ÜÄÖÉÈ.mkv")] // non-ASCII all-caps
    fn test_sabnzbd_is_obfuscated_true(#[case] filename: &str) {
        let filestem = Path::new(filename).file_stem().and_then(|f| f.to_str()).unwrap();
        assert!(is_obfuscated(filestem));
    }

    #[rstest]
    #[case("/my/blabla/directory/stuff/My Favorite Distro S03E04.iso")]
    #[case("/my/blabla/directory/stuff/Great Distro (2020).iso")]
    #[case("ubuntu.2004.iso")]
    #[case("/my/blabla/directory/stuff/GreatDistro2020.iso")]
    #[case("Catullus.avi")]
    #[case("Der.Mechaniker.HDRip.XviD-SG.avi")]
    #[case("Bonjour.1969.FRENCH.BRRiP.XviD.AC3-HuSh.avi")]
    #[case("Bonjour.1969.avi")]
    #[case("This That S01E11")]
    #[case("This_That_S01E11")]
    #[case("this_that_S01E11")]
    #[case("My.Download.2020")]
    #[case("this_that_there_here.avi")]
    #[case("Lorem Ipsum.avi")]
    #[case("Lorem Ipsum")] // no ext
    #[case("Été_2024_Épisode.mkv")] // non-ASCII clear name
    #[case("Überhaupt.mkv")] // non-ASCII starts with uppercase, mostly lowercase
    fn test_sabnzbd_is_obfuscated_false(#[case] filename: &str) {
        let filestem = Path::new(filename).file_stem().and_then(|f| f.to_str()).unwrap();
        assert!(!is_obfuscated(filestem));
    }

    #[rstest]
    #[case("movie.mkv", "mkv", true)]
    #[case("movie.mkv", ".MKv", true)]
    #[case("movie.mkv", " .mkv ", true)]
    #[case("movie.mkv", "  .MKV\t", true)]
    #[case("movie.mkv", ". mkv", false)]
    #[case("movie.mkv", "..mkv", false)]
    #[case("movie.mkv", "", false)]
    #[case(".hidden", "hidden", false)]
    fn test_has_extension(#[case] name: &str, #[case] ext: &str, #[case] expected: bool) {
        assert_eq!(
            split_stem_extension(name).is_some_and(|(_, file_ext)| ext_matches(file_ext, ext)),
            expected
        );
    }

    #[rstest]
    #[case("a.rar", true)]
    #[case("a.R00", true)]
    #[case("a.s12", true)]
    #[case("a.zip", false)]
    #[case("a.r0", false)]
    #[case(".rar", false)]
    #[case(".r00", false)]
    #[case("dir/.rar", false)]
    #[case("", false)]
    fn test_is_rar(#[case] name: &str, #[case] expected: bool) {
        assert_eq!(
            split_stem_extension(name).is_some_and(|(_, ext)| is_rar_ext(ext)),
            expected
        );
    }

    #[rstest]
    #[case("a.par2", true)]
    #[case("A.PAR2", true)]
    #[case("a.par", false)]
    #[case("par2", false)]
    #[case(".par2", false)]
    #[case("dir/.par2", false)]
    fn test_is_par2(#[case] name: &str, #[case] expected: bool) {
        assert_eq!(
            split_stem_extension(name).is_some_and(|(_, ext)| is_par2_ext(ext)),
            expected
        );
    }

    #[rstest]
    #[case::brackets(r#"[10/141] - "00010.clpi" yEnc (1/1) 1000"#, Some((10, 141)))]
    #[case::parens(r#"(2/10) - "movie.part02.rar" yEnc (1/1) 1000"#, Some((2, 10)))]
    #[case::leading_ws(r#"  [02/10] - "movie.mkv" yEnc (1/1) 1000"#, Some((2, 10)))]
    #[case::inner_ws(r#"( 2 / 10 ) - "movie.mkv""#, Some((2, 10)))]
    #[case::mismatched(r#"[2/10) - "movie.mkv""#, None)]
    #[case::non_numeric(r#"[a/b] - "movie.mkv""#, None)]
    #[case::no_prefix(r#""00010.clpi" yEnc (1/1) 1000"#, None)]
    #[case::trailing_counter("Here's your file!  abc-mr2a.r01 (1/2)", None)]
    fn test_file_number(#[case] subject: &str, #[case] expected: Option<(u32, u32)>) {
        assert_eq!(file_number(subject), expected);
    }

    #[test]
    fn test_sort_key_from_subject() {
        let control = vec![
            r#"[1/141] - "00001.clpi" yEnc (1/1) 24248"#,
            r#"[2/141] - "00002.clpi" yEnc (1/1) 860"#,
            r#"[3/141] - "00003.clpi" yEnc (1/1) 480"#,
            r#"[4/141] - "00004.clpi" yEnc (1/1) 1136"#,
            r#"[5/141] - "00005.clpi" yEnc (1/1) 480"#,
            r#"[6/141] - "00006.clpi" yEnc (1/1) 480"#,
            r#"[7/141] - "00007.clpi" yEnc (1/1) 712"#,
            r#"[8/141] - "00008.clpi" yEnc (1/1) 392"#,
            r#"[9/141] - "00009.clpi" yEnc (1/1) 1016"#,
            r#"[10/141] - "00010.clpi" yEnc (1/1) 1000"#,
            r#"[11/141] - "00011.clpi" yEnc (1/1) 296"#,
            r#"[12/141] - "00012.clpi" yEnc (1/1) 296"#,
            r#"[13/141] - "00013.clpi" yEnc (1/1) 332"#,
            r#"[14/141] - "00014.clpi" yEnc (1/1) 332"#,
            r#"[15/141] - "MovieObject.bdmv" yEnc (1/1) 39430"#,
            r#"[16/141] - "00001.mpls" yEnc (1/1) 708"#,
            r#"[17/141] - "00002.mpls" yEnc (1/1) 188"#,
            r#"[18/141] - "00003.mpls" yEnc (1/1) 188"#,
            r#"[19/141] - "00004.mpls" yEnc (1/1) 188"#,
            r#"[20/141] - "00005.mpls" yEnc (1/1) 188"#,
            r#"[21/141] - "00006.mpls" yEnc (1/1) 188"#,
            r#"[22/141] - "00007.mpls" yEnc (1/1) 188"#,
            r#"[23/141] - "00008.mpls" yEnc (1/1) 174"#,
            r#"[24/141] - "00009.mpls" yEnc (1/1) 13046"#,
            r#"[25/141] - "00010.mpls" yEnc (1/1) 158"#,
            r#"[26/141] - "00011.mpls" yEnc (1/1) 158"#,
            r#"[27/141] - "index.bdmv" yEnc (1/1) 280"#,
            r#"[28/141] - "00001.clpi" yEnc (1/1) 24248"#,
            r#"[29/141] - "00002.clpi" yEnc (1/1) 860"#,
            r#"[30/141] - "00003.clpi" yEnc (1/1) 480"#,
            r#"[31/141] - "00004.clpi" yEnc (1/1) 1136"#,
            r#"[32/141] - "00005.clpi" yEnc (1/1) 480"#,
            r#"[33/141] - "00006.clpi" yEnc (1/1) 480"#,
            r#"[34/141] - "00007.clpi" yEnc (1/1) 712"#,
            r#"[35/141] - "00008.clpi" yEnc (1/1) 392"#,
            r#"[36/141] - "00009.clpi" yEnc (1/1) 1016"#,
            r#"[37/141] - "00010.clpi" yEnc (1/1) 1000"#,
            r#"[38/141] - "00011.clpi" yEnc (1/1) 296"#,
            r#"[39/141] - "00012.clpi" yEnc (1/1) 296"#,
            r#"[40/141] - "00013.clpi" yEnc (1/1) 332"#,
            r#"[41/141] - "00014.clpi" yEnc (1/1) 332"#,
            r#"[42/141] - "bdmt_jpn.xml" yEnc (1/1) 446"#,
            r#"[43/141] - "fafner_BTL_L_xmb.jpg" yEnc (1/1) 267785"#,
            r#"[44/141] - "fafner_BTL_S_xmb.jpg" yEnc (1/1) 137371"#,
            r#"[45/141] - "MovieObject.bdmv" yEnc (1/1) 39430"#,
            r#"[46/141] - "00001.mpls" yEnc (1/1) 708"#,
            r#"[47/141] - "00002.mpls" yEnc (1/1) 188"#,
            r#"[48/141] - "00003.mpls" yEnc (1/1) 188"#,
            r#"[49/141] - "00004.mpls" yEnc (1/1) 188"#,
            r#"[50/141] - "00005.mpls" yEnc (1/1) 188"#,
            r#"[51/141] - "00006.mpls" yEnc (1/1) 188"#,
            r#"[52/141] - "00007.mpls" yEnc (1/1) 188"#,
            r#"[53/141] - "00008.mpls" yEnc (1/1) 174"#,
            r#"[54/141] - "00009.mpls" yEnc (1/1) 13046"#,
            r#"[55/141] - "00010.mpls" yEnc (1/1) 158"#,
            r#"[56/141] - "00011.mpls" yEnc (1/1) 158"#,
            r#"[57/141] - "00001.m2ts" yEnc (1/23594) 16911587328"#,
            r#"[58/141] - "00002.m2ts" yEnc (1/378) 270790656"#,
            r#"[59/141] - "00003.m2ts" yEnc (1/99) 70281216"#,
            r#"[60/141] - "00004.m2ts" yEnc (1/649) 464873472"#,
            r#"[61/141] - "00005.m2ts" yEnc (1/101) 71995392"#,
            r#"[62/141] - "00006.m2ts" yEnc (1/101) 71995392"#,
            r#"[63/141] - "00007.m2ts" yEnc (1/240) 171515904"#,
            r#"[64/141] - "00008.m2ts" yEnc (1/11) 7606272"#,
            r#"[65/141] - "00009.m2ts" yEnc (1/308) 220569600"#,
            r#"[66/141] - "00010.m2ts" yEnc (1/281) 201308160"#,
            r#"[67/141] - "00011.m2ts" yEnc (1/13) 8742912"#,
            r#"[68/141] - "00012.m2ts" yEnc (1/3) 2033664"#,
            r#"[69/141] - "00013.m2ts" yEnc (1/2) 1062912"#,
            r#"[70/141] - "00014.m2ts" yEnc (1/1) 110592"#,
            r#"[71/141] - "index.bdmv" yEnc (1/1) 280"#,
        ];

        let mut shuffled = control.clone();
        let mut state: u64 = 0x5eed_cafe_beef_1234;
        for i in (1..shuffled.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let j = (state as usize) % (i + 1);
            shuffled.swap(i, j);
        }

        let mut sorted_by = shuffled.clone();
        let mut sorted_by_key = shuffled.clone();
        sorted_by.sort_by(|a, b| file_number(a).cmp(&file_number(b)).then_with(|| a.cmp(b)));
        sorted_by_key.sort_by_key(|s| file_number(s));

        assert_ne!(shuffled, control);
        assert_eq!(sorted_by, control);
        assert_eq!(sorted_by_key, control);
        assert_eq!(sorted_by, sorted_by_key);
    }
}
