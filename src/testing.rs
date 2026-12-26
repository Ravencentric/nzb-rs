use std::borrow::Cow;

use jiff::Timestamp;

use crate::{File, Segment};

pub const TIMESTAMP: Timestamp = Timestamp::constant(1_706_440_708, 0);

pub fn segment(number: u32) -> Segment {
    Segment::new(number, 100, format!("id{number}@example")).unwrap()
}

pub struct TestFile<'a> {
    poster: &'a str,
    subject: Cow<'a, str>,
    groups: Vec<&'a str>,
    size: u32,
}

impl<'a> TestFile<'a> {
    pub fn new(subject: &'a str) -> Self {
        Self {
            poster: "poster",
            subject: Cow::Borrowed(subject),
            groups: vec!["g"],
            size: 100,
        }
    }

    pub fn with_path(raw_path: &str) -> Self {
        Self {
            poster: "poster",
            subject: Cow::Owned(format!(r#"[1/1] - "{raw_path}" yEnc (1/1) 100"#)),
            groups: vec!["g"],
            size: 100,
        }
    }

    pub fn poster(mut self, poster: &'a str) -> Self {
        self.poster = poster;
        self
    }

    pub fn group(mut self, group: &'a str) -> Self {
        self.groups = vec![group];
        self
    }

    pub fn groups(mut self, groups: &[&'a str]) -> Self {
        self.groups = groups.to_vec();
        self
    }

    pub fn size(mut self, size: u32) -> Self {
        self.size = size;
        self
    }

    pub fn build(self) -> File {
        let seg = Segment::new(1, self.size, "id@example").unwrap();
        File::new(self.poster, TIMESTAMP, self.subject.as_ref(), self.groups, [seg]).unwrap()
    }
}
