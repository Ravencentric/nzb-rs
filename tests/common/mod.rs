use std::path::{Path, PathBuf};

use nzb_rs::Nzb;

pub(crate) struct Fixture(PathBuf);

#[allow(dead_code)]
impl Fixture {
    pub(crate) fn new(name: impl AsRef<Path>) -> Self {
        Self(
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("tests")
                .join("nzbs")
                .join(name),
        )
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn parse(&self) -> Nzb {
        Nzb::from_file(&self.0).unwrap()
    }
}
