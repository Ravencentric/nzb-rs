use jiff::Timestamp;
use roxmltree::{Document, Node};

use crate::errors::{FileAttributeKind, NzbParseError};
use crate::file::ParsedFile;
use crate::{File, Segment};

/// Trims whitespace, skipping the Unicode scan when both ends are non-whitespace ASCII.
#[inline]
fn trim_fast(s: &str) -> &str {
    let is_plain_ascii = |b: &u8| b.is_ascii() && !b.is_ascii_whitespace();
    match (s.as_bytes().first(), s.as_bytes().last()) {
        (Some(first), Some(last)) if is_plain_ascii(first) && is_plain_ascii(last) => s,
        _ => s.trim(),
    }
}

/// Parses an unsigned 32-bit integer, taking a direct ASCII digit scan on the common case
/// and falling back to `s.trim().parse::<u32>()` for whitespace, signs, or long leading zeros.
#[inline]
fn parse_u32(s: &str) -> Option<u32> {
    if !s.is_empty()
        && s.len() <= 10
        && let Some(val) = s.bytes().try_fold(0u64, |acc, b| {
            let digit = b.wrapping_sub(b'0');
            (digit <= 9).then_some(acc * 10 + u64::from(digit))
        })
    {
        return u32::try_from(val).ok();
    }
    s.trim().parse().ok()
}

struct FileAttrs<'a> {
    poster: &'a str,
    posted_at: Timestamp,
    subject: &'a str,
}

/// Extracts the required `poster`, `date`, and `subject` attributes of a `<file>` element.
fn parse_file_attrs<'a>(node: Node<'a, '_>, index: usize) -> Result<FileAttrs<'a>, NzbParseError> {
    let mut poster = None;
    let mut date = None;
    let mut subject = None;

    for attr in node.attributes().filter(|a| a.namespace().is_none()) {
        match attr.name() {
            "poster" => poster = Some(attr.value()),
            "date" => date = Some(attr.value()),
            "subject" => subject = Some(attr.value()),
            _ => {}
        }
    }

    let poster = poster.ok_or(NzbParseError::InvalidFileAttribute {
        kind: FileAttributeKind::Poster,
        index,
    })?;

    let posted_at = date
        .and_then(|d| d.trim().parse::<i64>().ok())
        .filter(|&d| d >= 0)
        .and_then(|d| Timestamp::from_second(d).ok())
        .ok_or(NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Date,
            index,
        })?;

    let subject = subject.ok_or(NzbParseError::InvalidFileAttribute {
        kind: FileAttributeKind::Subject,
        index,
    })?;

    Ok(FileAttrs {
        poster,
        posted_at,
        subject,
    })
}

/// Parses a single `<segment bytes="..." number="...">message-id</segment>` element,
/// returning `None` if any required field is missing, invalid, or zero.
#[inline]
fn parse_segment(segment: Node<'_, '_>) -> Option<Segment> {
    let message_id = segment.text().map(trim_fast).filter(|t| !t.is_empty())?;

    let mut bytes = None;
    let mut number = None;
    for attr in segment.attributes().filter(|a| a.namespace().is_none()) {
        match attr.name() {
            "bytes" => bytes = Some(attr.value()),
            "number" => number = Some(attr.value()),
            _ => {}
        }
    }

    // Article size is typically ~700KB and safely fits in u32.
    let size = bytes.and_then(parse_u32)?;
    let number = number.and_then(parse_u32).filter(|&n| n != 0)?;

    Some(Segment::from_trimmed(number, size, message_id))
}

/// Parse all `<file>` elements from an NZB Document.
///
/// Each `<file>` must contain:
/// - `poster`, `date`, and `subject` attributes
/// - at least one `<group>` inside `<groups>`
/// - at least one `<segment>` inside `<segments>`
///
/// Segments missing required attributes (`bytes`, `number`) or message IDs
/// are skipped rather than causing a hard error.
pub(crate) fn parse_files(nzb: &Document<'_>) -> Result<Vec<File>, NzbParseError> {
    // Cap carried-over capacity at ~128 KiB (4096 * 32 B) to limit overshoot on large-to-small transitions.
    const MAX_PREALLOC_SEGMENTS: usize = 4096;

    let mut files = Vec::new();
    let mut groups = Vec::new();
    let mut seg_cap = 0usize;

    for (index, node) in nzb
        .root_element()
        .children()
        .filter(|n| n.has_tag_name("file"))
        .enumerate()
    {
        let attrs = parse_file_attrs(node, index)?;

        groups.clear();
        let mut segments = Vec::with_capacity(seg_cap);
        let mut prev_num = 0u32;
        let mut is_sorted = true;
        let mut size = 0u64;

        for child in node.children().filter(Node::is_element) {
            match child.tag_name().name() {
                "groups" => {
                    for group in child.children().filter(|n| n.has_tag_name("group")) {
                        if let Some(text) = group.text().map(trim_fast).filter(|t| !t.is_empty()) {
                            groups.push(text);
                        }
                    }
                }

                "segments" => {
                    for segment in child.children().filter(|n| n.has_tag_name("segment")) {
                        if let Some(seg) = parse_segment(segment) {
                            is_sorted &= seg.number() >= prev_num;
                            prev_num = seg.number();
                            size = size.saturating_add(u64::from(seg.size()));
                            segments.push(seg);
                        }
                    }
                }
                _ => {}
            }
        }

        if groups.is_empty() {
            return Err(NzbParseError::MissingGroups { index });
        }
        if segments.is_empty() {
            return Err(NzbParseError::MissingSegments { index });
        }

        if groups.len() > 1 {
            groups.sort_unstable();
            groups.dedup();
        }

        seg_cap = segments.len().min(MAX_PREALLOC_SEGMENTS);
        files.push(File::from_parsed(ParsedFile {
            poster: attrs.poster,
            posted_at: attrs.posted_at,
            subject: attrs.subject,
            groups: &groups,
            segments,
            is_sorted,
            size,
        }));
    }

    Ok(files)
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;
    use crate::xml;

    fn parse(input: &str) -> Result<Vec<File>, NzbParseError> {
        let doc = xml::parse_document(input)?;
        parse_files(&doc)
    }

    #[test]
    fn test_groups_trimmed_and_deduplicated() {
        let files = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>   </group>
                        <group> alt.binaries.b </group>
                        <group>alt.binaries.a</group>
                        <group>alt.binaries.b</group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="1">id1@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(files[0].groups(), ["alt.binaries.a", "alt.binaries.b"]);
    }

    #[test]
    fn test_whitespace_only_groups_rejected() {
        let err = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>   </group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="1">id1@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap_err();

        assert_eq!(err, NzbParseError::MissingGroups { index: 0 });
    }

    #[test]
    fn test_groups_cleared_between_files() {
        let files = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;a.mkv&quot;">
                    <groups><group>alt.binaries.a</group></groups>
                    <segments><segment bytes="100" number="1">id1@example</segment></segments>
                </file>
                <file poster="poster" date="1071674882" subject="&quot;b.mkv&quot;">
                    <groups><group>alt.binaries.b</group></groups>
                    <segments><segment bytes="100" number="1">id2@example</segment></segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(files[0].groups(), ["alt.binaries.a"]);
        assert_eq!(files[1].groups(), ["alt.binaries.b"]);

        let err = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;a.mkv&quot;">
                    <groups><group>alt.binaries.a</group></groups>
                    <segments><segment bytes="100" number="1">id1@example</segment></segments>
                </file>
                <file poster="poster" date="1071674882" subject="&quot;b.mkv&quot;">
                    <groups></groups>
                    <segments><segment bytes="100" number="1">id2@example</segment></segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap_err();

        assert_eq!(err, NzbParseError::MissingGroups { index: 1 });
    }

    #[test]
    fn test_segments_trimmed_zero_number_skipped_and_stable_sorted() {
        let files = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="0">zero@example</segment>
                        <segment bytes="100" number="1">   </segment>
                        <segment bytes="200" number="2">  second-a@example  </segment>
                        <segment bytes="100" number="1"> first@example </segment>
                        <segment bytes="250" number="2">second-b@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(
            files[0].segments().as_slice(),
            [
                Segment::new(1, 100, "first@example").unwrap(),
                Segment::new(2, 200, "second-a@example").unwrap(),
                Segment::new(2, 250, "second-b@example").unwrap(),
            ]
        );
    }

    #[test]
    fn test_only_zero_number_or_blank_segments_rejected() {
        let err = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="0">zero@example</segment>
                        <segment bytes="100" number="1">   </segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap_err();

        assert_eq!(err, NzbParseError::MissingSegments { index: 0 });
    }

    #[test]
    fn test_whitespace_padded_numeric_attributes_and_zero_date() {
        let files = parse(
            r#"
            <nzb>
                <file poster="poster" date=" 1071674882 " subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes=" 100 " number=" 1 ">id1@example</segment>
                    </segments>
                </file>
                <file poster="poster" date="0" subject="&quot;epoch.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="50" number="1">id2@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(files[0].posted_at(), Timestamp::from_second(1_071_674_882).unwrap());
        assert_eq!(
            files[0].segments().as_slice(),
            [Segment::new(1, 100, "id1@example").unwrap()]
        );
        assert_eq!(files[1].posted_at(), Timestamp::UNIX_EPOCH);
    }

    #[test]
    fn test_malformed_segments_skipped() {
        let files = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment number="1">missing-bytes@example</segment>
                        <segment bytes="100">missing-number@example</segment>
                        <segment bytes="abc" number="1">non-numeric-bytes@example</segment>
                        <segment bytes="100" number="abc">non-numeric-number@example</segment>
                        <segment bytes="4294967296" number="1">overflow-bytes@example</segment>
                        <segment bytes="100" number="4294967296">overflow-number@example</segment>
                        <segment bytes="100" number="1">valid@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(
            files[0].segments().as_slice(),
            [Segment::new(1, 100, "valid@example").unwrap()]
        );
    }

    #[rstest]
    #[case::minus_one("-1")]
    #[case::far_past("-100000")]
    #[case::above_timestamp_max("253402300800")]
    #[case::u64_overflow("99999999999999999999")]
    #[case::non_numeric("not-a-number")]
    fn test_invalid_date_rejected(#[case] date: &str) {
        let xml = format!(
            r#"
            <nzb>
                <file poster="poster" date="{date}" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="1">id1@example</segment>
                    </segments>
                </file>
            </nzb>
            "#
        );

        assert_eq!(
            parse(&xml).unwrap_err(),
            NzbParseError::InvalidFileAttribute {
                kind: FileAttributeKind::Date,
                index: 0,
            }
        );
    }

    #[rstest]
    #[case::plain_ascii("id@example")]
    #[case::empty("")]
    #[case::ascii_padded("  id@example\t\n")]
    #[case::unicode_whitespace("\u{00A0}id@example\u{2003}")]
    #[case::non_ascii_edges("éid@exampleé")]
    fn test_trim_fast_matches_std(#[case] input: &str) {
        assert_eq!(trim_fast(input), input.trim());
    }

    #[rstest]
    #[case::zero("0")]
    #[case::typical("768000")]
    #[case::max("4294967295")]
    #[case::overflow("4294967296")]
    #[case::padded(" 42 ")]
    #[case::plus_sign("+42")]
    #[case::long_leading_zeros("000000000000042")]
    #[case::negative("-1")]
    #[case::empty("")]
    #[case::non_numeric("12a")]
    fn test_parse_u32_matches_std(#[case] input: &str) {
        assert_eq!(parse_u32(input), input.trim().parse::<u32>().ok());
    }
}
