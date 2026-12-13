use jiff::Timestamp;
use roxmltree::Document;

use crate::errors::{FileAttributeKind, NzbParseError};
use crate::subject;
use crate::{File, Segment};

/// Parse all `<file>` elements from an NZB Document.
///
/// Each `<file>` must contain:
/// - `poster`, `date`, and `subject` attributes
/// - at least one `<group>` inside `<groups>`
/// - at least one `<segment>` inside `<segments>`
///
/// Segments missing required attributes (`bytes`, `number`) or message IDs
/// are skipped rather than causing a hard error.
pub(crate) fn parse_files(nzb: &Document) -> Result<Vec<File>, NzbParseError> {
    let mut files = Vec::new();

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
            .and_then(|d| d.parse::<i64>().ok())
            .and_then(|d| Timestamp::from_second(d).ok())
            .ok_or(NzbParseError::InvalidFileAttribute {
                kind: FileAttributeKind::Date,
                index,
            })?;

        let subject = node.attribute("subject").ok_or(NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Subject,
            index,
        })?;

        let mut groups = Vec::new();
        let mut segments = Vec::new();

        for child in node.children() {
            match child.tag_name().name() {
                "groups" => {
                    for group in child.children().filter(|n| n.has_tag_name("group")) {
                        if let Some(text) = group.text().map(str::trim).filter(|t| !t.is_empty()) {
                            groups.push(text.to_owned());
                        }
                    }
                }

                "segments" => {
                    for segment in child.children().filter(|n| n.has_tag_name("segment")) {
                        // Message-ID text is required and must be non-empty.
                        if let Some(message_id) = segment.text().map(str::trim).filter(|t| !t.is_empty()) {
                            // Article size is typically ~700KB and safely fits in u32.
                            let Some(size) = segment.attribute("bytes").and_then(|bytes| bytes.parse::<u32>().ok())
                            else {
                                continue;
                            };
                            let Some(number) = segment
                                .attribute("number")
                                .and_then(|number| number.parse::<u32>().ok())
                                .filter(|&number| number > 0)
                            else {
                                continue;
                            };

                            if let Ok(seg) = Segment::new(size, number, message_id) {
                                segments.push(seg);
                            }
                        }
                    }
                }
                _ => continue,
            }
        }

        // A file must belong to at least one group.
        if groups.is_empty() {
            return Err(NzbParseError::MissingGroups { index });
        }

        // A file must contain at least one valid segment.
        if segments.is_empty() {
            return Err(NzbParseError::MissingSegments { index });
        }

        // Sort for consistency
        groups.sort_unstable();
        groups.dedup();
        segments.sort_by_key(Segment::number);

        files.push(File::new(poster, posted_at, subject, groups, segments));
    }

    // The NZB must contain at least one <file>.
    if files.is_empty() {
        return Err(NzbParseError::MissingFiles);
    }

    // Reject NZBs that contain only PAR2 repair files.
    if files.iter().all(File::is_par2) {
        return Err(NzbParseError::OnlyPar2Files);
    }

    files.sort_by(|a, b| {
        let ka = subject::file_number(a.subject());
        let kb = subject::file_number(b.subject());
        ka.cmp(&kb).then_with(|| a.subject().cmp(b.subject()))
    });

    Ok(files)
}

#[cfg(test)]
mod tests {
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
            files[0].segments(),
            [
                Segment::new(100, 1, "first@example").unwrap(),
                Segment::new(200, 2, "second-a@example").unwrap(),
                Segment::new(250, 2, "second-b@example").unwrap(),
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
}
