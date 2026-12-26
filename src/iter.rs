//! Iterator types returned by methods in this crate.

use std::collections::{BTreeMap, btree_map};
use std::iter::FusedIterator;
use std::range::RangeInclusive;
use std::{slice, vec};

use crate::file::File;
use crate::segment::Segment;

/// Iterator over file names, created by [`Nzb::names`](crate::Nzb::names),
/// [`Files::names`](crate::Files::names), and [`Par2::names`](crate::Par2::names).
#[derive(Clone, Debug)]
#[must_use]
pub struct NamesIter<'a>(slice::Iter<'a, File>);

impl<'a> NamesIter<'a> {
    pub(crate) fn new(files: &'a [File]) -> Self {
        Self(files.iter())
    }
}

impl<'a> Iterator for NamesIter<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.find_map(|file| file.path().map(|path| path.name()))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.0.len()))
    }
}

impl DoubleEndedIterator for NamesIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0
            .by_ref()
            .rev()
            .find_map(|file| file.path().map(|path| path.name()))
    }
}

impl FusedIterator for NamesIter<'_> {}

/// Iterator over unique posters in sorted order, created by [`Nzb::posters`](crate::Nzb::posters),
/// [`Files::posters`](crate::Files::posters), and [`Par2::posters`](crate::Par2::posters).
#[derive(Clone, Debug)]
#[must_use]
pub struct PostersIter<'a>(vec::IntoIter<&'a str>);

impl<'a> PostersIter<'a> {
    pub(crate) fn new(files: &'a [File]) -> Self {
        let mut posters: Vec<&'a str> = Vec::new();
        for file in files {
            let poster = file.poster();
            if posters.last() != Some(&poster) {
                posters.push(poster);
            }
        }
        posters.sort_unstable();
        posters.dedup();
        Self(posters.into_iter())
    }
}

impl<'a> Iterator for PostersIter<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for PostersIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back()
    }
}

impl ExactSizeIterator for PostersIter<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
}

impl FusedIterator for PostersIter<'_> {}

/// Iterator over unique Usenet groups in sorted order, created by
/// [`Nzb::groups`](crate::Nzb::groups), [`Files::groups`](crate::Files::groups),
/// and [`Par2::groups`](crate::Par2::groups).
#[derive(Clone, Debug)]
#[must_use]
pub struct GroupsIter<'a>(vec::IntoIter<&'a str>);

impl<'a> GroupsIter<'a> {
    pub(crate) fn new(files: &'a [File]) -> Self {
        let mut groups: Vec<&'a str> = Vec::new();
        let mut prev: Option<&[String]> = None;
        for file in files {
            let file_groups = file.groups();
            if prev == Some(file_groups) {
                continue;
            }
            prev = Some(file_groups);
            groups.extend(file_groups.iter().map(String::as_str));
        }
        groups.sort_unstable();
        groups.dedup();
        Self(groups.into_iter())
    }
}

impl<'a> Iterator for GroupsIter<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for GroupsIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back()
    }
}

impl ExactSizeIterator for GroupsIter<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
}

impl FusedIterator for GroupsIter<'_> {}

/// Iterator over non-standard `(key, values)` metadata entries in sorted key order,
/// created by [`Meta::extras`](crate::Meta::extras).
#[derive(Clone, Debug)]
#[must_use]
pub struct ExtrasIter<'a>(btree_map::Iter<'a, String, Vec<String>>);

impl<'a> ExtrasIter<'a> {
    pub(crate) fn new(extras: &'a BTreeMap<String, Vec<String>>) -> Self {
        Self(extras.iter())
    }
}

impl<'a> Iterator for ExtrasIter<'a> {
    type Item = (&'a str, &'a [String]);

    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for ExtrasIter<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(|(k, v)| (k.as_str(), v.as_slice()))
    }
}

impl ExactSizeIterator for ExtrasIter<'_> {
    fn len(&self) -> usize {
        self.0.len()
    }
}

impl FusedIterator for ExtrasIter<'_> {}

/// Iterator over contiguous missing segment number ranges in ascending order,
/// created by [`Gaps::iter`](crate::Gaps::iter).
#[derive(Clone, Debug)]
#[must_use]
pub struct GapsIter<'a> {
    segments: slice::Iter<'a, Segment>,
    expected: u32,
}

impl<'a> GapsIter<'a> {
    pub(crate) fn new(segments: &'a [Segment]) -> Self {
        Self {
            segments: segments.iter(),
            expected: 1,
        }
    }
}

impl Iterator for GapsIter<'_> {
    type Item = RangeInclusive<u32>;

    fn next(&mut self) -> Option<RangeInclusive<u32>> {
        // Example: `segments = [2, 2, 5, 6]` (yields `1..=1`, then `3..=4`):
        for seg in self.segments.by_ref() {
            let num = seg.number();
            let expected = self.expected; // starts at 1

            // Invariants: self.segments is a) sorted (non-decreasing) and b) 1-based (segment.number >= 1).
            // So we can always rely on num being greater than or equal to the one before.

            // Expected is always the last number we saw plus one
            self.expected = num.saturating_add(1);

            // There are two other cases not covered here:
            // - Duplicates, in which case, num is less than expected,
            //   so we fall through and do nothing.
            //
            // - Consecutive, in which case, num is equal to expected,
            //   so we fall through because there's nothing to do.
            if num > expected {
                // If num is greater than expected, then that means
                // there are missing segments.
                // That missing segment will be `expected..=num - 1`.
                //
                // For example:
                // - `num = 2, expected = 1`: yields `1..=1`
                // - `num = 5, expected = 3`: yields `3..=4`
                return Some(RangeInclusive {
                    start: expected,
                    last: num - 1,
                });
            }
        }
        None
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.segments.len()))
    }
}

impl FusedIterator for GapsIter<'_> {}

#[cfg(test)]
mod tests {
    use jiff::Timestamp;

    use super::*;
    use crate::{Meta, Nzb};

    const TS: Timestamp = Timestamp::constant(1_706_440_708, 0);

    struct TestFile<'a> {
        poster: &'a str,
        subject: &'a str,
        groups: &'a [&'a str],
    }

    impl Default for TestFile<'_> {
        fn default() -> Self {
            Self {
                poster: "poster",
                subject: r#""file.bin""#,
                groups: &["g"],
            }
        }
    }

    impl TestFile<'_> {
        fn build(self) -> File {
            let seg = Segment::new(1, 100, "id@example").unwrap();
            File::new(self.poster, TS, self.subject, self.groups.iter().copied(), [seg]).unwrap()
        }
    }

    #[test]
    fn test_names_double_ended_clone_and_fused() {
        let nzb = Nzb::new(
            Meta::new(),
            [
                TestFile {
                    subject: r#"[1/4] - "a.mkv""#,
                    ..Default::default()
                }
                .build(),
                TestFile {
                    subject: "[2/4] - no filename here",
                    ..Default::default()
                }
                .build(),
                TestFile {
                    subject: r#"[3/4] - "b.mkv""#,
                    ..Default::default()
                }
                .build(),
                TestFile {
                    subject: r#"[4/4] - "c.mkv""#,
                    ..Default::default()
                }
                .build(),
            ],
        )
        .unwrap();

        let mut names = nzb.names();
        let cloned = names.clone();
        assert_eq!(names.next(), Some("a.mkv"));
        assert_eq!(names.next_back(), Some("c.mkv"));
        assert_eq!(names.next_back(), Some("b.mkv"));
        assert_eq!(names.next(), None);
        assert_eq!(names.next(), None);
        assert_eq!(cloned.collect::<Vec<_>>(), ["a.mkv", "b.mkv", "c.mkv"]);
    }

    #[test]
    fn test_posters_and_groups_dedup_alternating_and_clone() {
        let nzb = Nzb::new(
            Meta::new(),
            [
                TestFile {
                    poster: "z-poster",
                    subject: r#"[1/5] - "a.mkv""#,
                    groups: &["g.b", "g.a"],
                }
                .build(),
                TestFile {
                    poster: "a-poster",
                    subject: r#"[2/5] - "b.mkv""#,
                    groups: &["g.c", "g.a"],
                }
                .build(),
                TestFile {
                    poster: "z-poster",
                    subject: r#"[3/5] - "c.mkv""#,
                    groups: &["g.b", "g.a"],
                }
                .build(),
                TestFile {
                    poster: "z-poster",
                    subject: r#"[4/5] - "d.mkv""#,
                    groups: &["g.b", "g.a"],
                }
                .build(),
                TestFile {
                    poster: "m-poster",
                    subject: r#"[5/5] - "e.mkv""#,
                    groups: &["g.a"],
                }
                .build(),
            ],
        )
        .unwrap();

        let mut posters = nzb.posters();
        let posters_clone = posters.clone();
        assert_eq!(posters.len(), 3);
        assert_eq!(posters.next(), Some("a-poster"));
        assert_eq!(posters.len(), 2);
        assert_eq!(posters.next_back(), Some("z-poster"));
        assert_eq!(posters.next(), Some("m-poster"));
        assert_eq!(posters.len(), 0);
        assert_eq!(posters.next(), None);
        assert_eq!(posters.next(), None);
        assert_eq!(posters_clone.collect::<Vec<_>>(), ["a-poster", "m-poster", "z-poster"]);

        let mut groups = nzb.groups();
        let groups_clone = groups.clone();
        assert_eq!(groups.len(), 3);
        assert_eq!(groups.next_back(), Some("g.c"));
        assert_eq!(groups.next(), Some("g.a"));
        assert_eq!(groups.next(), Some("g.b"));
        assert_eq!(groups.len(), 0);
        assert_eq!(groups.next(), None);
        assert_eq!(groups_clone.collect::<Vec<_>>(), ["g.a", "g.b", "g.c"]);
    }

    #[test]
    fn test_extras_double_ended_exact_size_and_clone() {
        let meta = Meta::builder().extra("b", "2").extra("a", "1").extra("c", "3").build();

        let mut extras = meta.extras();
        let cloned = extras.clone();
        assert_eq!(extras.len(), 3);
        assert_eq!(extras.next(), Some(("a", &["1".to_string()][..])));
        assert_eq!(extras.next_back(), Some(("c", &["3".to_string()][..])));
        assert_eq!(extras.len(), 1);
        assert_eq!(extras.next(), Some(("b", &["2".to_string()][..])));
        assert_eq!(extras.next(), None);
        assert_eq!(extras.next(), None);
        assert_eq!(cloned.map(|(k, _)| k).collect::<Vec<_>>(), ["a", "b", "c"]);
    }
}
