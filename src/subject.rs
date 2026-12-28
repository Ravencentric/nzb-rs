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
    //   [part/total] - <filename> yEnc (chunk/total) [<digits>]
    //
    // Examples:
    //   [011/116] - [Foobar] Violet Evergarden - 01.mkv yEnc (1/2401) 1720916370
    //   [011/116] - [Foobar] Violet Evergarden - 01.mkv yEnc (1/2401)
    //
    // Parsed as:
    // - part: "[011/116]"
    // - filename: "[Foobar] Violet Evergarden - 01.mkv"
    // - chunk: "(1/2401)"
    // - optional trailing digits: "1720916370"
    if let Some((part, rest)) = split_once_trimmed(subject, "-")
        && is_counter(part)
        && let Some((filename, rest)) = rsplit_once_trimmed(rest, "yEnc")
        && (is_counter(rest)
            || split_once_trimmed(rest, " ").is_some_and(|(chunk, digits)| is_counter(chunk) && is_number(digits)))
        && !filename.is_empty()
        && filename.bytes().any(|b| b != b'"')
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
    const COMMON_EXTENSION_MAX_LEN: usize = 8;

    let (stem, ext) = name.rsplit_once('.')?;

    // Reject dotfiles (e.g. ".hidden") and path-prefixed dotfiles (e.g. "dir/.hidden", "dir\.hidden").
    if stem.is_empty() || stem.ends_with(['/', '\\']) {
        return None;
    }

    if ext.is_empty() || ext.len() > COMMON_EXTENSION_MAX_LEN {
        return None;
    }

    if !ext.as_bytes().iter().all(u8::is_ascii_alphanumeric) {
        return None;
    }

    Some((stem, ext))
}

/// Trims whitespace and strips a single leading dot from an extension query.
#[inline]
pub(crate) fn normalize_ext(ext: &str) -> &str {
    let ext = ext.trim();
    ext.strip_prefix('.').unwrap_or(ext)
}

/// Returns `true` if `file_ext` matches `ext` case-insensitively after trimming
/// whitespace and stripping a single leading dot from `ext`.
#[inline]
pub(crate) fn ext_matches(file_ext: &str, ext: &str) -> bool {
    file_ext.eq_ignore_ascii_case(normalize_ext(ext))
}

/// Returns `true` if `ext` is a recognized RAR-related extension (case-insensitive).
///
/// This is a reimplementation of the `RAR_RE` used in SABnzbd:
/// <https://github.com/sabnzbd/sabnzbd/blob/5b3a8fcd3f8586c00c8d38b45f3d4d65d5bd122a/sabnzbd/filesystem.py#L479>
///
/// Recognized RAR-related extensions (case-insensitive):
///
///  - rar
///  - r00, r01, r02, ...
///  - s00, s01, s02, ...
///  - t00, t01, t02, ...
///  - u00, u01, u02, ...
///  - v00, v01, v02, ...
#[inline]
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
#[inline]
pub(crate) fn is_par2_ext(ext: &str) -> bool {
    ext.eq_ignore_ascii_case("par2")
}

/// Returns `true` if `(stem, ext)` matches a standard Blu-ray (`BDMV`) or DVD (`VIDEO_TS`)
/// disc filename whose fixed naming convention would otherwise trip the obfuscation heuristic.
fn is_standard_disc_file(stem: &str, ext: &str) -> bool {
    // Blu-ray BDMV: 5-digit stream/clip/playlist files (`00000.m2ts`, `00000.ssif`,
    // `00000.clpi`, `00000.mpls`) and top-level `index.bdmv` / `MovieObject.bdmv`.
    if ext.eq_ignore_ascii_case("m2ts")
        || ext.eq_ignore_ascii_case("ssif")
        || ext.eq_ignore_ascii_case("clpi")
        || ext.eq_ignore_ascii_case("mpls")
    {
        return stem.len() == 5 && stem.bytes().all(|b| b.is_ascii_digit());
    }
    if ext.eq_ignore_ascii_case("bdmv") {
        return stem.eq_ignore_ascii_case("index") || stem.eq_ignore_ascii_case("MovieObject");
    }

    // DVD VIDEO_TS: `VIDEO_TS.{IFO,BUP,VOB}` and `VTS_XX_Y.{IFO,BUP,VOB}`.
    if ext.eq_ignore_ascii_case("vob") || ext.eq_ignore_ascii_case("ifo") || ext.eq_ignore_ascii_case("bup") {
        return stem.eq_ignore_ascii_case("VIDEO_TS")
            || matches!(
                stem.as_bytes(),
                [
                    b'V' | b'v',
                    b'T' | b't',
                    b'S' | b's',
                    b'_',
                    b'0'..=b'9',
                    b'0'..=b'9',
                    b'_',
                    b'0'..=b'9',
                ]
            );
    }

    false
}

/// Matches `vol<digits>+<digits>` or `vol<digits>-<digits>` (case-insensitive).
fn is_par2_vol_suffix(s: &str) -> bool {
    let bytes = s.as_bytes();
    if bytes.len() < 6 || !bytes[..3].eq_ignore_ascii_case(b"vol") {
        return false;
    }
    let rest = &bytes[3..];
    let Some(sep) = rest.iter().position(|&b| b == b'+' || b == b'-') else {
        return false;
    };
    let (left, right) = (&rest[..sep], &rest[sep + 1..]);
    !left.is_empty() && !right.is_empty() && left.iter().all(u8::is_ascii_digit) && right.iter().all(u8::is_ascii_digit)
}

/// Strips known multi-part or compound archive/recovery suffixes from `stem`
/// before running the obfuscation heuristic (for example,
/// `599c1c9e2bdfb5114044bf25152b7eaa.part01` with extension `rar` becomes
/// `599c1c9e2bdfb5114044bf25152b7eaa`).
fn strip_compound_suffix<'a>(stem: &'a str, ext: &str) -> &'a str {
    debug_assert!(!ext.is_empty());

    // `<base>.part01.rar`
    if ext.eq_ignore_ascii_case("rar") {
        if let Some((base, suffix)) = stem.rsplit_once('.')
            && !base.is_empty()
            && suffix.len() > 4
            && suffix.as_bytes()[..4].eq_ignore_ascii_case(b"part")
            && suffix.as_bytes()[4..].iter().all(u8::is_ascii_digit)
        {
            return base;
        }
    } else if ext.eq_ignore_ascii_case("par2") {
        // `<base>.vol01+02.par2` / `<base>.vol01-03.par2`
        if let Some((base, suffix)) = stem.rsplit_once('.')
            && !base.is_empty()
            && is_par2_vol_suffix(suffix)
        {
            return base;
        }
    } else if ext.bytes().all(|b| b.is_ascii_digit()) {
        // `<base>.7z.001`, `<base>.zip.001`, `<base>.rar.001`, `<base>.tar.001`
        if let Some((base, suffix)) = stem.rsplit_once('.')
            && !base.is_empty()
            && (suffix.eq_ignore_ascii_case("7z")
                || suffix.eq_ignore_ascii_case("zip")
                || suffix.eq_ignore_ascii_case("rar")
                || suffix.eq_ignore_ascii_case("tar"))
        {
            return base;
        }
    } else if ext.eq_ignore_ascii_case("gz")
        || ext.eq_ignore_ascii_case("bz2")
        || ext.eq_ignore_ascii_case("xz")
        || ext.eq_ignore_ascii_case("zst")
    {
        // `<base>.tar.gz`, `<base>.tar.bz2`, `<base>.tar.xz`, `<base>.tar.zst`
        if let Some((base, suffix)) = stem.rsplit_once('.')
            && !base.is_empty()
            && suffix.eq_ignore_ascii_case("tar")
        {
            return base;
        }
    }

    stem
}

/// Returns `true` if the file stem (and optional extension) appears to be obfuscated,
/// `false` otherwise.
///
/// Based on SABnzbd’s [`is_probably_obfuscated`][0], with an allowlist for standard
/// Blu-ray (`BDMV`) and DVD (`VIDEO_TS`) disc filenames (such as `00000.m2ts` and
/// `VTS_01_1.VOB`) and stripping of compound multi-part suffixes (such as `.part01.rar`,
/// `.vol01+02.par2`, and `.7z.001`). Unlike the original, this expects only the file stem
/// (basename without extension) and optional extension, and does not handle full paths.
///
/// [0]: <https://github.com/sabnzbd/sabnzbd/blob/d21a1119932896c1f7fea1b804e99c70f05dbd19/sabnzbd/deobfuscate_filenames.py#L103>
pub(crate) fn is_obfuscated(mut filestem: &str, ext: Option<&str>) -> bool {
    if let Some(ext) = ext.filter(|e| !e.is_empty()) {
        if is_standard_disc_file(filestem, ext) {
            return false;
        }
        filestem = strip_compound_suffix(filestem, ext);
    }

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
    #[case::quoted_basic(
        r#"Great stuff (001/143) - "Filename.txt" yEnc (1/1)"#,
        NameParts {
            filename: Some("Filename.txt"),
            stem: Some("Filename"),
            extension: Some("txt"),
        }
    )]
    #[case::quoted_par2_volume(
        r#""910a284f98ebf57f6a531cd96da48838.vol01-03.par2" yEnc (1/3)"#,
        NameParts {
            filename: Some("910a284f98ebf57f6a531cd96da48838.vol01-03.par2"),
            stem: Some("910a284f98ebf57f6a531cd96da48838.vol01-03"),
            extension: Some("par2"),
        }
    )]
    #[case::double_quoted(
        r#"Subject-KrzpfTest [02/30] - ""KrzpfTest.part.nzb"" yEnc"#,
        NameParts {
            filename: Some("KrzpfTest.part.nzb"),
            stem: Some("KrzpfTest.part"),
            extension: Some("nzb"),
        }
    )]
    #[case::bracketed_with_empty_quotes(
        r#"[PRiVATE]-[WtFnZb]-[Supertje-_S03E11-12_-blabla_+_blabla_WEBDL-480p.mkv]-[4/12] - "" yEnc 9786 (1/1366)"#,
        NameParts {
            filename: Some("Supertje-_S03E11-12_-blabla_+_blabla_WEBDL-480p.mkv"),
            stem: Some("Supertje-_S03E11-12_-blabla_+_blabla_WEBDL-480p"),
            extension: Some("mkv"),
        }
    )]
    #[case::bracketed_with_prefix_and_empty_quotes(
        r#"[N3wZ] MAlXD245333\\::[PRiVATE]-[WtFnZb]-[Show.S04E04.720p.AMZN.WEBRip.x264-GalaxyTV.mkv]-[1/2] - "" yEnc  293197257 (1/573)"#,
        NameParts {
            filename: Some("Show.S04E04.720p.AMZN.WEBRip.x264-GalaxyTV.mkv"),
            stem: Some("Show.S04E04.720p.AMZN.WEBRip.x264-GalaxyTV"),
            extension: Some("mkv"),
        }
    )]
    #[case::quoted_uuid_without_extension(
        r#"reftestnzb bf1664007a71 [1/6] - "20b9152c-57eb-4d02-9586-66e30b8e3ac2" yEnc (1/22) 15728640"#,
        NameParts {
            filename: Some("20b9152c-57eb-4d02-9586-66e30b8e3ac2"),
            stem: Some("20b9152c-57eb-4d02-9586-66e30b8e3ac2"),
            extension: None,
        }
    )]
    #[case::unquoted_re_prefix_with_apostrophe(
        r#"Re: REQ Author Child's The Book-Thanks much - Child, Lee - Author - The Book.epub (1/1)"#,
        NameParts {
            filename: Some("REQ Author Child's The Book-Thanks much - Child, Lee - Author - The Book.epub"),
            stem: Some("REQ Author Child's The Book-Thanks much - Child, Lee - Author - The Book"),
            extension: Some("epub"),
        }
    )]
    #[case::quoted_single_char_extension(
        r#"63258-0[001/101] - "63258-2.0" yEnc (1/250) (1/250)"#,
        NameParts {
            filename: Some("63258-2.0"),
            stem: Some("63258-2"),
            extension: Some("0"),
        }
    )]
    #[case::quoted_long_extension(
        r#"63258-0[001/101] - "63258-2.0toolong" yEnc (1/250) (1/250)"#,
        NameParts {
            filename: Some("63258-2.0toolong"),
            stem: Some("63258-2"),
            extension: Some("0toolong"),
        }
    )]
    #[case::unquoted_music_track_with_bracketed_counter(
        r#"Singer - A Album (2005) - [04/25] - 02 Sweetest Somebody (I Know).flac"#,
        NameParts {
            filename: Some("Singer - A Album (2005) - [04/25] - 02 Sweetest Somebody (I Know).flac"),
            stem: Some("Singer - A Album (2005) - [04/25] - 02 Sweetest Somebody (I Know)"),
            extension: Some("flac"),
        }
    )]
    #[case::invalid_symbols_only(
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
    #[case::invalid_unmatched_brackets_no_extension(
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
    #[case::bracketed_unquoted_with_apostrophe(
        r#"Bla [Now it's done.exe]"#,
        NameParts {
            filename: Some("Now it's done.exe"),
            stem: Some("Now it's done"),
            extension: Some("exe"),
        }
    )]
    #[case::bracketed_unquoted_invalid_extension(
        r#"Bla [Now it's done.123nonsense]"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::bracketed_four_char_extension(
        r#"[PRiVATE]-[WtFnZb]-[00000.clpi]-[1/46] - "" yEnc  788 (1/1)"#,
        NameParts {
            filename: Some("00000.clpi"),
            stem: Some("00000"),
            extension: Some("clpi"),
        }
    )]
    #[case::bracketed_with_nested_brackets(
        r#"[PRiVATE]-[WtFnZb]-[Video_(2001)_AC5.1_-RELEASE_[TAoE].mkv]-[1/23] - "" yEnc 1234567890 (1/23456)"#,
        NameParts {
            filename: Some("Video_(2001)_AC5.1_-RELEASE_[TAoE].mkv"),
            stem: Some("Video_(2001)_AC5.1_-RELEASE_[TAoE]"),
            extension: Some("mkv"),
        }
    )]
    #[case::bracketed_slash_prefix(
        r#"[PRiVATE]-[WtFnZb]-[219]-[1/series.name.s01e01.1080p.web.h264-group.mkv] -  yEnc (1/[PRiVATE] \\c2b510b594\\::686ea969999193.155368eba4965e56a8cd263382e012.f2712fdc::/97bd201cf931/) 1 (1/0)"#,
        NameParts {
            filename: Some("series.name.s01e01.1080p.web.h264-group.mkv"),
            stem: Some("series.name.s01e01.1080p.web.h264-group"),
            extension: Some("mkv"),
        }
    )]
    #[case::bracketed_duplicate_with_suffix_tag(
        r#"[PRiVATE]-[WtFnZb]-[/More.Bla.S02E01.1080p.WEB.h264-EDITH[eztv.re].mkv-WtF[nZb]/More.Bla.S02E01.1080p.WEB.h264-EDITH.mkv]-[1/2] - "" yEnc  2990558544 (1/4173)"#,
        NameParts {
            filename: Some("More.Bla.S02E01.1080p.WEB.h264-EDITH[eztv.re].mkv"),
            stem: Some("More.Bla.S02E01.1080p.WEB.h264-EDITH[eztv.re]"),
            extension: Some("mkv"),
        }
    )]
    // ---- SABnzbd-derived test cases END ----
    #[case::unquoted_yenc_unbalanced_bracket(
        "[011/116] - [AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv yEnc (1/2401) 1720916370",
        NameParts {
            filename: Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv"),
            stem: Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446]"),
            extension: Some("mkv"),
        }
    )]
    #[case::unquoted_yenc_anime_release(
        "[010/108] - [SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv yEnc (1/2014) 1443366873",
        NameParts {
            filename: Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv"),
            stem: Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065]"),
            extension: Some("mkv"),
        }
    )]
    #[case::unquoted_yenc_anime_release_no_size(
        "[010/108] - [SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv yEnc (1/2014)",
        NameParts {
            filename: Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv"),
            stem: Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065]"),
            extension: Some("mkv"),
        }
    )]
    #[case::unquoted_yenc_unbalanced_bracket_no_size(
        "[011/116] - [AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv yEnc (1/2401)",
        NameParts {
            filename: Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv"),
            stem: Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446]"),
            extension: Some("mkv"),
        }
    )]
    #[case::unquoted_yenc_uuid_no_size(
        "[1/6] - 20b9152c-57eb-4d02-9586-66e30b8e3ac2 yEnc (1/22)",
        NameParts {
            filename: Some("20b9152c-57eb-4d02-9586-66e30b8e3ac2"),
            stem: Some("20b9152c-57eb-4d02-9586-66e30b8e3ac2"),
            extension: None,
        }
    )]
    #[case::unquoted_yenc_empty_quotes_only(
        r#"[1/10] - "" yEnc (1/1)"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::unquoted_yenc_empty_quotes_with_size(
        r#"[1/10] - "" yEnc (1/1) 12345"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::unquoted_yenc_invalid_trailing_text(
        "[1/6] - 20b9152c-57eb-4d02-9586-66e30b8e3ac2 yEnc (1/22) notanumber",
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::quoted_with_embedded_quotes(
        r#"[1/8] - "TenPuru - No One Can Live on Loneliness v05 {+ "Book of Earthly Desires" pamphlet} (2021) (Digital) (KG Manga).cbz" yEnc (1/230) 164676947"#,
        NameParts {
            filename: Some(r#"TenPuru - No One Can Live on Loneliness v05 {+ "Book of Earthly Desires" pamphlet} (2021) (Digital) (KG Manga).cbz"#),
            stem: Some(r#"TenPuru - No One Can Live on Loneliness v05 {+ "Book of Earthly Desires" pamphlet} (2021) (Digital) (KG Manga)"#),
            extension: Some("cbz"),
        }
    )]
    #[case::quoted_dots_without_extension(
        r#"[1/10] - "ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG" yEnc (1/1277) 915318101"#,
        NameParts {
            filename: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG"),
            stem: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG"),
            extension: None,
        }
    )]
    #[case::quoted_dots_with_extension(
        r#"[1/10] - "ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG.mkv" yEnc (1/1277) 915318101"#,
        NameParts {
            filename: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG.mkv"),
            stem: Some("ONE.PIECE.S01E1109.1080p.NF.WEB-DL.AAC2.0.H.264-VARYG"),
            extension: Some("mkv"),
        }
    )]
    #[case::quoted_bdmv_index(
        r#"[27/141] - "index.bdmv" yEnc (1/1) 280"#,
        NameParts {
            filename: Some("index.bdmv"),
            stem: Some("index"),
            extension: Some("bdmv"),
        }
    )]
    #[case::unquoted_yenc_in_filename(
        "[01/10] - My yEnc Test.mkv yEnc (1/100) 123456",
        NameParts {
            filename: Some("My yEnc Test.mkv"),
            stem: Some("My yEnc Test"),
            extension: Some("mkv"),
        }
    )]
    #[case::trailing_forward_slash(
        r#"[1/1] - "foo.mkv/" yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::trailing_dot_segment(
        r#"[1/1] - "foo.mkv/." yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::trailing_backslash(
        r#"[1/1] - "foo.mkv\" yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::dotfile(
        r#"[1/1] - ".hidden" yEnc (1/1) 100"#,
        NameParts {
            filename: Some(".hidden"),
            stem: Some(".hidden"),
            extension: None,
        }
    )]
    #[case::dotfile_in_subdirectory(
        r#"[1/1] - "dir/.hidden" yEnc (1/1) 100"#,
        NameParts {
            filename: Some(".hidden"),
            stem: Some(".hidden"),
            extension: None,
        }
    )]
    #[case::quoted_subdirectory_path(
        r#"[1/1] - "Season 1/movie.mkv" yEnc (1/1) 100"#,
        NameParts {
            filename: Some("movie.mkv"),
            stem: Some("movie"),
            extension: Some("mkv"),
        }
    )]
    #[case::quoted_subdirectory_with_slashes_in_brackets(
        r#"[1/1] - "Season 1/[04/25] - Song (1/2).flac" yEnc (1/1) 100"#,
        NameParts {
            filename: Some("[04/25] - Song (1/2).flac"),
            stem: Some("[04/25] - Song (1/2)"),
            extension: Some("flac"),
        }
    )]
    #[case::dot_only_filename(
        r#"[1/1] - "." yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::parent_dir_only(
        r#"[1/1] - ".." yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::trailing_parent_dir_unix(
        r#"[1/1] - "dir/.." yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    #[case::trailing_parent_dir_windows(
        r#"[1/1] - "dir\.." yEnc (1/1) 100"#,
        NameParts {
            filename: None,
            stem: None,
            extension: None,
        }
    )]
    fn test_name_stem_extension_extraction(#[case] subject: &str, #[case] expected: NameParts<'_>) {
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

    struct BasicFilenameCase {
        subject: &'static str,
        expected: Option<&'static str>,
    }

    #[rstest]
    #[case::ext_too_short(BasicFilenameCase {
        subject: "movie.a",
        expected: None,
    })]
    #[case::ext_min_len(BasicFilenameCase {
        subject: "movie.ts",
        expected: Some("movie.ts"),
    })]
    #[case::ext_max_len(BasicFilenameCase {
        subject: "movie.flac",
        expected: Some("movie.flac"),
    })]
    #[case::ext_too_long(BasicFilenameCase {
        subject: "movie.12345",
        expected: None,
    })]
    #[case::trailing_underscore_breaks_boundary(BasicFilenameCase {
        subject: "movie.mkv_extra",
        expected: None,
    })]
    #[case::trailing_unicode_word_breaks_boundary(BasicFilenameCase {
        subject: "movie.mkv\u{00e9}",
        expected: None,
    })]
    #[case::trailing_bracket_allows_boundary(BasicFilenameCase {
        subject: "movie.mkv[tag]",
        expected: Some("movie.mkv"),
    })]
    #[case::greedy_across_brackets(BasicFilenameCase {
        subject: "Show.S01[eztv.re].mkv-WtF",
        expected: Some("Show.S01[eztv.re].mkv"),
    })]
    #[case::fallback_inside_brackets(BasicFilenameCase {
        subject: "Bla [Now it's done.exe]",
        expected: Some("Now it's done.exe"),
    })]
    #[case::nested_brackets(BasicFilenameCase {
        subject: "foo [bar[baz.mkv]]",
        expected: Some("baz.mkv"),
    })]
    #[case::leftmost_of_two_bracketed(BasicFilenameCase {
        subject: "[first.mkv] [second.txt]",
        expected: Some("first.mkv"),
    })]
    #[case::disallowed_char_in_brackets(BasicFilenameCase {
        subject: "a[b:c] d.mkv",
        expected: Some("d.mkv"),
    })]
    #[case::no_word_before_dot(BasicFilenameCase {
        subject: "[foo] .mkv",
        expected: None,
    })]
    #[case::dot_only(BasicFilenameCase {
        subject: ".mkv",
        expected: None,
    })]
    #[case::non_ascii_filename(BasicFilenameCase {
        subject: "\u{00c9}t\u{00e9}.mkv",
        expected: Some("\u{00c9}t\u{00e9}.mkv"),
    })]
    #[case::doc_example_1(BasicFilenameCase {
        subject: "[N3wZ]::Show.S01E01.1080p[eztv.re].mkv - yEnc",
        expected: Some("Show.S01E01.1080p[eztv.re].mkv"),
    })]
    #[case::doc_example_2(BasicFilenameCase {
        subject: "Re: Singer - Album [04/25] - Song.flac (1/1)",
        expected: Some("Singer - Album [04/25] - Song.flac"),
    })]
    #[case::doc_example_3(BasicFilenameCase {
        subject: "[1/2] - Bla [Now it's done.exe] - sample.1080p",
        expected: Some("Now it's done.exe"),
    })]
    fn test_find_basic_filename(#[case] case: BasicFilenameCase) {
        let actual = find_basic_filename(case.subject);
        let regex_match = SABNZBD_SUBJECT_BASIC_FILENAME.find(case.subject).map(|m| m.as_str());
        assert_eq!(actual, case.expected);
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
    #[case::hex_32("599c1c9e2bdfb5114044bf25152b7eaa.mkv")]
    #[case::hex_32_in_dir("/my/blabla/directory/stuff/599c1c9e2bdfb5114044bf25152b7eaa.mkv")]
    #[case::hex_32_in_readable_dir(
        "/my/blabla/directory/A Directory Should Not Count 2020/599c1c9e2bdfb5114044bf25152b7eaa.mkv"
    )]
    #[case::lowercase_short("/my/blabla/directory/stuff/afgm.avi")]
    #[case::lowercase_with_year("/my/blabla/directory/stuff/afgm2020.avi")]
    #[case::mixed_case_random("MUGNjK3zi65TtN.mkv")]
    #[case::single_upper_digits("T306077.avi")]
    #[case::lowercase_alnum_random("bar10nmbkkjjdfr.mkv")]
    #[case::random_with_hyphen("4rFF-fdtd480p.bin")]
    #[case::long_mixed_alnum("e0nFmxBNTprpbQiVQ44WeEwSrBkLlJ7IgaSj3uzFu455FVYG3q.bin")]
    #[case::long_mixed_alnum_no_ext("e0nFmxBNTprpbQiVQ44WeEwSrBkLlJ7IgaSj3uzFu455FVYG3q")]
    #[case::lowercase_single_word("greatdistro.iso")]
    #[case::lowercase_dotted_with_year("my.download.2020")]
    #[case::dotted_with_uppercase_ext("abc.xyz.a4c567edbcbf27.BLA")] // by definition
    #[case::lowercase_dotted_short("abc.xyz.iso")] // lazy brother
    #[case::hex_dotted_chunks("0675e29e9abfd2.f7d069dab0b853283cc1b069a25f82.6547")]
    #[case::hex_30_with_bracketed_words(
        "[BlaBla] something [More] something b2.bef89a622e4a23f07b0d3757ad5e8a.a0 [Brrr]"
    )]
    #[case::hex_30_bracketed_min_len("[0123456789abcdef0123456789abcd][a].mkv")] // exact 35-byte minimum for 30 hex + 2 bracketed words
    #[case::bracketed_30_hex_overrides_clear_name("Ab Cd [0123456789abcdef0123456789abcd][a].mkv")]
    #[case::upper_lower_ratio_over_quarter("Abcd.mkv")] // 1 upper, 3 lower: 1 * 4 > 3
    #[case::two_upper_ratio_over_quarter("ABcdefghi.mkv")] // 2 upper, 7 lower: 2 * 4 > 7
    #[case::non_ascii_all_caps("ÜÄÖÉÈ.mkv")] // non-ASCII all-caps
    fn test_sabnzbd_is_obfuscated_true(#[case] filename: &str) {
        let path = Path::new(filename);
        let filestem = path.file_stem().and_then(|f| f.to_str()).unwrap();
        let ext = path.extension().and_then(|e| e.to_str());
        assert!(is_obfuscated(filestem, ext));
    }

    #[rstest]
    #[case::spaced_episode("/my/blabla/directory/stuff/My Favorite Distro S03E04.iso")]
    #[case::spaced_with_year("/my/blabla/directory/stuff/Great Distro (2020).iso")]
    #[case::dotted_word_and_year("ubuntu.2004.iso")]
    #[case::camel_case_with_year("/my/blabla/directory/stuff/GreatDistro2020.iso")]
    #[case::capitalized_single_word("Catullus.avi")]
    #[case::scene_release_dotted("Der.Mechaniker.HDRip.XviD-SG.avi")]
    #[case::scene_release_with_year("Bonjour.1969.FRENCH.BRRiP.XviD.AC3-HuSh.avi")]
    #[case::capitalized_word_with_year("Bonjour.1969.avi")]
    #[case::spaced_episode_no_ext("This That S01E11")]
    #[case::underscored_title_case("This_That_S01E11")]
    #[case::underscored_lowercase_episode("this_that_S01E11")]
    #[case::dotted_title_case_with_year("My.Download.2020")]
    #[case::underscored_lowercase_words("this_that_there_here.avi")]
    #[case::spaced_two_words("Lorem Ipsum.avi")]
    #[case::spaced_two_words_no_ext("Lorem Ipsum")]
    #[case::non_ascii_underscored("Été_2024_Épisode.mkv")] // non-ASCII clear name
    #[case::non_ascii_capitalized("Überhaupt.mkv")] // non-ASCII starts with uppercase, mostly lowercase
    #[case::bracketed_29_hex_stays_clear("Ab Cd [0123456789abcdef0123456789abc][a].mkv")]
    #[case::upper_lower_ratio_exact_quarter("Abcde.mkv")] // 1 upper, 4 lower: 1 * 4 <= 4
    #[case::two_upper_ratio_exact_quarter("ABcdefghij.mkv")] // 2 upper, 8 lower: 2 * 4 <= 8
    fn test_sabnzbd_is_obfuscated_false(#[case] filename: &str) {
        let path = Path::new(filename);
        let filestem = path.file_stem().and_then(|f| f.to_str()).unwrap();
        let ext = path.extension().and_then(|e| e.to_str());
        assert!(!is_obfuscated(filestem, ext));
    }

    #[rstest]
    #[case::bdmv_m2ts("00000", "m2ts")]
    #[case::bdmv_m2ts_upper("00800", "M2TS")]
    #[case::bdmv_ssif("00001", "ssif")]
    #[case::bdmv_clpi("00000", "clpi")]
    #[case::bdmv_mpls("00100", "mpls")]
    #[case::bdmv_index("index", "bdmv")]
    #[case::bdmv_movie_object("MovieObject", "bdmv")]
    #[case::dvd_video_ts_vob("VIDEO_TS", "VOB")]
    #[case::dvd_video_ts_ifo("VIDEO_TS", "IFO")]
    #[case::dvd_video_ts_bup("VIDEO_TS", "BUP")]
    #[case::dvd_vts_vob("VTS_01_1", "VOB")]
    #[case::dvd_vts_ifo_lower("vts_99_0", "ifo")]
    #[case::dvd_vts_bup("VTS_02_0", "BUP")]
    fn test_is_obfuscated_standard_disc_files_false(#[case] stem: &str, #[case] ext: &str) {
        assert!(!is_obfuscated(stem, Some(ext)));
    }

    #[rstest]
    #[case::hex_m2ts("599c1c9e2bdfb5114044bf25152b7eaa", "m2ts")]
    #[case::short_digits_m2ts("0000", "m2ts")]
    #[case::long_digits_m2ts("000000", "m2ts")]
    #[case::digits_non_disc_ext("00000", "mkv")]
    #[case::random_bdmv("a1b2c3", "bdmv")]
    #[case::random_vob("ab12cd", "vob")]
    #[case::malformed_vts_short("VTS_1_1", "VOB")]
    #[case::malformed_vts_long("VTS_01_12", "VOB")]
    fn test_is_obfuscated_disc_ext_with_non_standard_stem_true(#[case] stem: &str, #[case] ext: &str) {
        assert!(is_obfuscated(stem, Some(ext)));
    }

    #[rstest]
    #[case::hex_part_rar("599c1c9e2bdfb5114044bf25152b7eaa.part01", "rar")]
    #[case::hex_part_rar_upper("599c1c9e2bdfb5114044bf25152b7eaa.PART001", "RAR")]
    #[case::mixed_random_part_rar("MUGNjK3zi65TtN.part01", "rar")]
    #[case::long_random_part_rar("e0nFmxBNTprpbQiVQ44WeEwSrBkLlJ7IgaSj3uzFu455FVYG3q.part12", "rar")]
    #[case::hex_par2_vol_dash("910a284f98ebf57f6a531cd96da48838.vol01-03", "par2")]
    #[case::hex_par2_vol_plus("599c1c9e2bdfb5114044bf25152b7eaa.vol00+01", "par2")]
    #[case::mixed_par2_vol_upper("MUGNjK3zi65TtN.VOL0+1", "PAR2")]
    #[case::hex_split_7z("599c1c9e2bdfb5114044bf25152b7eaa.7z", "001")]
    #[case::mixed_split_7z("MUGNjK3zi65TtN.7z", "001")]
    #[case::hex_split_zip("599c1c9e2bdfb5114044bf25152b7eaa.zip", "001")]
    #[case::hex_split_rar("599c1c9e2bdfb5114044bf25152b7eaa.rar", "001")]
    #[case::hex_split_tar("599c1c9e2bdfb5114044bf25152b7eaa.tar", "001")]
    #[case::hex_tar_gz("599c1c9e2bdfb5114044bf25152b7eaa.tar", "gz")]
    #[case::mixed_tar_zst("MUGNjK3zi65TtN.tar", "zst")]
    #[case::bare_part_rar("part01", "rar")]
    #[case::empty_base_part_rar(".part01", "rar")]
    fn test_is_obfuscated_multipart_obfuscated_true(#[case] stem: &str, #[case] ext: &str) {
        assert!(is_obfuscated(stem, Some(ext)));
    }

    #[rstest]
    #[case::clear_part_rar("Big Buck Bunny - S01E01.part01", "rar")]
    #[case::clear_dotted_year_part_rar("Bonjour.1969.part01", "rar")]
    #[case::clear_par2_vol("Big Buck Bunny - S01E01.mkv.vol00+01", "par2")]
    #[case::clear_split_7z("Great Distro (2020).7z", "001")]
    #[case::clear_tar_gz("Great Distro (2020).tar", "gz")]
    fn test_is_obfuscated_multipart_clear_false(#[case] stem: &str, #[case] ext: &str) {
        assert!(!is_obfuscated(stem, Some(ext)));
    }

    struct ExtensionMatchCase {
        name: &'static str,
        ext: &'static str,
        matches: bool,
    }

    #[rstest]
    #[case::exact(ExtensionMatchCase { name: "movie.mkv", ext: "mkv", matches: true })]
    #[case::leading_dot_mixed_case(ExtensionMatchCase { name: "movie.mkv", ext: ".MKv", matches: true })]
    #[case::padded_with_spaces(ExtensionMatchCase { name: "movie.mkv", ext: " .mkv ", matches: true })]
    #[case::padded_with_tab(ExtensionMatchCase { name: "movie.mkv", ext: "  .MKV\t", matches: true })]
    #[case::space_after_dot(ExtensionMatchCase { name: "movie.mkv", ext: ". mkv", matches: false })]
    #[case::double_dot(ExtensionMatchCase { name: "movie.mkv", ext: "..mkv", matches: false })]
    #[case::empty_ext(ExtensionMatchCase { name: "movie.mkv", ext: "", matches: false })]
    #[case::dotfile(ExtensionMatchCase { name: ".hidden", ext: "hidden", matches: false })]
    fn test_has_extension(#[case] case: ExtensionMatchCase) {
        assert_eq!(
            split_stem_extension(case.name).is_some_and(|(_, file_ext)| ext_matches(file_ext, case.ext)),
            case.matches
        );
    }

    #[rstest]
    #[case::rar("a.rar")]
    #[case::uppercase_r00("a.R00")]
    #[case::s12("a.s12")]
    fn test_is_rar_true(#[case] name: &str) {
        assert!(split_stem_extension(name).is_some_and(|(_, ext)| is_rar_ext(ext)));
    }

    #[rstest]
    #[case::zip("a.zip")]
    #[case::single_digit_r0("a.r0")]
    #[case::dotfile_rar(".rar")]
    #[case::dotfile_r00(".r00")]
    #[case::nested_dotfile_rar("dir/.rar")]
    #[case::empty("")]
    fn test_is_rar_false(#[case] name: &str) {
        assert!(!split_stem_extension(name).is_some_and(|(_, ext)| is_rar_ext(ext)));
    }

    #[rstest]
    #[case::lowercase("a.par2")]
    #[case::uppercase("A.PAR2")]
    fn test_is_par2_true(#[case] name: &str) {
        assert!(split_stem_extension(name).is_some_and(|(_, ext)| is_par2_ext(ext)));
    }

    #[rstest]
    #[case::par1("a.par")]
    #[case::no_dot("par2")]
    #[case::dotfile(".par2")]
    #[case::nested_dotfile("dir/.par2")]
    fn test_is_par2_false(#[case] name: &str) {
        assert!(!split_stem_extension(name).is_some_and(|(_, ext)| is_par2_ext(ext)));
    }

    struct FileNumberCase {
        subject: &'static str,
        expected: Option<(u32, u32)>,
    }

    #[rstest]
    #[case::brackets(FileNumberCase {
        subject: r#"[10/141] - "00010.clpi" yEnc (1/1) 1000"#,
        expected: Some((10, 141)),
    })]
    #[case::parens(FileNumberCase {
        subject: r#"(2/10) - "movie.part02.rar" yEnc (1/1) 1000"#,
        expected: Some((2, 10)),
    })]
    #[case::leading_ws(FileNumberCase {
        subject: r#"  [02/10] - "movie.mkv" yEnc (1/1) 1000"#,
        expected: Some((2, 10)),
    })]
    #[case::inner_ws(FileNumberCase {
        subject: r#"( 2 / 10 ) - "movie.mkv""#,
        expected: Some((2, 10)),
    })]
    #[case::mismatched(FileNumberCase {
        subject: r#"[2/10) - "movie.mkv""#,
        expected: None,
    })]
    #[case::non_numeric(FileNumberCase {
        subject: r#"[a/b] - "movie.mkv""#,
        expected: None,
    })]
    #[case::no_prefix(FileNumberCase {
        subject: r#""00010.clpi" yEnc (1/1) 1000"#,
        expected: None,
    })]
    #[case::trailing_counter(FileNumberCase {
        subject: "Here's your file!  abc-mr2a.r01 (1/2)",
        expected: None,
    })]
    fn test_file_number(#[case] case: FileNumberCase) {
        assert_eq!(file_number(case.subject), case.expected);
    }

    #[test]
    fn test_sort_key_from_subject() {
        let control = [
            r#""readme.nfo" yEnc (1/1) 120"#,
            r#"[1/141] - "00001.clpi" yEnc (1/1) 24248"#,
            r#"[2/141] - "00002.clpi" yEnc (1/1) 860"#,
            r#"(3/141) - "00003.clpi" yEnc (1/1) 480"#,
            r#"[9/141] - "00009.clpi" yEnc (1/1) 1016"#,
            r#"[10/141] - "00010.clpi" yEnc (1/1) 1000"#,
            r#"[15/141] - "MovieObject.bdmv" yEnc (1/1) 39430"#,
            r#"[27/141] - "index.bdmv" yEnc (1/1) 280"#,
            r#"[28/141] - "00001.clpi" yEnc (1/1) 24248"#,
            r#"[71/141] - "index.bdmv" yEnc (1/1) 280"#,
            r#"[100/141] - "00010.m2ts" yEnc (1/281) 201308160"#,
            r#"[141/141] - "00014.m2ts" yEnc (1/1) 110592"#,
        ];

        let mut shuffled = control;
        let mut state: u64 = 0x5eed_cafe_beef_1234;
        for i in (1..shuffled.len()).rev() {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let j = usize::try_from(state % (i as u64 + 1)).unwrap();
            shuffled.swap(i, j);
        }

        let mut sorted_by = shuffled;
        let mut sorted_by_key = shuffled;
        sorted_by.sort_by(|a, b| file_number(a).cmp(&file_number(b)).then_with(|| a.cmp(b)));
        sorted_by_key.sort_by_key(|s| file_number(s));

        assert_ne!(shuffled, control);
        assert_eq!(sorted_by, control);
        assert_eq!(sorted_by_key, control);
        assert_eq!(sorted_by, sorted_by_key);

        let mut tied = [r#"[2/10] - "b.mkv""#, r#"[2/10] - "a.mkv""#];
        tied.sort_by(|a, b| file_number(a).cmp(&file_number(b)).then_with(|| a.cmp(b)));
        assert_eq!(tied, [r#"[2/10] - "a.mkv""#, r#"[2/10] - "b.mkv""#]);
    }

    /// Generates a mix of arbitrary UTF-8 strings and token-assembled Usenet subjects
    /// containing counters, separators, disc/archive suffixes, quotes, and multi-byte text.
    fn subject_strategy() -> impl Strategy<Value = String> {
        const TOKENS: &[&str] = &[
            "[1/10]", "(2/5)", " - ", "\"", "yEnc", " ", "/", "\\", ".", "..", "part01", "vol01+02", "rar", "par2",
            "mkv", "m2ts", "VTS_01_1", "00000", "VIDEO_TS", "abc.xyz", "[", "]", "(", ")", "é", "🦀",
        ];

        prop_oneof![
            any::<String>(),
            prop::collection::vec(prop::sample::select(TOKENS), 0..=16).prop_map(|parts| parts.concat()),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1_000))]

        /// Verifies that subject parsing and obfuscation checks never panic and that
        /// every returned `PathSpan` upholds its slice, filename, and extension invariants.
        #[test]
        fn test_subject_extraction_and_obfuscation_invariants(subject in subject_strategy()) {
            let _ = file_number(&subject);

            if let Some(span) = file_path_span(&subject) {
                prop_assert!(span.start < span.end.get());
                prop_assert!(span.end.get() <= subject.len());

                let path = &subject[span.start..span.end.get()];
                prop_assert!(span.name < path.len());

                let filename = &path[span.name..];
                prop_assert!(!filename.is_empty());
                prop_assert!(!matches!(filename, "." | ".."));

                match span.ext {
                    Some(ext_off) => {
                        prop_assert!(ext_off.get() > span.name + 1);
                        prop_assert_eq!(path.as_bytes()[ext_off.get() - 1], b'.');

                        let stem = &path[span.name..ext_off.get() - 1];
                        let ext = &path[ext_off.get()..];
                        prop_assert!(!stem.is_empty());
                        prop_assert!(!ext.is_empty());
                        prop_assert!(ext.len() <= 8);
                        prop_assert!(ext.bytes().all(|b| b.is_ascii_alphanumeric()));

                        let _ = is_obfuscated(stem, Some(ext));
                        let _ = is_rar_ext(ext);
                        let _ = is_par2_ext(ext);
                    }
                    None => {
                        let _ = is_obfuscated(filename, None);
                    }
                }
            }
        }
    }
}
