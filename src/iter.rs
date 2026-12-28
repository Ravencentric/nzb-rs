//! Iterator types returned by methods in this crate.

use std::collections::{BTreeMap, btree_map};
use std::iter::FusedIterator;
use std::range::RangeInclusive;
use std::{slice, vec};

use crate::file::{File, FilePath};
use crate::segment::Segment;

/// Iterator over extracted [`FilePath`] values, created by [`Nzb::paths`](crate::Nzb::paths),
/// [`Files::paths`](crate::Files::paths), and [`Par2::paths`](crate::Par2::paths).
///
/// Entries whose subject does not contain an extractable file path are skipped.
#[derive(Clone, Debug)]
#[must_use]
pub struct PathsIter<'a>(slice::Iter<'a, File>);

impl<'a> PathsIter<'a> {
    #[inline]
    pub(crate) fn new(files: &'a [File]) -> Self {
        Self(files.iter())
    }
}

impl<'a> Iterator for PathsIter<'a> {
    type Item = FilePath<'a>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.find_map(File::path)
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.0.len()))
    }
}

impl DoubleEndedIterator for PathsIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.by_ref().rev().find_map(File::path)
    }
}

impl FusedIterator for PathsIter<'_> {}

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

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for PostersIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back()
    }
}

impl ExactSizeIterator for PostersIter<'_> {
    #[inline]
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

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next()
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for GroupsIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back()
    }
}

impl ExactSizeIterator for GroupsIter<'_> {
    #[inline]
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
    #[inline]
    pub(crate) fn new(extras: &'a BTreeMap<String, Vec<String>>) -> Self {
        Self(extras.iter())
    }
}

impl<'a> Iterator for ExtrasIter<'a> {
    type Item = (&'a str, &'a [String]);

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        self.0.next().map(|(k, v)| (k.as_str(), v.as_slice()))
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        self.0.size_hint()
    }
}

impl DoubleEndedIterator for ExtrasIter<'_> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        self.0.next_back().map(|(k, v)| (k.as_str(), v.as_slice()))
    }
}

impl ExactSizeIterator for ExtrasIter<'_> {
    #[inline]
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
    #[inline]
    pub(crate) fn new(segments: &'a [Segment]) -> Self {
        Self {
            segments: segments.iter(),
            expected: 1,
        }
    }
}

impl Iterator for GapsIter<'_> {
    type Item = RangeInclusive<u32>;

    #[inline]
    fn next(&mut self) -> Option<RangeInclusive<u32>> {
        // Example: `segments = [2, 5, 6]` (yields `1..=1`, then `3..=4`):
        for seg in self.segments.by_ref() {
            let num = seg.number();
            let expected = self.expected; // starts at 1

            // Invariants: `self.segments` is strictly increasing and 1-based (`segment.number >= 1`),
            // so `num >= expected` always holds.
            self.expected = num.saturating_add(1);

            if num > expected {
                // Missing segment numbers are `expected..=num - 1`:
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

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        (0, Some(self.segments.len()))
    }
}

impl FusedIterator for GapsIter<'_> {}

#[cfg(test)]
mod tests {
    use std::range::RangeInclusive;

    use crate::testing::{TestFile, nzb, segments};
    use crate::{Meta, Segments};

    #[test]
    fn test_paths_double_ended_clone_and_fused() {
        let nzb = nzb([
            TestFile::new(r#"[1/4] - "BDMV/STREAM/00000.m2ts""#),
            TestFile::new("[2/4] - no filename here"),
            TestFile::new(r#"[3/4] - "b.mkv""#),
            TestFile::new(r#"[4/4] - "c.mkv""#),
        ]);

        let mut paths = nzb.paths();
        let cloned = paths.clone();
        let first = paths.next().unwrap();
        assert_eq!(first, "BDMV/STREAM/00000.m2ts");
        assert_eq!(first.parent(), Some("BDMV/STREAM"));
        assert_eq!(first.name(), "00000.m2ts");
        assert_eq!(paths.next_back().unwrap(), "c.mkv");
        assert_eq!(paths.next_back().unwrap(), "b.mkv");
        assert_eq!(paths.next(), None);
        assert_eq!(paths.next(), None);
        assert_eq!(cloned.collect::<Vec<_>>(), ["BDMV/STREAM/00000.m2ts", "b.mkv", "c.mkv"]);
    }

    #[test]
    fn test_posters_and_groups_dedup_alternating_and_clone() {
        let nzb = nzb([
            TestFile::new(r#"[1/5] - "a.mkv""#)
                .poster("z-poster")
                .groups(["g.b", "g.a"]),
            TestFile::new(r#"[2/5] - "b.mkv""#)
                .poster("a-poster")
                .groups(["g.c", "g.a"]),
            TestFile::new(r#"[3/5] - "c.mkv""#)
                .poster("z-poster")
                .groups(["g.b", "g.a"]),
            TestFile::new(r#"[4/5] - "d.mkv""#)
                .poster("z-poster")
                .groups(["g.b", "g.a"]),
            TestFile::new(r#"[5/5] - "e.mkv""#).poster("m-poster").group("g.a"),
        ]);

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

    #[test]
    fn test_gaps_iter_clone_and_fused() {
        let segs = segments([3, 4, 7]);
        let mut gaps = Segments::new(&segs).gaps().iter();

        assert_eq!(gaps.next(), Some(RangeInclusive::from(1..=2)));

        let mut cloned = gaps.clone();
        assert_eq!(gaps.next(), Some(RangeInclusive::from(5..=6)));
        assert_eq!(gaps.next(), None);
        assert_eq!(gaps.next(), None);

        assert_eq!(cloned.next(), Some(RangeInclusive::from(5..=6)));
        assert_eq!(cloned.next(), None);
        assert_eq!(cloned.next(), None);
    }
}
