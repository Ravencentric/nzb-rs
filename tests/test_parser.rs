mod common;

use std::path::PathBuf;

use nzb_rs::{File, Nzb, Segment, Timestamp};
use rstest::rstest;

#[rstest]
#[case::plain(common::fixture("spec_example.nzb"))]
#[cfg_attr(feature = "gzip", case::gzip(common::fixture("spec_example.nzb.gz")))]
fn test_spec_example(#[case] nzb_file: PathBuf) {
    let nzb = Nzb::from_file(nzb_file).unwrap();
    assert_eq!(nzb.meta().title(), Some("Your File!"));
    assert_eq!(nzb.meta().passwords(), ["secret"]);
    assert_eq!(nzb.meta().tags(), ["HD"]);
    assert_eq!(nzb.meta().category(), Some("TV"));
    assert_eq!(nzb.entries().len(), 1);
    assert_eq!(nzb.files().len(), 1);
    assert!(nzb.par2().is_empty());
    assert!(nzb.files().is_rar());
    assert!(nzb.files().is_obfuscated());

    let path = nzb.files().primary().path().unwrap();
    assert_eq!(path.name(), "abc-mr2a.r01");
    assert_eq!(path.stem(), "abc-mr2a");
    assert_eq!(path.extension(), Some("r01"));
    assert!(nzb.files().primary().has_extension("r01"));
    assert!(nzb.files().primary().has_extension(".R01"));
    assert!(!nzb.files().primary().has_extension("..r01"));
    assert!(nzb.files().has_extension("r01"));
    assert!(nzb.files().has_extension(".R01"));
    assert!(!nzb.files().has_extension("..r01"));

    assert_eq!(
        nzb.files().primary().posted_at(),
        Timestamp::from_second(1_071_674_882).unwrap()
    );
    assert_eq!(nzb.size(), 106_895);
    assert_eq!(nzb.files().size(), 106_895);
    assert_eq!(nzb.files()[0].segments().len(), 2);
    assert!(nzb.files()[0].segments().gaps().is_empty());
    assert_eq!(
        nzb.files()[0].segments().as_slice(),
        [
            Segment::new(1, 102_394, "123456789abcdef@news.newzbin.com").unwrap(),
            Segment::new(2, 4_501, "987654321fedbca@news.newzbin.com").unwrap(),
        ]
    );
    assert_eq!(nzb.files()[0].groups(), ["alt.binaries.mojo", "alt.binaries.newzbin"]);
}

#[rstest]
#[case::plain(common::fixture("big_buck_bunny.nzb"))]
#[cfg_attr(feature = "gzip", case::gzip(common::fixture("big_buck_bunny.nzb.gz")))]
fn test_big_buck_bunny(#[case] nzb_file: PathBuf) {
    let nzb = Nzb::from_file(nzb_file).unwrap();
    assert!(nzb.meta().is_empty());

    assert_eq!(nzb.entries().len(), 5);
    assert_eq!(nzb.files().len(), 1);
    assert_eq!(nzb.par2().len(), 4);
    assert!(!nzb.files().is_rar());
    assert!(!nzb.files().is_obfuscated());
    assert!(!nzb.par2().is_empty());
    assert_eq!(nzb.size(), 22_704_889);
    assert_eq!(nzb.files().size(), 17_521_761);

    let path = nzb.files().primary().path().unwrap();
    assert_eq!(path.name(), "Big Buck Bunny - S01E01.mkv");
    assert_eq!(path.stem(), "Big Buck Bunny - S01E01");
    assert_eq!(path.extension(), Some("mkv"));
    assert!(nzb.files().primary().has_extension("mkv"));
    assert!(nzb.files().primary().has_extension(".MKv"));
    assert!(!nzb.files().primary().has_extension("..MKv"));
    assert!(nzb.files().has_extension("mkv"));
    assert!(nzb.files().has_extension(".MKv"));
    assert!(!nzb.files().has_extension("..MKv"));
    assert!(!nzb.files().has_extension("par2"));
    assert_eq!(
        nzb.files().primary().posted_at(),
        Timestamp::from_second(1_706_440_708).unwrap()
    );

    assert_eq!(
        nzb.entries().iter().map(File::subject).collect::<Vec<_>>(),
        [
            r#"[1/5] - "Big Buck Bunny - S01E01.mkv" yEnc (1/24) 16981056"#,
            r#"[2/5] - "Big Buck Bunny - S01E01.mkv.par2" yEnc (1/1) 920"#,
            r#"[3/5] - "Big Buck Bunny - S01E01.mkv.vol00+01.par2" yEnc (1/2) 717788"#,
            r#"[4/5] - "Big Buck Bunny - S01E01.mkv.vol01+02.par2" yEnc (1/3) 1434656"#,
            r#"[5/5] - "Big Buck Bunny - S01E01.mkv.vol03+04.par2" yEnc (1/5) 2869192"#,
        ]
    );

    assert_eq!(
        nzb.par2().iter().map(File::subject).collect::<Vec<_>>(),
        [
            r#"[2/5] - "Big Buck Bunny - S01E01.mkv.par2" yEnc (1/1) 920"#,
            r#"[3/5] - "Big Buck Bunny - S01E01.mkv.vol00+01.par2" yEnc (1/2) 717788"#,
            r#"[4/5] - "Big Buck Bunny - S01E01.mkv.vol01+02.par2" yEnc (1/3) 1434656"#,
            r#"[5/5] - "Big Buck Bunny - S01E01.mkv.vol03+04.par2" yEnc (1/5) 2869192"#,
        ]
    );

    assert_eq!(
        nzb.names().collect::<Vec<_>>(),
        [
            "Big Buck Bunny - S01E01.mkv",
            "Big Buck Bunny - S01E01.mkv.par2",
            "Big Buck Bunny - S01E01.mkv.vol00+01.par2",
            "Big Buck Bunny - S01E01.mkv.vol01+02.par2",
            "Big Buck Bunny - S01E01.mkv.vol03+04.par2",
        ]
    );
    assert_eq!(nzb.files().names().collect::<Vec<_>>(), ["Big Buck Bunny - S01E01.mkv"]);
    assert_eq!(
        nzb.par2().names().collect::<Vec<_>>(),
        [
            "Big Buck Bunny - S01E01.mkv.par2",
            "Big Buck Bunny - S01E01.mkv.vol00+01.par2",
            "Big Buck Bunny - S01E01.mkv.vol01+02.par2",
            "Big Buck Bunny - S01E01.mkv.vol03+04.par2",
        ]
    );
    assert_eq!(nzb.posters().collect::<Vec<_>>(), ["John <nzb@nowhere.example>"]);
    assert_eq!(nzb.groups().collect::<Vec<_>>(), ["alt.binaries.boneless"]);
    assert_eq!(nzb.par2().size(), 5_183_128);
    assert_eq!(nzb.par2().percentage().floor(), 22.0);
    assert_eq!(
        nzb.files().primary(),
        &File::new(
            "John <nzb@nowhere.example>",
            Timestamp::from_second(1_706_440_708).unwrap(),
            r#"[1/5] - "Big Buck Bunny - S01E01.mkv" yEnc (1/24) 16981056"#,
            ["alt.binaries.boneless"],
            [
                Segment::new(1, 739_067, "9cacde4c986547369becbf97003fb2c5-9483514693959@example").unwrap(),
                Segment::new(2, 739_549, "70a3a038ce324e618e2751e063d6a036-7285710986748@example").unwrap(),
                Segment::new(3, 739_728, "a209875cefd44440aa91590508b48f5b-4625756912881@example").unwrap(),
                Segment::new(4, 739_664, "44057720ed4e45e4bce21d53249d03f8-8250738040266@example").unwrap(),
                Segment::new(5, 739_645, "cfc13d14583c484483aa49ac420bad27-9491395432062@example").unwrap(),
                Segment::new(6, 739_538, "5e90857531be401e9d0b632221fe2fb7-9854527985639@example").unwrap(),
                Segment::new(7, 739_708, "c33a2bba79494840a09d750b19d3b287-2550637855678@example").unwrap(),
                Segment::new(8, 739_490, "38006019d94f4ecc8f19c389c00f1ebe-7841585708380@example").unwrap(),
                Segment::new(9, 739_667, "b75a2425bef24fd5affb00dc3db789f6-7051027232703@example").unwrap(),
                Segment::new(10, 739_540, "79a027e3bfde458ea2bd0db1632fc84e-7270120407913@example").unwrap(),
                Segment::new(11, 739_657, "fb2bd74e1257487a9240ef0cf81765cc-7147741101314@example").unwrap(),
                Segment::new(12, 739_647, "d39ca8be78c34e3fa6f3211f1b397b3a-4725950858191@example").unwrap(),
                Segment::new(13, 739_668, "a4c15599055848dda1eff3b6b406fa78-8111735210252@example").unwrap(),
                Segment::new(14, 739_721, "2f1cec363ed24584b4127af86ac312ad-7204153818612@example").unwrap(),
                Segment::new(15, 739_740, "30ff3514896543a8ac91ec80346a5d40-9134304686352@example").unwrap(),
                Segment::new(16, 739_538, "1f75cfa20d884b5b972cfd2e9ebef249-8919850122587@example").unwrap(),
                Segment::new(17, 739_646, "8e22b0f973de4393a0a30ab094565316-6722799721412@example").unwrap(),
                Segment::new(18, 739_610, "faddf83650cc4de1a8bee68cffca40a1-5979589815618@example").unwrap(),
                Segment::new(19, 739_514, "6b8c23e43d4240da812b547babdc0423-6409257710918@example").unwrap(),
                Segment::new(20, 739_920, "802bd0dcef134ac690044e0a09fece60-8492061912475@example").unwrap(),
                Segment::new(21, 739_634, "efc4b3966a1f4b7787677e9e9a214727-5444471572012@example").unwrap(),
                Segment::new(22, 739_691, "247efca709114fd181bcaef0f487925f-4076317880026@example").unwrap(),
                Segment::new(23, 739_638, "665d9fc5edba4faca68ae835b702b4c7-9814601723860@example").unwrap(),
                Segment::new(24, 510_541, "962fddf3e07444988731b52aeaa9b2aa-1283919353788@example").unwrap(),
            ]
        )
        .unwrap()
    );
}

#[rstest]
#[case::plain(common::fixture("valid_nzb_with_bad_segments.nzb"))]
#[cfg_attr(feature = "gzip", case::gzip(common::fixture("valid_nzb_with_bad_segments.nzb.gz")))]
fn test_valid_nzb_with_bad_segments(#[case] nzb_file: PathBuf) {
    let nzb = Nzb::from_file(nzb_file).unwrap();

    // Same release as `big_buck_bunny` with segments 11-13 malformed and skipped.
    assert_eq!(nzb.entries().len(), 5);
    assert_eq!(nzb.size(), 20_485_917);
    assert_eq!(nzb.par2().size(), 5_183_128);
    assert_eq!(nzb.par2().percentage().floor(), 25.0);

    let segments = nzb.files().primary().segments();
    assert_eq!(segments.len(), 21);
    assert_eq!(segments[9].number(), 10);
    assert_eq!(segments[10].number(), 14);

    let gaps = segments.gaps();
    assert!(!gaps.is_empty());
    assert_eq!(gaps.total(), 3);
    assert_eq!(gaps.to_string(), "11-13");
    assert_eq!(
        gaps.iter().collect::<Vec<_>>(),
        [std::range::RangeInclusive::from(11..=13)]
    );
}

#[test]
fn test_bad_subject() {
    let nzb = Nzb::from_file(common::fixture("bad_subject.nzb")).unwrap();

    assert_eq!(nzb.files().primary().path(), None);
    assert!(!nzb.files().primary().is_par2());
    assert!(!nzb.files().primary().is_rar());
    assert!(!nzb.files().is_rar());
    assert!(nzb.par2().is_empty());
    assert!(nzb.files().is_obfuscated());
}

#[test]
fn test_non_standard_meta() {
    let nzb = Nzb::from_file(common::fixture("non_standard_meta.nzb")).unwrap();

    assert_eq!(nzb.meta().title(), None);
    assert_eq!(nzb.meta().category(), None);
    assert!(nzb.meta().passwords().is_empty());
    assert!(nzb.meta().tags().is_empty());
    assert_eq!(nzb.meta().extra("name"), ["Your File!"]);
    assert_eq!(nzb.meta().extra("badmeta1"), ["secret"]);
    assert_eq!(nzb.meta().extra("badmeta2"), ["HD"]);
    assert_eq!(nzb.meta().extra("badmeta3"), ["TV"]);
    assert_eq!(nzb.meta().extras().len(), 4);
}

#[rstest]
#[case::empty_head("no_meta.nzb")]
#[case::no_head("nzb_with_no_head.nzb")]
fn test_empty_meta(#[case] name: &str) {
    let nzb = Nzb::from_file(common::fixture(name)).unwrap();
    assert!(nzb.meta().is_empty());
}

#[test]
fn test_single_meta() {
    let nzb = Nzb::from_file(common::fixture("single_meta.nzb")).unwrap();

    assert_eq!(nzb.meta().title(), Some("title"));
    assert_eq!(nzb.meta().category(), None);
    assert!(nzb.meta().passwords().is_empty());
    assert!(nzb.meta().tags().is_empty());
}

#[rstest]
#[case::exact_half_split("one_rar_file.nzb")]
#[case::all_rar("multi_rar.nzb")]
fn test_rar_detection(#[case] name: &str) {
    let nzb = Nzb::from_file(common::fixture(name)).unwrap();

    assert!(nzb.files().iter().any(File::is_rar));
    assert!(nzb.files().is_rar());
    assert!(nzb.par2().is_empty());
}
