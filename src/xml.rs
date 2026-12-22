use crate::errors::NzbParseError;

const DECLARATIONS: &[&str] = &[
    r#"<?xml version="1.0" encoding="UTF-8"?>"#,
    r#"<?xml version="1.0" encoding="utf-8"?>"#,
    r#"<?xml version="1.0" encoding="iso-8859-1" ?>"#,
    r#"<?xml version="1.0" encoding="iso-8859-1"?>"#,
    r#"<?xml version="1.0" encoding="ISO-8859-1"?>"#,
    r#"<?xml version="1.0"?>"#,
];

const DOCTYPES: &[&str] = &[
    r#"<!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">"#,
    r#"<!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "https://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">"#,
    r#"<!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.0//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.0.dtd">"#,
];

fn starts_with_ignore_ascii_case(s: &str, prefix: &str) -> bool {
    s.as_bytes()
        .get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix.as_bytes()))
}

// XML only allows these four whitespace characters (not ASCII form feed `\x0C`).
const XML_WS: [char; 4] = [' ', '\t', '\n', '\r'];

fn trim_xml_ws(s: &str) -> &str {
    s.trim_matches(XML_WS)
}

fn trim_xml_ws_start(s: &str) -> &str {
    s.trim_start_matches(XML_WS)
}

/// Strips one or more leading XML whitespace characters.
fn strip_xml_ws(s: &str) -> Option<&str> {
    let trimmed = trim_xml_ws_start(s);
    (trimmed.len() < s.len()).then_some(trimmed)
}

/// Returns `true` if `s` contains an ASCII control character forbidden in XML
/// (anything below `0x20` except `\t`, `\n`, and `\r`).
fn has_illegal_xml_control(s: &str) -> bool {
    s.bytes().any(|b| b < 0x20 && !matches!(b, b'\t' | b'\n' | b'\r'))
}

/// Strips a leading `"..."` or `'...'` quoted string, returning `(inner, after)`.
///
/// ```text
/// "http://example.com/nzb.dtd"><nzb>
///  ^                          ^
///  inner                      after
/// ```
fn strip_quoted(s: &str) -> Option<(&str, &str)> {
    let (inner, after) = if let Some(rest) = s.strip_prefix('"') {
        rest.split_once('"')?
    } else {
        s.strip_prefix('\'')?.split_once('\'')?
    };
    (!has_illegal_xml_control(inner)).then_some((inner, after))
}

/// Strips a `name="value"` or `name='value'` attribute, returning `(value, after)`.
///
/// ```text
/// version="1.0" encoding="UTF-8"?>
///          ^   ^
///        value after
/// ```
fn strip_attr<'a>(s: &'a str, name: &str) -> Option<(&'a str, &'a str)> {
    let rest = trim_xml_ws_start(s.strip_prefix(name)?);
    let rest = trim_xml_ws_start(rest.strip_prefix('=')?);
    strip_quoted(rest)
}

/// Checks that an encoding name looks like a real charset (e.g. `UTF-8`, `iso-8859-1`).
/// Must start with an ASCII letter and contain only letters, digits, `.`, `_`, or `-`.
fn is_valid_encoding(s: &str) -> bool {
    let Some((first, rest)) = s.as_bytes().split_first() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && rest
            .iter()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// Strips a leading `<?xml version="..." [encoding="..."] [standalone="..."] ?>` header.
///
/// Checks common NZB headers first, then validates the remaining attributes.
/// Returns `Ok(None)` if no `<?xml` header is present, or `InvalidXmlDeclaration`
/// if it is malformed or has unexpected attributes.
fn strip_xml_decl(s: &str) -> Result<Option<&str>, NzbParseError> {
    for decl in DECLARATIONS {
        if let Some(after) = s.strip_prefix(decl) {
            return Ok(Some(after));
        }
    }

    if !starts_with_ignore_ascii_case(s, "<?xml") {
        return Ok(None);
    }

    // <?xml version="1.0" encoding="UTF-8" standalone="yes" ?><nzb>
    //      ^
    // Reject wrong casing like `<?XML ...?>`.
    let rest = s.strip_prefix("<?xml").ok_or(NzbParseError::InvalidXmlDeclaration)?;
    // Must have whitespace after `<?xml` (rejects `<?xml?>` and `<?xml-stylesheet ...?>`).
    let rest = strip_xml_ws(rest).ok_or(NzbParseError::InvalidXmlDeclaration)?;

    // <?xml version="1.0" encoding="UTF-8" standalone="yes" ?><nzb>
    //                    ^
    let (version, mut rest) = strip_attr(rest, "version").ok_or(NzbParseError::InvalidXmlDeclaration)?;
    if !matches!(version, "1.0" | "1.1") {
        return Err(NzbParseError::InvalidXmlDeclaration);
    }

    // Optional `encoding="..."` (needs whitespace before it).
    if let Some(after_ws) = strip_xml_ws(rest)
        && let Some((encoding, after)) = strip_attr(after_ws, "encoding")
    {
        if !is_valid_encoding(encoding) {
            return Err(NzbParseError::InvalidXmlDeclaration);
        }
        rest = after;
    }

    // Optional `standalone="yes"|"no"` (needs whitespace before it).
    if let Some(after_ws) = strip_xml_ws(rest)
        && let Some((standalone, after)) = strip_attr(after_ws, "standalone")
    {
        if !matches!(standalone, "yes" | "no") {
            return Err(NzbParseError::InvalidXmlDeclaration);
        }
        rest = after;
    }

    // ... ?><nzb>
    //       ^
    // Only `?>` is allowed here, rejecting unknown attributes or extra junk.
    trim_xml_ws_start(rest)
        .strip_prefix("?>")
        .map(Some)
        .ok_or(NzbParseError::InvalidXmlDeclaration)
}

/// Strips a leading `<!-- ... -->` comment.
///
/// ```text
/// <!-- generated by indexer --><nzb>
///     ^                        ^
///     rest                     after
/// ```
fn strip_comment(s: &str) -> Option<&str> {
    // Strip `<!--` first so broken `<!-->` can't match `-->` inside the opener.
    let rest = s.strip_prefix("<!--")?;
    let (inner, after) = rest.split_once("-->")?;
    // `--`, trailing `--->`, and control bytes aren't allowed inside XML comments; leave them for `roxmltree` to reject.
    if inner.contains("--") || inner.ends_with('-') || has_illegal_xml_control(inner) {
        return None;
    }
    Some(after)
}

/// Strips a leading `<!DOCTYPE nzb ...>` header.
///
/// Checks the common NZB 1.1 / 1.0 headers first, then falls back to accepting
/// `<!DOCTYPE nzb>`, `<!DOCTYPE nzb SYSTEM "...">`, or `<!DOCTYPE nzb PUBLIC "..." "...">`.
/// Anything else (non-`nzb`, `[...]` blocks, or broken syntax) returns `InvalidDoctype`.
fn strip_doctype(s: &str) -> Result<Option<&str>, NzbParseError> {
    for doctype in DOCTYPES {
        if let Some(after) = s.strip_prefix(doctype) {
            return Ok(Some(after));
        }
    }

    if !starts_with_ignore_ascii_case(s, "<!DOCTYPE") {
        return Ok(None);
    }

    // <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://.../nzb-1.1.dtd"><nzb>
    //          ^
    // Reject wrong casing like `<!doctype ...>`.
    let rest = s.strip_prefix("<!DOCTYPE").ok_or(NzbParseError::InvalidDoctype)?;
    // Reject `<!DOCTYPEfoo>`.
    let rest = strip_xml_ws(rest).ok_or(NzbParseError::InvalidDoctype)?;

    // <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://.../nzb-1.1.dtd"><nzb>
    //              ^
    let rest = rest.strip_prefix("nzb").ok_or(NzbParseError::InvalidDoctype)?;

    // If whitespace follows `nzb`, allow optional `PUBLIC "..." "..."` or `SYSTEM "..."`.
    // Otherwise (e.g. `<!DOCTYPE nzb>` or `<!DOCTYPE nzbfoo>`), fall through to the `>` check.
    let rest = if let Some(after_nzb) = strip_xml_ws(rest) {
        if let Some(after) = after_nzb.strip_prefix("PUBLIC").and_then(strip_xml_ws) {
            // PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://.../nzb-1.1.dtd"><nzb>
            //                                     ^
            let (_, after) = strip_quoted(after).ok_or(NzbParseError::InvalidDoctype)?;
            // Need whitespace between the two quoted strings (rejects `PUBLIC "a""b"`).
            let after = strip_xml_ws(after).ok_or(NzbParseError::InvalidDoctype)?;
            // PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://.../nzb-1.1.dtd"><nzb>
            //                                                              ^
            let (_, after) = strip_quoted(after).ok_or(NzbParseError::InvalidDoctype)?;
            after
        } else if let Some(after) = after_nzb.strip_prefix("SYSTEM").and_then(strip_xml_ws) {
            // SYSTEM "http://.../nzb-1.1.dtd"><nzb>
            //                                ^
            let (_, after) = strip_quoted(after).ok_or(NzbParseError::InvalidDoctype)?;
            after
        } else {
            after_nzb
        }
    } else {
        // <!DOCTYPE nzb><nzb>
        //              ^
        rest
    };

    // ...><nzb>
    //     ^
    // Only `>` is allowed here, rejecting `[...]` blocks, `<!DOCTYPE nzbfoo>`, or extra junk.
    trim_xml_ws_start(rest)
        .strip_prefix('>')
        .map(Some)
        .ok_or(NzbParseError::InvalidDoctype)
}

/// Strips the leading BOM, `<?xml ...?>`, comments, and `<!DOCTYPE nzb ...>` before `<nzb>`.
///
/// ```text
/// [BOM]<?xml ... ?><!-- ... --><!DOCTYPE nzb ...><!-- ... --><nzb>...
///      ^           ^           ^                 ^           ^
///      1. BOM/trim 2. xml      3. comments       4. doctype  5. comments -> root
/// ```
fn strip_headers(xml: &str) -> Result<&str, NzbParseError> {
    let mut s = trim_xml_ws(xml.strip_prefix('\u{feff}').unwrap_or(xml));

    if let Some(after) = strip_xml_decl(s)? {
        s = trim_xml_ws_start(after);
    }

    while let Some(after) = strip_comment(s) {
        s = trim_xml_ws_start(after);
    }

    if let Some(after) = strip_doctype(s)? {
        s = trim_xml_ws_start(after);
    }

    while let Some(after) = strip_comment(s) {
        s = trim_xml_ws_start(after);
    }

    // Reject duplicate/late `<?xml ...?>`, stray `<?...?>`, or duplicate `<!DOCTYPE ...>` headers.
    if starts_with_ignore_ascii_case(s, "<?xml") {
        return Err(NzbParseError::InvalidXmlDeclaration);
    }
    if s.starts_with("<?") {
        return Err(NzbParseError::XmlSyntax("unexpected tag before <nzb>".to_string()));
    }
    if starts_with_ignore_ascii_case(s, "<!DOCTYPE") {
        return Err(NzbParseError::InvalidDoctype);
    }

    Ok(s)
}

/// Strips unsupported XML headers and parses the document with `roxmltree`.
pub(crate) fn parse_document(xml: &str) -> Result<roxmltree::Document<'_>, NzbParseError> {
    let stripped = strip_headers(xml)?;
    roxmltree::Document::parse(stripped).map_err(|err| NzbParseError::XmlSyntax(err.to_string()))
}

#[cfg(test)]
mod tests {
    use roxmltree::Document;
    use rstest::rstest;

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

        assert_eq!(strip_headers(original).unwrap(), stripped)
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
        assert_eq!(strip_headers("ééé").unwrap(), "ééé");
        assert_eq!(strip_headers("ééééé").unwrap(), "ééééé");
        assert_eq!(strip_headers("🦀🦀").unwrap(), "🦀🦀");
        assert_eq!(strip_headers("🦀🦀🦀").unwrap(), "🦀🦀🦀");
        assert_eq!(strip_headers("<?xml version=\"1.0\"?>🦀🦀🦀").unwrap(), "🦀🦀🦀");
        assert!(matches!(parse_document("ééé"), Err(NzbParseError::XmlSyntax(_))));
        assert!(matches!(parse_document("🦀🦀🦀"), Err(NzbParseError::XmlSyntax(_))));
    }

    #[test]
    fn test_strip_headers_with_utf8_bom() {
        let bom_nzb = "\u{feff}<?xml version=\"1.0\" encoding=\"iso-8859-1\"?>\n<!DOCTYPE nzb PUBLIC \"-//newzBin//DTD NZB 1.1//EN\" \"http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd\">\n<nzb></nzb>";
        assert_eq!(strip_headers(bom_nzb).unwrap(), "<nzb></nzb>");
        assert!(parse_document(bom_nzb).is_ok());
    }

    #[test]
    fn test_strip_headers_with_comments() {
        let nzb = r#"
        <?xml version="1.0" encoding="iso-8859-1"?>
        <!-- generated by indexer -->
        <!---->
        <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
        <!-- trailing comment -->
        <nzb></nzb>
        "#;
        assert_eq!(strip_headers(nzb).unwrap(), "<nzb></nzb>");
        assert!(parse_document(nzb).is_ok());

        for bad_comment in ["<!--><nzb></nzb>", "<!-- a -- b --><nzb></nzb>", "<!-----><nzb></nzb>"] {
            assert_eq!(strip_headers(bad_comment).unwrap(), bad_comment);
            assert!(matches!(parse_document(bad_comment), Err(NzbParseError::XmlSyntax(_))));
        }
        assert_eq!(strip_headers("<!-- unclosed 🦀").unwrap(), "<!-- unclosed 🦀");
    }

    #[rstest]
    #[case(r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><nzb></nzb>"#)]
    #[case(r#"<?xml version='1.0' standalone='no'?><nzb></nzb>"#)]
    fn test_strip_headers_accepts_valid_xml_declaration(#[case] input: &str) {
        assert_eq!(strip_headers(input).unwrap(), "<nzb></nzb>");
    }

    #[rstest]
    #[case::empty(r#"<?xml?><nzb></nzb>"#)]
    #[case::xml_stylesheet(r#"<?xml-stylesheet type="text/xsl"?><nzb></nzb>"#)]
    #[case::uppercase(r#"<?XML version="1.0"?><nzb></nzb>"#)]
    #[case::duplicate(r#"<?xml version="1.0"?><?xml version="1.0"?><nzb></nzb>"#)]
    #[case::after_comment(r#"<!-- comment --><?xml version="1.0"?><nzb></nzb>"#)]
    #[case::junk(r#"<?xml ??? ?><nzb></nzb>"#)]
    #[case::bad_version(r#"<?xml version="9.9"?><nzb></nzb>"#)]
    #[case::empty_encoding(r#"<?xml version="1.0" encoding=""?><nzb></nzb>"#)]
    #[case::bad_encoding(r#"<?xml version="1.0" encoding="??? 🦀"?><nzb></nzb>"#)]
    #[case::unknown_attr(r#"<?xml version="1.0" foo="bar"?><nzb></nzb>"#)]
    #[case::bad_standalone(r#"<?xml version="1.0" standalone="maybe"?><nzb></nzb>"#)]
    #[case::unicode_ws("<?xml version\u{00a0}=\u{00a0}\"1.0\"?><nzb></nzb>")]
    #[case::form_feed("<?xml\x0cversion=\"1.0\"?><nzb></nzb>")]
    #[case::unclosed(r#"<?xml version="1.0" unclosed"#)]
    fn test_strip_headers_rejects_invalid_xml_declaration(#[case] input: &str) {
        assert_eq!(strip_headers(input), Err(NzbParseError::InvalidXmlDeclaration));
        assert_eq!(parse_document(input).unwrap_err(), NzbParseError::InvalidXmlDeclaration);
    }

    #[rstest]
    #[case::nzb_1_0(
        r#"<!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.0//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.0.dtd"><nzb></nzb>"#
    )]
    #[case::nzb_1_1_https(
        r#"<!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "https://www.newzbin.com/DTD/nzb/nzb-1.1.dtd"><nzb></nzb>"#
    )]
    #[case::public_with_brackets_and_gt(
        r#"<!DOCTYPE nzb PUBLIC "-//foo>bar[baz//" "http://example.com/a>b.dtd"><nzb></nzb>"#
    )]
    #[case::system_single_quotes(r#"<!DOCTYPE nzb SYSTEM 'http://example.com/nzb.dtd'><nzb></nzb>"#)]
    #[case::bare(r#"<!DOCTYPE nzb><nzb></nzb>"#)]
    #[case::bare_with_trailing_ws(r#"<!DOCTYPE nzb   ><nzb></nzb>"#)]
    fn test_strip_headers_accepts_valid_doctype(#[case] input: &str) {
        assert_eq!(strip_headers(input).unwrap(), "<nzb></nzb>");
        assert!(parse_document(input).is_ok());
    }

    #[rstest]
    #[case::bracket_block(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE nzb [\n    <!ELEMENT nzb ANY>\n    <!ENTITY x \"a]b>c\">\n]>\n<nzb></nzb>"
    )]
    #[case::non_nzb(r#"<!DOCTYPE html><nzb></nzb>"#)]
    #[case::prefix_trick(r#"<!DOCTYPE nzbfoo><nzb></nzb>"#)]
    #[case::duplicate(r#"<!DOCTYPE nzb><!DOCTYPE nzb><nzb></nzb>"#)]
    #[case::junk(r#"<!DOCTYPE nzb ???!!!><nzb></nzb>"#)]
    #[case::incomplete_public(r#"<!DOCTYPE nzb PUBLIC "only-one"><nzb></nzb>"#)]
    #[case::extra_literal(r#"<!DOCTYPE nzb PUBLIC "a" "b" "c"><nzb></nzb>"#)]
    #[case::no_ws_between_public_strings(r#"<!DOCTYPE nzb PUBLIC "a""b"><nzb></nzb>"#)]
    #[case::lowercase_doctype(r#"<!doctype nzb><nzb></nzb>"#)]
    #[case::uppercase_nzb(r#"<!DOCTYPE NZB><nzb></nzb>"#)]
    #[case::lowercase_public(r#"<!DOCTYPE nzb public "a" "b"><nzb></nzb>"#)]
    #[case::lowercase_system(r#"<!DOCTYPE nzb system "a"><nzb></nzb>"#)]
    #[case::form_feed("<!DOCTYPE\x0cnzb><nzb></nzb>")]
    #[case::nul_in_system_quote("<!DOCTYPE nzb SYSTEM \"a\x00b\"><nzb></nzb>")]
    #[case::form_feed_in_public_quote("<!DOCTYPE nzb PUBLIC \"a\x0cb\" \"c\"><nzb></nzb>")]
    #[case::unclosed_bracket_block(r#"<!DOCTYPE nzb [ <!ELEMENT nzb ANY>"#)]
    #[case::unclosed_comment_in_bracket_block("<!DOCTYPE nzb [ <!-- unclosed 🦀 ]>")]
    #[case::unclosed_quote("<!DOCTYPE nzb \"unclosed 🦀")]
    fn test_strip_headers_rejects_invalid_doctype(#[case] input: &str) {
        assert_eq!(strip_headers(input), Err(NzbParseError::InvalidDoctype));
        assert_eq!(parse_document(input).unwrap_err(), NzbParseError::InvalidDoctype);
    }

    #[rstest]
    #[case::leading_form_feed("\x0c<?xml version=\"1.0\"?><nzb></nzb>")]
    #[case::form_feed_before_root("<?xml version=\"1.0\"?>\x0c<nzb></nzb>")]
    #[case::nul_in_comment("<!-- \x00 --><nzb></nzb>")]
    #[case::form_feed_in_comment("<!-- \x0c --><nzb></nzb>")]
    #[case::stray_tag(r#"<?foo bar?><nzb></nzb>"#)]
    #[case::stray_tag_after_xml_decl(r#"<?xml version="1.0"?><?foo bar?><nzb></nzb>"#)]
    #[case::stray_tag_before_doctype(r#"<?foo bar?><!DOCTYPE nzb><nzb></nzb>"#)]
    fn test_parse_document_rejects_form_feed_and_stray_header_tags(#[case] input: &str) {
        let err = parse_document(input).unwrap_err();
        assert!(matches!(err, NzbParseError::XmlSyntax(ref msg) if !msg.contains("DTD")));
    }
}
