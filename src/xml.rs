/// Removes the leading XML declaration and/or DOCTYPE from the input.
///
/// This is intended for use with `roxmltree`, which does not support XML
/// declarations or DOCTYPEs, and strips those constructs from the beginning
/// of the document while leaving the rest unchanged.
fn strip_headers(xml: &str) -> &str {
    let mut s = xml.strip_prefix('\u{feff}').unwrap_or(xml).trim();

    // Strip XML declaration: <?xml ... ?>
    if s.as_bytes().get(..5).is_some_and(|p| p.eq_ignore_ascii_case(b"<?xml"))
        && let Some(end) = s.find("?>")
    {
        s = s[end + 2..].trim_start();
    }

    // Strip DOCTYPE: <!DOCTYPE ... >
    if s.as_bytes()
        .get(..9)
        .is_some_and(|p| p.eq_ignore_ascii_case(b"<!DOCTYPE"))
        && let Some(end) = s.find('>')
    {
        s = s[end + 1..].trim_start();
    }

    s
}

/// Thin wrapper around `roxmltree::Document::parse` that strips unsupported
/// XML declarations and DOCTYPEs before parsing.
pub(crate) fn parse_document(xml: &str) -> Result<roxmltree::Document<'_>, roxmltree::Error> {
    let stripped = strip_headers(xml);
    roxmltree::Document::parse(stripped)
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;

    use super::*;

    #[test]
    fn test_strip_headers() {
        let original = r#"
        <?xml version="1.0" encoding="iso-8859-1" ?>
        <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
        <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
            <head>
                <meta type="title">Your File!</meta>
                <meta type="password">secret</meta>
                <meta type="tag">HD</meta>
                <meta type="category">TV</meta>
            </head>
            <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="1071674882" subject="Here's your file!  abc-mr2a.r01 (1/2)">
                <groups>
                    <group>alt.binaries.newzbin</group>
                    <group>alt.binaries.mojo</group>
                </groups>
                <segments>
                    <segment bytes="102394" number="1">123456789abcdef@news.newzbin.com</segment>
                    <segment bytes="4501" number="2">987654321fedbca@news.newzbin.com</segment>
                </segments>
            </file>
        </nzb>
        "#.trim();

        let stripped = r#"
        <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
            <head>
                <meta type="title">Your File!</meta>
                <meta type="password">secret</meta>
                <meta type="tag">HD</meta>
                <meta type="category">TV</meta>
            </head>
            <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="1071674882" subject="Here's your file!  abc-mr2a.r01 (1/2)">
                <groups>
                    <group>alt.binaries.newzbin</group>
                    <group>alt.binaries.mojo</group>
                </groups>
                <segments>
                    <segment bytes="102394" number="1">123456789abcdef@news.newzbin.com</segment>
                    <segment bytes="4501" number="2">987654321fedbca@news.newzbin.com</segment>
                </segments>
            </file>
        </nzb>
        "#.trim();

        assert_eq!(strip_headers(original), stripped)
    }

    #[test]
    fn test_parse_document() {
        let nzb = r#"
        <?xml version="1.0" encoding="iso-8859-1" ?>
        <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
        <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
            <head>
                <meta type="title">Your File!</meta>
                <meta type="password">secret</meta>
                <meta type="tag">HD</meta>
                <meta type="category">TV</meta>
            </head>
            <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="1071674882" subject="Here's your file!  abc-mr2a.r01 (1/2)">
                <groups>
                    <group>alt.binaries.newzbin</group>
                    <group>alt.binaries.mojo</group>
                </groups>
                <segments>
                    <segment bytes="102394" number="1">123456789abcdef@news.newzbin.com</segment>
                    <segment bytes="4501" number="2">987654321fedbca@news.newzbin.com</segment>
                </segments>
            </file>
        </nzb>
        "#.trim();

        let control = r#"
        <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
            <head>
                <meta type="title">Your File!</meta>
                <meta type="password">secret</meta>
                <meta type="tag">HD</meta>
                <meta type="category">TV</meta>
            </head>
            <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="1071674882" subject="Here's your file!  abc-mr2a.r01 (1/2)">
                <groups>
                    <group>alt.binaries.newzbin</group>
                    <group>alt.binaries.mojo</group>
                </groups>
                <segments>
                    <segment bytes="102394" number="1">123456789abcdef@news.newzbin.com</segment>
                    <segment bytes="4501" number="2">987654321fedbca@news.newzbin.com</segment>
                </segments>
            </file>
        </nzb>
        "#.trim();

        assert!(Document::parse(nzb).is_err());
        assert!(Document::parse(control).is_ok());
        assert!(parse_document(nzb).is_ok());
        assert!(parse_document(control).is_ok());

        let subjects = vec!["Here's your file!  abc-mr2a.r01 (1/2)"];

        fn extract_subjects(doc: &Document) -> Vec<String> {
            doc.descendants()
                .filter(|n| n.has_tag_name("file"))
                .filter_map(|n| n.attribute("subject").map(String::from))
                .collect()
        }

        assert_eq!(extract_subjects(&Document::parse(control).unwrap()), subjects);
        assert_eq!(extract_subjects(&parse_document(control).unwrap()), subjects);
    }

    #[test]
    fn test_strip_headers_multibyte_utf8_no_panic() {
        // Multi-byte UTF-8 characters crossing byte offsets 5 and 9 must not panic.
        assert_eq!(strip_headers("ééé"), "ééé");
        assert_eq!(strip_headers("ééééé"), "ééééé");
        assert_eq!(strip_headers("🦀🦀"), "🦀🦀");
        assert_eq!(strip_headers("🦀🦀🦀"), "🦀🦀🦀");
        assert_eq!(strip_headers("<?xml version=\"1.0\"?>🦀🦀🦀"), "🦀🦀🦀");
        assert!(parse_document("ééé").is_err());
        assert!(parse_document("🦀🦀🦀").is_err());
    }

    #[test]
    fn test_strip_headers_with_utf8_bom() {
        let bom_nzb = "\u{feff}<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>\n<!DOCTYPE nzb PUBLIC \"-//newzBin//DTD NZB 1.1//EN\" \"http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd\">\n<nzb></nzb>";
        assert_eq!(strip_headers(bom_nzb), "<nzb></nzb>");
        assert!(parse_document(bom_nzb).is_ok());
    }
}
