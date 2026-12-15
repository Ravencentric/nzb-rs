use std::{path::PathBuf, vec};

use jiff::Timestamp;
use nzb_rs::{File, Nzb, Segment};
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
fn test_spec_example(#[case] nzb_file: PathBuf) {
    let nzb = Nzb::from_file(nzb_file).unwrap();
    assert_eq!(nzb.meta().title(), Some("Your File!"));
    assert_eq!(nzb.meta().passwords(), vec!["secret"]);
    assert_eq!(nzb.meta().tags(), vec!["HD"]);
    assert_eq!(nzb.meta().category(), Some("TV"));
    assert_eq!(nzb.entries().len(), 1);
    assert_eq!(nzb.files().len(), 1);
    assert!(nzb.par2().is_empty());
    assert!(nzb.files().is_rar());
    assert!(nzb.files().is_obfuscated());
    assert_eq!(nzb.files().primary().name(), Some("abc-mr2a.r01"));
    assert_eq!(nzb.files().primary().stem(), Some("abc-mr2a"));
    assert_eq!(nzb.files().primary().extension(), Some("r01"));
    assert!(nzb.files().primary().has_extension("r01"));
    assert!(nzb.files().primary().has_extension(".R01"));
    assert!(!nzb.files().primary().has_extension("..r01"));
    assert!(nzb.files().has_extension("r01"));
    assert!(nzb.files().has_extension(".R01"));
    assert!(!nzb.files().has_extension("..r01"));
    assert_eq!(
        nzb.files().primary().posted_at(),
        Timestamp::from_second(1071674882).unwrap()
    );
    assert_eq!(nzb.size(), 106_895);
    assert_eq!(nzb.files().size(), 106_895);
    assert_eq!(nzb.files()[0].segments().len(), 2);
    assert!(nzb.files()[0].segments().gaps().is_empty());
    assert_eq!(
        nzb.files()[0].segments().as_slice(),
        [
            Segment::new(102_394, 1, "123456789abcdef@news.newzbin.com").unwrap(),
            Segment::new(4_501, 2, "987654321fedbca@news.newzbin.com").unwrap(),
        ]
    );
    assert_eq!(
        nzb.files()[0].groups(),
        ["alt.binaries.mojo".to_string(), "alt.binaries.newzbin".to_string()]
    );
}

#[rstest]
#[case::big_buck_bunny_nzb(get_file("big_buck_bunny.nzb"))]
#[cfg_attr(feature = "gzip", case::big_buck_bunny_nzb_gz(get_file("big_buck_bunny.nzb.gz")))]
fn test_big_buck_bunny(#[case] nzb_file: PathBuf) {
    let nzb = Nzb::from_file(nzb_file).unwrap();
    assert_eq!(nzb.meta().title(), None);
    assert!(nzb.meta().passwords().is_empty());
    assert!(nzb.meta().tags().is_empty());
    assert_eq!(nzb.meta().category(), None);

    assert_eq!(nzb.entries().len(), 5);
    assert_eq!(nzb.files().len(), 1);
    assert_eq!(nzb.par2().len(), 4);
    assert!(!nzb.files().is_rar());
    assert!(!nzb.files().is_obfuscated());
    assert!(!nzb.par2().is_empty());
    assert_eq!(nzb.size(), 22_704_889);
    assert_eq!(nzb.files().size(), 17_521_761);
    assert_eq!(nzb.files().primary().name(), Some("Big Buck Bunny - S01E01.mkv"));
    assert_eq!(nzb.files().primary().stem(), Some("Big Buck Bunny - S01E01"));
    assert_eq!(nzb.files().primary().extension(), Some("mkv"));
    assert!(nzb.files().primary().has_extension("mkv"));
    assert!(nzb.files().primary().has_extension(".MKv"));
    assert!(!nzb.files().primary().has_extension("..MKv"));
    assert!(nzb.files().has_extension("mkv"));
    assert!(nzb.files().has_extension(".MKv"));
    assert!(!nzb.files().has_extension("..MKv"));
    assert!(!nzb.files().has_extension("par2"));
    assert_eq!(
        nzb.files().primary().posted_at(),
        Timestamp::from_second(1706440708).unwrap()
    );

    assert_eq!(
        nzb.entries().iter().map(|f| f.subject()).collect::<Vec<_>>(),
        vec![
            "[1/5] - \"Big Buck Bunny - S01E01.mkv\" yEnc (1/24) 16981056",
            "[2/5] - \"Big Buck Bunny - S01E01.mkv.par2\" yEnc (1/1) 920",
            "[3/5] - \"Big Buck Bunny - S01E01.mkv.vol00+01.par2\" yEnc (1/2) 717788",
            "[4/5] - \"Big Buck Bunny - S01E01.mkv.vol01+02.par2\" yEnc (1/3) 1434656",
            "[5/5] - \"Big Buck Bunny - S01E01.mkv.vol03+04.par2\" yEnc (1/5) 2869192"
        ]
    );

    assert_eq!(
        nzb.par2().iter().map(|f| f.subject()).collect::<Vec<_>>(),
        vec![
            "[2/5] - \"Big Buck Bunny - S01E01.mkv.par2\" yEnc (1/1) 920",
            "[3/5] - \"Big Buck Bunny - S01E01.mkv.vol00+01.par2\" yEnc (1/2) 717788",
            "[4/5] - \"Big Buck Bunny - S01E01.mkv.vol01+02.par2\" yEnc (1/3) 1434656",
            "[5/5] - \"Big Buck Bunny - S01E01.mkv.vol03+04.par2\" yEnc (1/5) 2869192"
        ]
    );

    assert_eq!(
        nzb.names().collect::<Vec<_>>(),
        vec![
            "Big Buck Bunny - S01E01.mkv",
            "Big Buck Bunny - S01E01.mkv.par2",
            "Big Buck Bunny - S01E01.mkv.vol00+01.par2",
            "Big Buck Bunny - S01E01.mkv.vol01+02.par2",
            "Big Buck Bunny - S01E01.mkv.vol03+04.par2"
        ]
    );
    assert_eq!(
        nzb.files().names().collect::<Vec<_>>(),
        vec!["Big Buck Bunny - S01E01.mkv"]
    );
    assert_eq!(
        nzb.par2().names().collect::<Vec<_>>(),
        vec![
            "Big Buck Bunny - S01E01.mkv.par2",
            "Big Buck Bunny - S01E01.mkv.vol00+01.par2",
            "Big Buck Bunny - S01E01.mkv.vol01+02.par2",
            "Big Buck Bunny - S01E01.mkv.vol03+04.par2"
        ]
    );
    assert_eq!(nzb.posters().collect::<Vec<_>>(), vec!["John <nzb@nowhere.example>"]);
    assert_eq!(nzb.groups().collect::<Vec<_>>(), vec!["alt.binaries.boneless"]);
    assert_eq!(nzb.par2().size(), 5_183_128);
    assert_eq!(nzb.par2().percentage().floor(), 22.0);
    assert_eq!(
        nzb.files().primary(),
        &File::new(
            "John <nzb@nowhere.example>",
            Timestamp::from_second(1706440708).unwrap(),
            r#"[1/5] - "Big Buck Bunny - S01E01.mkv" yEnc (1/24) 16981056"#,
            vec!["alt.binaries.boneless"],
            vec![
                Segment::new(739067, 1, "9cacde4c986547369becbf97003fb2c5-9483514693959@example").unwrap(),
                Segment::new(739549, 2, "70a3a038ce324e618e2751e063d6a036-7285710986748@example").unwrap(),
                Segment::new(739728, 3, "a209875cefd44440aa91590508b48f5b-4625756912881@example").unwrap(),
                Segment::new(739664, 4, "44057720ed4e45e4bce21d53249d03f8-8250738040266@example").unwrap(),
                Segment::new(739645, 5, "cfc13d14583c484483aa49ac420bad27-9491395432062@example").unwrap(),
                Segment::new(739538, 6, "5e90857531be401e9d0b632221fe2fb7-9854527985639@example").unwrap(),
                Segment::new(739708, 7, "c33a2bba79494840a09d750b19d3b287-2550637855678@example").unwrap(),
                Segment::new(739490, 8, "38006019d94f4ecc8f19c389c00f1ebe-7841585708380@example").unwrap(),
                Segment::new(739667, 9, "b75a2425bef24fd5affb00dc3db789f6-7051027232703@example").unwrap(),
                Segment::new(739540, 10, "79a027e3bfde458ea2bd0db1632fc84e-7270120407913@example").unwrap(),
                Segment::new(739657, 11, "fb2bd74e1257487a9240ef0cf81765cc-7147741101314@example").unwrap(),
                Segment::new(739647, 12, "d39ca8be78c34e3fa6f3211f1b397b3a-4725950858191@example").unwrap(),
                Segment::new(739668, 13, "a4c15599055848dda1eff3b6b406fa78-8111735210252@example").unwrap(),
                Segment::new(739721, 14, "2f1cec363ed24584b4127af86ac312ad-7204153818612@example").unwrap(),
                Segment::new(739740, 15, "30ff3514896543a8ac91ec80346a5d40-9134304686352@example").unwrap(),
                Segment::new(739538, 16, "1f75cfa20d884b5b972cfd2e9ebef249-8919850122587@example").unwrap(),
                Segment::new(739646, 17, "8e22b0f973de4393a0a30ab094565316-6722799721412@example").unwrap(),
                Segment::new(739610, 18, "faddf83650cc4de1a8bee68cffca40a1-5979589815618@example").unwrap(),
                Segment::new(739514, 19, "6b8c23e43d4240da812b547babdc0423-6409257710918@example").unwrap(),
                Segment::new(739920, 20, "802bd0dcef134ac690044e0a09fece60-8492061912475@example").unwrap(),
                Segment::new(739634, 21, "efc4b3966a1f4b7787677e9e9a214727-5444471572012@example").unwrap(),
                Segment::new(739691, 22, "247efca709114fd181bcaef0f487925f-4076317880026@example").unwrap(),
                Segment::new(739638, 23, "665d9fc5edba4faca68ae835b702b4c7-9814601723860@example").unwrap(),
                Segment::new(510541, 24, "962fddf3e07444988731b52aeaa9b2aa-1283919353788@example").unwrap(),
            ]
        )
        .unwrap()
    )
}

#[rstest]
#[case::valid_nzb_with_bad_segments(get_file("valid_nzb_with_bad_segments.nzb"))]
#[cfg_attr(
    feature = "gzip",
    case::valid_nzb_with_bad_segments_gz(get_file("valid_nzb_with_bad_segments.nzb.gz"))
)]
fn test_valid_nzb_with_bad_segments(#[case] nzb_file: PathBuf) {
    let nzb = Nzb::from_file(nzb_file).unwrap();

    assert_eq!(nzb.meta().title(), None);
    assert!(nzb.meta().passwords().is_empty());
    assert!(nzb.meta().tags().is_empty());
    assert_eq!(nzb.meta().category(), None);

    assert_eq!(nzb.entries().len(), 5);
    assert_eq!(nzb.files().len(), 1);
    assert_eq!(nzb.par2().len(), 4);
    assert!(!nzb.files().is_rar());
    assert!(!nzb.files().is_obfuscated());
    assert!(!nzb.par2().is_empty());
    assert_eq!(nzb.size(), 20485917);
    assert_eq!(nzb.files().primary().name(), Some("Big Buck Bunny - S01E01.mkv"));
    assert_eq!(nzb.files().primary().stem(), Some("Big Buck Bunny - S01E01"));
    assert_eq!(nzb.files().primary().extension(), Some("mkv"));
    assert!(nzb.files().primary().has_extension("mkv"));
    assert!(nzb.files().primary().has_extension(".MKv"));
    assert!(!nzb.files().primary().has_extension("..MKv"));
    assert!(nzb.files().has_extension("mkv"));
    assert!(nzb.files().has_extension(".MKv"));
    assert!(!nzb.files().has_extension("..MKv"));
    assert_eq!(
        nzb.files().primary().posted_at(),
        Timestamp::from_second(1706440708).unwrap()
    );

    assert_eq!(
        nzb.par2().iter().map(|f| f.subject()).collect::<Vec<_>>(),
        vec![
            "[2/5] - \"Big Buck Bunny - S01E01.mkv.par2\" yEnc (1/1) 920",
            "[3/5] - \"Big Buck Bunny - S01E01.mkv.vol00+01.par2\" yEnc (1/2) 717788",
            "[4/5] - \"Big Buck Bunny - S01E01.mkv.vol01+02.par2\" yEnc (1/3) 1434656",
            "[5/5] - \"Big Buck Bunny - S01E01.mkv.vol03+04.par2\" yEnc (1/5) 2869192"
        ]
    );

    assert_eq!(
        nzb.names().collect::<Vec<_>>(),
        vec![
            "Big Buck Bunny - S01E01.mkv",
            "Big Buck Bunny - S01E01.mkv.par2",
            "Big Buck Bunny - S01E01.mkv.vol00+01.par2",
            "Big Buck Bunny - S01E01.mkv.vol01+02.par2",
            "Big Buck Bunny - S01E01.mkv.vol03+04.par2"
        ]
    );
    assert_eq!(nzb.posters().collect::<Vec<_>>(), vec!["John <nzb@nowhere.example>"]);
    assert_eq!(nzb.groups().collect::<Vec<_>>(), vec!["alt.binaries.boneless"]);
    assert_eq!(nzb.par2().size(), 5_183_128);
    assert_eq!(nzb.par2().percentage().floor(), 25.0);
    let gaps = nzb.files().primary().segments().gaps();
    assert!(!gaps.is_empty());
    assert_eq!(gaps.total(), 3);
    assert_eq!(gaps.to_string(), "11-13");
    assert_eq!(
        gaps.iter().collect::<Vec<_>>(),
        vec![std::range::RangeInclusive::from(11..=13)]
    );
    assert_eq!(
        nzb.files().primary(),
        &File::new(
            "John <nzb@nowhere.example>",
            Timestamp::from_second(1706440708).unwrap(),
            r#"[1/5] - "Big Buck Bunny - S01E01.mkv" yEnc (1/24) 16981056"#,
            vec!["alt.binaries.boneless"],
            vec![
                Segment::new(739067, 1, "9cacde4c986547369becbf97003fb2c5-9483514693959@example").unwrap(),
                Segment::new(739549, 2, "70a3a038ce324e618e2751e063d6a036-7285710986748@example").unwrap(),
                Segment::new(739728, 3, "a209875cefd44440aa91590508b48f5b-4625756912881@example").unwrap(),
                Segment::new(739664, 4, "44057720ed4e45e4bce21d53249d03f8-8250738040266@example").unwrap(),
                Segment::new(739645, 5, "cfc13d14583c484483aa49ac420bad27-9491395432062@example").unwrap(),
                Segment::new(739538, 6, "5e90857531be401e9d0b632221fe2fb7-9854527985639@example").unwrap(),
                Segment::new(739708, 7, "c33a2bba79494840a09d750b19d3b287-2550637855678@example").unwrap(),
                Segment::new(739490, 8, "38006019d94f4ecc8f19c389c00f1ebe-7841585708380@example").unwrap(),
                Segment::new(739667, 9, "b75a2425bef24fd5affb00dc3db789f6-7051027232703@example").unwrap(),
                Segment::new(739540, 10, "79a027e3bfde458ea2bd0db1632fc84e-7270120407913@example").unwrap(),
                // 11-13 segments are missing here
                Segment::new(739721, 14, "2f1cec363ed24584b4127af86ac312ad-7204153818612@example").unwrap(),
                Segment::new(739740, 15, "30ff3514896543a8ac91ec80346a5d40-9134304686352@example").unwrap(),
                Segment::new(739538, 16, "1f75cfa20d884b5b972cfd2e9ebef249-8919850122587@example").unwrap(),
                Segment::new(739646, 17, "8e22b0f973de4393a0a30ab094565316-6722799721412@example").unwrap(),
                Segment::new(739610, 18, "faddf83650cc4de1a8bee68cffca40a1-5979589815618@example").unwrap(),
                Segment::new(739514, 19, "6b8c23e43d4240da812b547babdc0423-6409257710918@example").unwrap(),
                Segment::new(739920, 20, "802bd0dcef134ac690044e0a09fece60-8492061912475@example").unwrap(),
                Segment::new(739634, 21, "efc4b3966a1f4b7787677e9e9a214727-5444471572012@example").unwrap(),
                Segment::new(739691, 22, "247efca709114fd181bcaef0f487925f-4076317880026@example").unwrap(),
                Segment::new(739638, 23, "665d9fc5edba4faca68ae835b702b4c7-9814601723860@example").unwrap(),
                Segment::new(510541, 24, "962fddf3e07444988731b52aeaa9b2aa-1283919353788@example").unwrap(),
            ]
        )
        .unwrap()
    )
}

#[test]
fn test_standard_ish_subject_with_no_quotes() {
    let nzb = Nzb::parse(r#"
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb
        xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <file poster="John &lt;nzb@nowhere.example&gt;" date="1706440708" subject="[011/116] - [AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv yEnc (1/2401) 1720916370">
            <groups>
                <group>alt.binaries.boneless</group>
            </groups>
            <segments>
                <segment bytes="739067" number="1">9cacde4c986547369becbf97003fb2c5-9483514693959@example</segment>
            </segments>
        </file>
    </nzb>
    "#).unwrap();

    assert_eq!(
        nzb.files().primary().name(),
        Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446].mkv")
    );
    assert_eq!(
        nzb.files().primary().stem(),
        Some("[AC-FFF] Highschool DxD BorN - 02 [BD][1080p-Hi10p] FLAC][Dual-Audio][442E5446]")
    );
    assert_eq!(nzb.files().primary().extension(), Some("mkv"));
    assert!(!nzb.files().primary().is_par2());
    assert!(!nzb.files().primary().is_rar());
}

#[test]
fn test_subsplease_nagataro_subject_with_no_quotes() {
    let nzb = Nzb::parse(r#"
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE nzb PUBLIC "-//newzBin//DTD NZB 1.1//EN" "http://www.newzbin.com/DTD/nzb/nzb-1.1.dtd">
    <nzb
        xmlns="http://www.newzbin.com/DTD/2003/nzb">
        <file poster="John &lt;nzb@nowhere.example&gt;" date="1706440708" subject="[010/108] - [SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv yEnc (1/2014) 1443366873">
            <groups>
                <group>alt.binaries.boneless</group>
            </groups>
            <segments>
                <segment bytes="739067" number="1">9cacde4c986547369becbf97003fb2c5-9483514693959@example</segment>
            </segments>
        </file>
    </nzb>
    "#).unwrap();

    assert_eq!(
        nzb.files().primary().name(),
        Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065].mkv")
    );
    assert_eq!(
        nzb.files().primary().stem(),
        Some("[SubsPlease] Ijiranaide, Nagatoro-san - 02 (1080p) [6E8E8065]")
    );
    assert_eq!(nzb.files().primary().extension(), Some("mkv"));
    assert!(!nzb.files().primary().is_par2());
    assert!(!nzb.files().primary().is_rar());
}

#[test]
fn test_bad_subject() {
    let file = get_file("bad_subject.nzb");
    let nzb = Nzb::from_file(file).unwrap();

    assert_eq!(nzb.files().primary().name(), None);
    assert_eq!(nzb.files().primary().stem(), None);
    assert_eq!(nzb.files().primary().extension(), None);
    assert!(!nzb.files().primary().is_par2());
    assert!(!nzb.files().primary().is_rar());
    assert!(!nzb.files().is_rar());
    assert!(nzb.par2().is_empty());
    assert!(nzb.files().is_obfuscated());
}

#[test]
fn test_non_standard_meta() {
    let file = get_file("non_standard_meta.nzb");
    let nzb = Nzb::from_file(file).unwrap();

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

#[test]
fn test_no_meta() {
    let file = get_file("no_meta.nzb");
    let nzb = Nzb::from_file(file).unwrap();

    assert_eq!(nzb.meta().title(), None);
    assert_eq!(nzb.meta().category(), None);
    assert!(nzb.meta().passwords().is_empty());
    assert!(nzb.meta().tags().is_empty());
}

#[test]
fn test_single_meta() {
    let file = get_file("single_meta.nzb");
    let nzb = Nzb::from_file(file).unwrap();

    assert_eq!(nzb.meta().title(), Some("title"));
    assert_eq!(nzb.meta().category(), None);
    assert!(nzb.meta().passwords().is_empty());
    assert!(nzb.meta().tags().is_empty());
}

#[test]
fn test_nzb_with_no_head() {
    let file = get_file("nzb_with_no_head.nzb");
    let nzb = Nzb::from_file(file).unwrap();

    assert_eq!(nzb.meta().title(), None);
    assert_eq!(nzb.meta().category(), None);
    assert!(nzb.meta().passwords().is_empty());
    assert!(nzb.meta().tags().is_empty());
}

#[test]
fn test_one_rar_file() {
    let file = get_file("one_rar_file.nzb");
    let nzb = Nzb::from_file(file).unwrap();

    assert!(nzb.files().iter().any(File::is_rar));
    assert!(!nzb.files().is_rar());
    assert!(nzb.par2().is_empty());
}

#[test]
fn test_multi_rar() {
    let file = get_file("multi_rar.nzb");
    let nzb = Nzb::from_file(file).unwrap();

    assert!(nzb.files().is_rar());
    assert!(nzb.par2().is_empty());
}
