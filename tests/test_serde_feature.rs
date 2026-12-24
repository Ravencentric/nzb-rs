#![cfg(feature = "serde")]
use std::path::PathBuf;

use nzb_rs::Nzb;
use rstest::rstest;

fn get_file(name: &str) -> PathBuf {
    PathBuf::new()
        .join(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("nzbs")
        .join(name)
}

#[rstest]
#[case::spec_example_nzb(get_file("spec_example.nzb"))]
#[cfg_attr(feature = "gzip", case::spec_example_nzb_gz(get_file("spec_example.nzb.gz")))]
fn test_serde_feature(#[case] nzb_file: PathBuf) {
    let original = Nzb::from_file(nzb_file).unwrap();
    let serialized = serde_json::to_string(&original).unwrap();
    let nzb = serde_json::from_str(&serialized).unwrap();
    assert_eq!(original, nzb);
}

#[rstest]
#[case::valid_nzb_with_bad_segments(get_file("valid_nzb_with_bad_segments.nzb"))]
#[cfg_attr(
    feature = "gzip",
    case::valid_nzb_with_bad_segments_gz(get_file("valid_nzb_with_bad_segments.nzb.gz"))
)]
fn test_valid_nzb_with_one_missing_segment(#[case] nzb_file: PathBuf) {
    let original = Nzb::from_file(nzb_file).unwrap();
    let serialized = serde_json::to_string(&original).unwrap();
    let nzb = serde_json::from_str(&serialized).unwrap();
    assert_eq!(original, nzb);
}

#[test]
fn test_serde_rejects_invalid_nzb() {
    let empty_files = r#"{
        "files": []
    }"#;
    assert!(serde_json::from_str::<Nzb>(empty_files).is_err());

    let only_par2 = r#"{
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
    }"#;
    assert!(serde_json::from_str::<Nzb>(only_par2).is_err());
}

#[test]
fn test_serde_borrowed_views() {
    let nzb = Nzb::from_file(get_file("valid_nzb_with_bad_segments.nzb")).unwrap();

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

    let complete = Nzb::from_file(get_file("spec_example.nzb")).unwrap();
    assert_eq!(serde_json::to_string(&complete.par2()).unwrap(), "[]");
    assert_eq!(
        serde_json::to_string(&complete.files().primary().segments().gaps()).unwrap(),
        "[]"
    );
}
