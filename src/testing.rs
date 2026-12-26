use std::fs;
use std::path::{Path, PathBuf};

use jiff::Timestamp;

use crate::{File, Meta, Nzb, Segment};

pub const TIMESTAMP: Timestamp = Timestamp::constant(1_706_440_708, 0);

pub fn segment(number: u32) -> Segment {
    Segment::new(number, 100, format!("id{number}@example")).unwrap()
}

pub fn segments(numbers: impl IntoIterator<Item = u32>) -> Vec<Segment> {
    numbers
        .into_iter()
        .enumerate()
        .map(|(i, n)| Segment::new(n, 100, format!("id{n}-{i}@example")).unwrap())
        .collect()
}

pub struct TestFile {
    poster: String,
    subject: String,
    groups: Vec<String>,
    size: u32,
}

impl TestFile {
    pub fn new(subject: impl Into<String>) -> Self {
        Self {
            poster: String::from("poster"),
            subject: subject.into(),
            groups: vec![String::from("g")],
            size: 100,
        }
    }

    pub fn with_path(raw_path: impl AsRef<str>) -> Self {
        Self::new(format!(r#"[1/1] - "{}" yEnc (1/1) 100"#, raw_path.as_ref()))
    }

    pub fn poster(mut self, poster: impl Into<String>) -> Self {
        self.poster = poster.into();
        self
    }

    pub fn group(mut self, group: impl Into<String>) -> Self {
        self.groups = vec![group.into()];
        self
    }

    pub fn groups<I, S>(mut self, groups: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.groups = groups.into_iter().map(Into::into).collect();
        self
    }

    pub fn size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }

    pub fn build(self) -> File {
        let seg = Segment::new(1, self.size, "id@example").unwrap();
        File::new(self.poster, TIMESTAMP, self.subject, self.groups, [seg]).unwrap()
    }
}

impl From<TestFile> for File {
    fn from(file: TestFile) -> Self {
        file.build()
    }
}

pub fn nzb<I, F>(files: I) -> Nzb
where
    I: IntoIterator<Item = F>,
    F: Into<File>,
{
    Nzb::new(Meta::new(), files.into_iter().map(Into::into)).unwrap()
}

pub fn fixture(name: &str) -> PathBuf {
    Path::new("tests/nzbs").join(name)
}

pub fn read_fixture(name: &str) -> Vec<u8> {
    fs::read(fixture(name)).unwrap()
}

#[cfg(feature = "gzip")]
pub fn gzip(data: impl AsRef<[u8]>) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(data.as_ref()).unwrap();
    encoder.finish().unwrap()
}
