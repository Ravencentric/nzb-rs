use roxmltree::Document;

use crate::errors::{FileAttributeKind, FileError, NzbParseError};
use crate::{File, Segment, Timestamp};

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
        let poster = node.attribute("poster").ok_or(NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Poster,
            index,
        })?;

        let posted_at = node
            .attribute("date") // Unix timestamp in seconds
            .and_then(|d| d.trim().parse::<u64>().ok())
            .and_then(|d| Timestamp::from_secs(d).ok())
            .ok_or(NzbParseError::InvalidFileAttribute {
                kind: FileAttributeKind::Date,
                index,
            })?;

        let subject = node.attribute("subject").ok_or(NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Subject,
            index,
        })?;

        groups.clear();
        let mut segments = Vec::with_capacity(seg_cap);

        for child in node.children() {
            match child.tag_name().name() {
                "groups" => {
                    for group in child.children().filter(|n| n.has_tag_name("group")) {
                        if let Some(text) = group.text().map(str::trim).filter(|t| !t.is_empty()) {
                            groups.push(text);
                        }
                    }
                }

                "segments" => {
                    for segment in child.children().filter(|n| n.has_tag_name("segment")) {
                        let Some(message_id) = segment.text().map(str::trim) else {
                            continue;
                        };
                        // Article size is typically ~700KB and safely fits in u32.
                        let Some(size) = segment
                            .attribute("bytes")
                            .and_then(|bytes| bytes.trim().parse::<u32>().ok())
                        else {
                            continue;
                        };
                        let Some(number) = segment
                            .attribute("number")
                            .and_then(|number| number.trim().parse::<u32>().ok())
                        else {
                            continue;
                        };

                        if let Ok(seg) = Segment::new(number, size, message_id) {
                            segments.push(seg);
                        }
                    }
                }
                _ => {}
            }
        }

        seg_cap = segments.len().min(MAX_PREALLOC_SEGMENTS);
        let file =
            File::new(poster, posted_at, subject, groups.iter().copied(), segments).map_err(|err| match err {
                FileError::MissingGroups => NzbParseError::MissingGroups { index },
                FileError::MissingSegments => NzbParseError::MissingSegments { index },
            })?;
        files.push(file);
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
    fn test_segments_trimmed_zero_number_skipped_and_deduplicated() {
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
            ]
        );
        assert_eq!(files[0].size(), 300);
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
                <file poster="poster" date="253402300799" subject="&quot;max.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test</group>
                    </groups>
                    <segments>
                        <segment bytes="50" number="1">id3@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(files[0].posted_at(), Timestamp::from_secs(1_071_674_882).unwrap());
        assert_eq!(
            files[0].segments().as_slice(),
            [Segment::new(1, 100, "id1@example").unwrap()]
        );
        assert_eq!(files[1].posted_at(), Timestamp::MIN);
        assert_eq!(files[2].posted_at(), Timestamp::MAX);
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

    #[test]
    fn test_invalid_nntp_fields_skipped_and_multiline_trimmed() {
        let files = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test&#13;&#10;QUIT</group>
                        <group>alt.binaries.with space</group>
                        <group>
                            alt.binaries.valid
                        </group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="1">bad&#13;&#10;QUIT@example</segment>
                        <segment bytes="100" number="2">bad space@example</segment>
                        <segment bytes="100" number="3">&lt;bracketed@example&gt;</segment>
                        <segment bytes="100" number="4">
                            valid@example
                        </segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap();

        assert_eq!(files[0].groups(), ["alt.binaries.valid"]);
        assert_eq!(
            files[0].segments().as_slice(),
            [Segment::new(4, 100, "valid@example").unwrap()]
        );

        let missing_groups = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.test&#13;&#10;QUIT</group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="1">valid@example</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap_err();
        assert_eq!(missing_groups, NzbParseError::MissingGroups { index: 0 });

        let missing_segments = parse(
            r#"
            <nzb>
                <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                    <groups>
                        <group>alt.binaries.valid</group>
                    </groups>
                    <segments>
                        <segment bytes="100" number="1">bad&#13;&#10;QUIT@example</segment>
                        <segment bytes="100" number="2">&lt;bracketed@example&gt;</segment>
                    </segments>
                </file>
            </nzb>
            "#,
        )
        .unwrap_err();
        assert_eq!(missing_segments, NzbParseError::MissingSegments { index: 0 });
    }
}
