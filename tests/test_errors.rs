use std::io;
use std::path::{Path, PathBuf};

use nzb_rs::{FileAttributeKind, Nzb, NzbFromFileError, NzbParseError};

fn get_file(name: &str) -> PathBuf {
    PathBuf::new()
        .join(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("nzbs")
        .join(name)
}

#[test]
fn test_invalid_xml() {
    let invalid_xml = r#"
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
    "#;

    let nzb = Nzb::parse(invalid_xml);
    assert!(nzb.is_err());
    assert_eq!(
        nzb.unwrap_err(),
        NzbParseError::XmlSyntax("the root node was opened but never closed".to_string())
    )
}

#[test]
fn test_valid_xml_but_invalid_nzb() {
    let valid_xml_but_invalid_nzb = r#"
    <?xml version="1.0" encoding="iso-8859-1" ?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <head>
            <meta type="title">Your File!</meta>
        </head>
        <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="1071674882" subject="Here's your file!  abc-mr2a.r01 (1/2)">
            <groups>
                <group>alt.binaries.newzbin</group>
                <group>alt.binaries.mojo</group>
            </groups>
        </file>
    </nzb>
    "#;

    let nzb = Nzb::parse(valid_xml_but_invalid_nzb);
    assert!(nzb.is_err());
    assert_eq!(nzb.unwrap_err(), NzbParseError::MissingSegments { index: 0 })
}

#[test]
fn test_malformed_files() {
    let file = get_file("malformed_files.nzb");
    let nzb = Nzb::from_file(&file);
    assert!(nzb.is_err());

    let error = nzb.unwrap_err();
    assert_eq!(error.path(), file);

    match error {
        NzbFromFileError::Parse { path, source } => {
            assert_eq!(path, file);
            assert_eq!(source, NzbParseError::MissingFiles);
        }
        _ => panic!("expected Parse error, got {error:?}"),
    }
}

#[test]
fn test_malformed_files2() {
    let file = get_file("malformed_files2.nzb");
    let nzb = Nzb::from_file(&file);
    assert!(nzb.is_err());

    let error = nzb.unwrap_err();
    assert_eq!(error.path(), file);

    match error {
        NzbFromFileError::Parse { path, source } => {
            assert_eq!(path, file);
            assert_eq!(source, NzbParseError::MissingGroups { index: 0 });
        }
        _ => panic!("expected Parse error, got {error:?}"),
    }
}

#[test]
fn test_malformed_groups() {
    let file = get_file("malformed_groups.nzb");
    let nzb = Nzb::from_file(&file);
    assert!(nzb.is_err());

    let error = nzb.unwrap_err();
    assert_eq!(error.path(), file);

    match error {
        NzbFromFileError::Parse { path, source } => {
            assert_eq!(path, file);
            assert_eq!(source, NzbParseError::MissingGroups { index: 0 });
        }
        _ => panic!("expected Parse error, got {error:?}"),
    }
}

#[test]
fn test_malformed_segments() {
    let file = get_file("malformed_segments.nzb");
    let nzb = Nzb::from_file(&file);
    assert!(nzb.is_err());

    let error = nzb.unwrap_err();
    assert_eq!(error.path(), file);

    match error {
        NzbFromFileError::Parse { path, source } => {
            assert_eq!(path, file);
            assert_eq!(source, NzbParseError::MissingSegments { index: 0 });
        }
        _ => panic!("expected Parse error, got {error:?}"),
    }
}

#[cfg(feature = "gzip")]
#[test]
fn test_bad_gzip_file() {
    let file = get_file("invalid_gzipped_nzb.nzb.gz");
    let nzb = Nzb::from_file(&file);
    assert!(nzb.is_err());

    let error = nzb.unwrap_err();
    assert_eq!(error.path(), file);

    match error {
        NzbFromFileError::Gzip { path, source } => {
            assert_eq!(path, file);
            assert!(matches!(
                source.kind(),
                io::ErrorKind::InvalidInput | io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
            ));
        }
        _ => panic!("expected Gzip error, got {error:?}"),
    }
}

#[cfg(not(feature = "gzip"))]
#[test]
fn test_gzip_unsupported_file() {
    let file = get_file("spec_example.nzb.gz");
    let error = Nzb::from_file(&file).unwrap_err();
    assert_eq!(error.path(), file);
    assert!(matches!(error, NzbFromFileError::GzipUnsupported { path } if path == file));
}

#[test]
fn test_bad_nzb_file() {
    let file = get_file("invalid_bytes.nzb");
    let nzb = Nzb::from_file(&file);
    assert!(nzb.is_err());

    let error = nzb.unwrap_err();
    assert_eq!(error.path(), file);

    match error {
        NzbFromFileError::Utf8 { path, .. } => {
            assert_eq!(path, file);
        }
        _ => panic!("expected Utf8 error, got {error:?}"),
    }
}

#[test]
fn test_non_existent_file() {
    for missing in ["i dont exist", "i dont exist.nzb.gz"] {
        let error = Nzb::from_file(missing).unwrap_err();
        assert_eq!(error.path(), Path::new(missing));

        match error {
            NzbFromFileError::Io { path, source } => {
                assert_eq!(source.kind(), io::ErrorKind::NotFound);
                assert_eq!(path, Path::new(missing));
            }
            _ => panic!("expected Io error, got {error:?}"),
        }
    }
}

#[test]
fn test_file_with_missing_poster() {
    let no_poster = r#"
    <?xml version="1.0" encoding="iso-8859-1" ?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <head>
            <meta type="title">Your File!</meta>
            <meta type="password">secret</meta>
            <meta type="tag">HD</meta>
            <meta type="category">TV</meta>
        </head>
        <file date="1071674882" subject="Here's your file!  abc-mr2a.r01 (1/2)">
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
    "#
    .trim();

    let nzb = Nzb::parse(no_poster);
    assert_eq!(
        nzb.unwrap_err(),
        NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Poster,
            index: 0,
        }
    );
}

#[test]
fn test_file_with_bad_date() {
    let bad_date = r#"
    <?xml version="1.0" encoding="iso-8859-1" ?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <head>
            <meta type="title">Your File!</meta>
            <meta type="password">secret</meta>
            <meta type="tag">HD</meta>
            <meta type="category">TV</meta>
        </head>
        <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="blah" subject="Here's your file!  abc-mr2a.r01 (1/2)">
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

    let nzb = Nzb::parse(bad_date);
    assert_eq!(
        nzb.unwrap_err(),
        NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Date,
            index: 0,
        }
    );
}

#[test]
fn test_file_with_missing_subject() {
    let no_subject = r#"
    <?xml version="1.0" encoding="iso-8859-1" ?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <head>
            <meta type="title">Your File!</meta>
            <meta type="password">secret</meta>
            <meta type="tag">HD</meta>
            <meta type="category">TV</meta>
        </head>
        <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="1071674882">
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
    "#
    .trim();

    let nzb = Nzb::parse(no_subject);
    assert_eq!(
        nzb.unwrap_err(),
        NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Subject,
            index: 0,
        }
    );
}

#[test]
fn test_nzb_with_only_par2_files() {
    let nzb = r#"
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <file poster="Joe Bloggs &lt;bloggs@nowhere.example&gt;" date="1590927494" subject="[1/1] - &quot;[Baz] Foobar - 09 (1080p) [0000BEEF].par2&quot; yEnc (1/1) 388">
            <groups>
                <group>alt.binaries.boneless</group>
            </groups>
            <segments>
                <segment bytes="581" number="1">MtUwAvUsIaGzDhHhJgXsXaFv-1690927494721@nyuu</segment>
            </segments>
        </file>
    </nzb>
    "#
    .trim();

    let nzb = Nzb::parse(nzb);

    assert!(nzb.is_err());
    assert_eq!(nzb.unwrap_err(), NzbParseError::OnlyPar2Files);
}

#[test]
fn test_invalid_root_element() {
    let cases = [
        r#"
        <html>
            <body>not an nzb</body>
        </html>
        "#,
        r#"
        <rss>
            <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                <groups>
                    <group>alt.binaries.test</group>
                </groups>
                <segments>
                    <segment bytes="100" number="1">id@example</segment>
                </segments>
            </file>
        </rss>
        "#,
        r#"
        <NZB>
            <file poster="poster" date="1071674882" subject="&quot;movie.mkv&quot;">
                <groups>
                    <group>alt.binaries.test</group>
                </groups>
                <segments>
                    <segment bytes="100" number="1">id@example</segment>
                </segments>
            </file>
        </NZB>
        "#,
    ];

    for xml in cases {
        assert_eq!(Nzb::parse(xml).unwrap_err(), NzbParseError::InvalidRootElement);
    }
}

#[test]
fn test_file_error_reports_index() {
    let missing_groups = r#"
    <nzb>
        <file poster="poster" date="1071674882" subject="&quot;first.mkv&quot;">
            <groups>
                <group>alt.binaries.test</group>
            </groups>
            <segments>
                <segment bytes="100" number="1">id1@example</segment>
            </segments>
        </file>
        <file poster="poster" date="1071674882" subject="&quot;second.mkv&quot;">
            <segments>
                <segment bytes="100" number="1">id2@example</segment>
            </segments>
        </file>
    </nzb>
    "#;
    assert_eq!(
        Nzb::parse(missing_groups).unwrap_err(),
        NzbParseError::MissingGroups { index: 1 }
    );

    let missing_segments = r#"
    <nzb>
        <file poster="poster" date="1071674882" subject="&quot;first.mkv&quot;">
            <groups>
                <group>alt.binaries.test</group>
            </groups>
            <segments>
                <segment bytes="100" number="1">id1@example</segment>
            </segments>
        </file>
        <file poster="poster" date="1071674882" subject="&quot;second.mkv&quot;">
            <groups>
                <group>alt.binaries.test</group>
            </groups>
        </file>
    </nzb>
    "#;
    assert_eq!(
        Nzb::parse(missing_segments).unwrap_err(),
        NzbParseError::MissingSegments { index: 1 }
    );

    let missing_subject = r#"
    <nzb>
        <file poster="poster" date="1071674882" subject="&quot;first.mkv&quot;">
            <groups>
                <group>alt.binaries.test</group>
            </groups>
            <segments>
                <segment bytes="100" number="1">id1@example</segment>
            </segments>
        </file>
        <file poster="poster" date="1071674882">
            <groups>
                <group>alt.binaries.test</group>
            </groups>
            <segments>
                <segment bytes="100" number="1">id2@example</segment>
            </segments>
        </file>
    </nzb>
    "#;
    assert_eq!(
        Nzb::parse(missing_subject).unwrap_err(),
        NzbParseError::InvalidFileAttribute {
            kind: FileAttributeKind::Subject,
            index: 1,
        }
    );
}

#[test]
fn test_invalid_xml_declaration() {
    let cases = [
        r#"
        <?xml?>
        <nzb></nzb>
        "#,
        r#"
        <?xml version="1.0" foo="bar"?>
        <nzb></nzb>
        "#,
    ];

    for case in cases {
        assert_eq!(Nzb::parse(case).unwrap_err(), NzbParseError::InvalidXmlDeclaration);
    }
}

#[test]
fn test_invalid_doctype() {
    let cases = [
        r#"
        <!DOCTYPE nzb [ <!ELEMENT nzb ANY> ]>
        <nzb></nzb>
        "#,
        r#"
        <!DOCTYPE html>
        <nzb></nzb>
        "#,
    ];

    for case in cases {
        assert_eq!(Nzb::parse(case).unwrap_err(), NzbParseError::InvalidDoctype);
    }
}
