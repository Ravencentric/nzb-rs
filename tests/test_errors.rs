mod common;

use std::io;
use std::path::Path;

use common::Fixture;
use nzb_rs::{FileAttributeKind, Nzb, NzbFromFileError, NzbParseError};
use rstest::rstest;

#[test]
fn test_invalid_xml() {
    let invalid_xml = r#"
    <?xml version="1.0" encoding="iso-8859-1" ?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
            <groups>
                <group>alt.binaries.test</group>
            </groups>
            <segments>
                <segment bytes="100" number="1">id@example</segment>
            </segments>
        </file>
    "#;

    assert_eq!(
        Nzb::parse(invalid_xml).unwrap_err(),
        NzbParseError::InvalidXml("the root node was opened but never closed".to_string())
    );
}

#[rstest]
#[case::no_files("malformed_files.nzb", NzbParseError::MissingFiles)]
#[case::empty_file_element("malformed_files2.nzb", NzbParseError::MissingGroups { index: 0 })]
#[case::empty_group_element("malformed_groups.nzb", NzbParseError::MissingGroups { index: 0 })]
#[case::missing_segments_element("malformed_segments.nzb", NzbParseError::MissingSegments { index: 0 })]
fn test_malformed_nzb_files(#[case] name: &str, #[case] expected: NzbParseError) {
    let fixture = Fixture::new(name);
    let error = Nzb::from_file(fixture.path()).unwrap_err();
    assert_eq!(error.path(), fixture.path());

    match error {
        NzbFromFileError::Parse { path, source } => {
            assert_eq!(path, fixture.path());
            assert_eq!(source, expected);
        }
        other => panic!("expected Parse error, got {other:?}"),
    }
}

#[cfg(feature = "gzip")]
#[test]
fn test_bad_gzip_file() {
    let fixture = Fixture::new("invalid_gzipped_nzb.nzb.gz");
    let error = Nzb::from_file(fixture.path()).unwrap_err();
    assert_eq!(error.path(), fixture.path());

    match error {
        NzbFromFileError::Gzip { path, source } => {
            assert_eq!(path, fixture.path());
            assert!(matches!(
                source.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
            ));
        }
        other => panic!("expected Gzip error, got {other:?}"),
    }
}

#[cfg(not(feature = "gzip"))]
#[test]
fn test_gzip_unsupported_file() {
    let fixture = Fixture::new("spec_example.nzb.gz");
    let error = Nzb::from_file(fixture.path()).unwrap_err();
    assert_eq!(error.path(), fixture.path());
    assert!(matches!(error, NzbFromFileError::GzipUnsupported { path } if path == fixture.path()));
}

#[test]
fn test_invalid_utf8_file() {
    let fixture = Fixture::new("invalid_bytes.nzb");
    let error = Nzb::from_file(fixture.path()).unwrap_err();
    assert_eq!(error.path(), fixture.path());
    assert!(matches!(error, NzbFromFileError::Utf8 { path, .. } if path == fixture.path()));
}

#[rstest]
#[case::plain("i dont exist")]
#[case::gzip("i dont exist.nzb.gz")]
fn test_non_existent_file(#[case] missing: &str) {
    let error = Nzb::from_file(missing).unwrap_err();
    assert_eq!(error.path(), Path::new(missing));

    match error {
        NzbFromFileError::Io { path, source } => {
            assert_eq!(source.kind(), io::ErrorKind::NotFound);
            assert_eq!(path, Path::new(missing));
        }
        other => panic!("expected Io error, got {other:?}"),
    }
}

#[rstest]
#[case::missing_poster(r#"date="1071674882" subject="&quot;movie.mkv&quot;""#, FileAttributeKind::Poster)]
#[case::non_numeric_date(
    r#"poster="poster" date="blah" subject="&quot;movie.mkv&quot;""#,
    FileAttributeKind::Date
)]
#[case::missing_subject(r#"poster="poster" date="1071674882""#, FileAttributeKind::Subject)]
fn test_invalid_file_attribute(#[case] attrs: &str, #[case] kind: FileAttributeKind) {
    let xml = format!(
        r#"
        <nzb>
            <file {attrs}>
                <groups>
                    <group>alt.binaries.test</group>
                </groups>
                <segments>
                    <segment bytes="100" number="1">id@example</segment>
                </segments>
            </file>
        </nzb>
        "#
    );

    assert_eq!(
        Nzb::parse(&xml).unwrap_err(),
        NzbParseError::InvalidFileAttribute { kind, index: 0 }
    );
}

#[test]
fn test_nzb_with_only_par2_files() {
    let xml = r#"
    <nzb>
        <file poster="poster" date="1590927494" subject="[1/1] - &quot;movie.par2&quot; yEnc (1/1) 388">
            <groups>
                <group>alt.binaries.boneless</group>
            </groups>
            <segments>
                <segment bytes="581" number="1">id@example</segment>
            </segments>
        </file>
    </nzb>
    "#;

    assert_eq!(Nzb::parse(xml).unwrap_err(), NzbParseError::OnlyPar2Files);
}

#[rstest]
#[case::html("html")]
#[case::rss("rss")]
#[case::uppercase_nzb("NZB")]
fn test_invalid_root_element(#[case] root: &str) {
    let xml = format!(
        r#"
        <{root}>
            <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                <groups>
                    <group>alt.binaries.test</group>
                </groups>
                <segments>
                    <segment bytes="100" number="1">id@example</segment>
                </segments>
            </file>
        </{root}>
        "#
    );

    assert_eq!(Nzb::parse(&xml).unwrap_err(), NzbParseError::InvalidRootElement);
}

struct SecondFileErrorCase {
    xml: &'static str,
    expected: NzbParseError,
}

#[rstest]
#[case::missing_groups(SecondFileErrorCase {
    xml: r#"
    <file poster="poster" date="1071674882" subject="&quot;second.mkv&quot;">
        <segments>
            <segment bytes="100" number="1">id2@example</segment>
        </segments>
    </file>
    "#,
    expected: NzbParseError::MissingGroups { index: 1 },
})]
#[case::missing_segments(SecondFileErrorCase {
    xml: r#"
    <file poster="poster" date="1071674882" subject="&quot;second.mkv&quot;">
        <groups>
            <group>alt.binaries.test</group>
        </groups>
    </file>
    "#,
    expected: NzbParseError::MissingSegments { index: 1 },
})]
#[case::missing_subject(SecondFileErrorCase {
    xml: r#"
    <file poster="poster" date="1071674882">
        <groups>
            <group>alt.binaries.test</group>
        </groups>
        <segments>
            <segment bytes="100" number="1">id2@example</segment>
        </segments>
    </file>
    "#,
    expected: NzbParseError::InvalidFileAttribute {
        kind: FileAttributeKind::Subject,
        index: 1,
    },
})]
fn test_file_error_reports_index(#[case] case: SecondFileErrorCase) {
    let xml = format!(
        r#"
        <nzb>
            <file poster="poster" date="1071674882" subject="&quot;first.mkv&quot;">
                <groups>
                    <group>alt.binaries.test</group>
                </groups>
                <segments>
                    <segment bytes="100" number="1">id1@example</segment>
                </segments>
            </file>
            {}
        </nzb>
        "#,
        case.xml
    );

    assert_eq!(Nzb::parse(&xml).unwrap_err(), case.expected);
}

#[rstest]
#[case::empty(r#"<?xml?><nzb></nzb>"#)]
#[case::unknown_attr(r#"<?xml version="1.0" foo="bar"?><nzb></nzb>"#)]
fn test_invalid_xml_declaration(#[case] input: &str) {
    assert_eq!(Nzb::parse(input).unwrap_err(), NzbParseError::InvalidXmlDeclaration);
}

#[rstest]
#[case::non_nzb(r#"<!DOCTYPE html><nzb></nzb>"#)]
#[case::bracket_block(
    r#"
    <!DOCTYPE nzb [
        <!ELEMENT nzb ANY>
    ]>
    <nzb></nzb>
    "#
)]
fn test_invalid_doctype(#[case] input: &str) {
    assert_eq!(Nzb::parse(input).unwrap_err(), NzbParseError::InvalidDoctype);
}
