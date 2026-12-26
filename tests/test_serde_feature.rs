#![cfg(feature = "serde")]

mod common;

use common::Fixture;
use nzb_rs::Nzb;
use rstest::rstest;

#[rstest]
#[case::spec_example_plain("spec_example.nzb")]
#[cfg_attr(feature = "gzip", case::spec_example_gzip("spec_example.nzb.gz"))]
#[case::bad_segments_plain("valid_nzb_with_bad_segments.nzb")]
#[cfg_attr(feature = "gzip", case::bad_segments_gzip("valid_nzb_with_bad_segments.nzb.gz"))]
fn test_serde_roundtrip(#[case] name: &str) {
    let original = Fixture::new(name).parse();
    let serialized = serde_json::to_string(&original).unwrap();
    let deserialized: Nzb = serde_json::from_str(&serialized).unwrap();
    assert_eq!(original, deserialized);
}

#[rstest]
#[case::empty_files(
    r#"{
        "files": []
    }"#
)]
#[case::only_par2(
    r#"{
        "files": [
            {
                "poster": "poster",
                "posted_at": "2024-01-28T10:38:28Z",
                "subject": "\"movie.par2\"",
                "groups": ["alt.binaries.test"],
                "segments": [
                    {
                        "number": 1,
                        "size": 100,
                        "message_id": "id@example"
                    }
                ]
            }
        ]
    }"#
)]
fn test_serde_rejects_invalid_nzb(#[case] json: &str) {
    assert!(serde_json::from_str::<Nzb>(json).is_err());
}

#[test]
fn test_serde_borrowed_views() {
    let nzb = Fixture::new("valid_nzb_with_bad_segments.nzb").parse();

    assert_eq!(
        serde_json::to_string(&nzb.files()).unwrap(),
        serde_json::to_string(nzb.files().as_slice()).unwrap()
    );
    assert_eq!(
        serde_json::to_string(&nzb.par2()).unwrap(),
        serde_json::to_string(nzb.par2().as_slice()).unwrap()
    );

    let primary = nzb.files().primary();
    assert_eq!(
        serde_json::to_string(&primary.path().unwrap()).unwrap(),
        r#""Big Buck Bunny - S01E01.mkv""#
    );
    assert_eq!(
        serde_json::to_string(&primary.segments()).unwrap(),
        serde_json::to_string(primary.segments().as_slice()).unwrap()
    );
    assert_eq!(
        serde_json::to_string(&primary.segments().gaps()).unwrap(),
        r#"[{"start":11,"last":13}]"#
    );

    let complete = Fixture::new("spec_example.nzb").parse();
    assert_eq!(serde_json::to_string(&complete.par2()).unwrap(), "[]");
    assert_eq!(
        serde_json::to_string(&complete.files().primary().segments().gaps()).unwrap(),
        "[]"
    );
}
