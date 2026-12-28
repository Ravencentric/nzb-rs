use std::fs;
use std::path::{Path, PathBuf};

use crate::{File, Meta, Nzb, Segment, Timestamp};

pub(crate) const TIMESTAMP: Timestamp = match Timestamp::from_secs(1_706_440_708) {
    Ok(ts) => ts,
    Err(_) => panic!("valid test timestamp"),
};

pub(crate) fn segments(numbers: impl IntoIterator<Item = u32>) -> Vec<Segment> {
    numbers
        .into_iter()
        .enumerate()
        .map(|(i, n)| Segment::new(n, 100, format!("id{n}-{i}@example")).unwrap())
        .collect()
}

pub(crate) struct TestFile {
    poster: String,
    subject: String,
    groups: Vec<String>,
    size: u32,
}

impl TestFile {
    pub(crate) fn new(subject: impl Into<String>) -> Self {
        Self {
            poster: String::from("poster"),
            subject: subject.into(),
            groups: vec![String::from("g")],
            size: 100,
        }
    }

    pub(crate) fn with_path(raw_path: impl AsRef<str>) -> Self {
        Self::new(format!(r#"[1/1] - "{}" yEnc (1/1) 100"#, raw_path.as_ref()))
    }

    pub(crate) fn poster(mut self, poster: impl Into<String>) -> Self {
        self.poster = poster.into();
        self
    }

    pub(crate) fn group(mut self, group: impl Into<String>) -> Self {
        self.groups = vec![group.into()];
        self
    }

    pub(crate) fn groups<I, S>(mut self, groups: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.groups = groups.into_iter().map(Into::into).collect();
        self
    }

    pub(crate) fn size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }

    pub(crate) fn build(self) -> File {
        let seg = Segment::new(1, self.size, "id@example").unwrap();
        File::new(self.poster, TIMESTAMP, self.subject, self.groups, [seg]).unwrap()
    }
}

impl From<TestFile> for File {
    fn from(file: TestFile) -> Self {
        file.build()
    }
}

pub(crate) fn nzb<I, F>(files: I) -> Nzb
where
    I: IntoIterator<Item = F>,
    F: Into<File>,
{
    Nzb::new(Meta::new(), files.into_iter().map(Into::into)).unwrap()
}

pub(crate) struct Fixture(PathBuf);

impl Fixture {
    pub(crate) fn new(name: impl AsRef<Path>) -> Self {
        Self(Path::new("tests/nzbs").join(name))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        fs::read(&self.0).unwrap()
    }

    pub(crate) fn text(&self) -> String {
        fs::read_to_string(&self.0).unwrap()
    }
}

#[cfg(feature = "gzip")]
pub(crate) fn gzip(data: impl AsRef<[u8]>) -> Vec<u8> {
    use std::io::Write;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    encoder.write_all(data.as_ref()).unwrap();
    encoder.finish().unwrap()
}
