use std::path::{Path, PathBuf};

use nzb_rs::Nzb;

pub struct Fixture(PathBuf);

#[allow(dead_code)]
impl Fixture {
    pub fn new(name: impl AsRef<Path>) -> Self {
        Self(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("nzbs")
                .join(name),
        )
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn parse(&self) -> Nzb {
        Nzb::from_file(&self.0).unwrap()
    }
}
