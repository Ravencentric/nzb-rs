use std::cmp::Ordering;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Index;
use std::range::RangeInclusive;
use std::slice::{self, SliceIndex};

use crate::errors::SegmentError;
use crate::iter;

/// Represents a single segment of a file in an NZB.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct Segment {
    number: u32,
    size: u32,
    message_id: String,
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Segment {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        #[derive(serde::Deserialize)]
        struct RawSegment {
            number: u32,
            size: u32,
            message_id: String,
        }

        let raw = RawSegment::deserialize(deserializer)?;
        Self::new(raw.number, raw.size, raw.message_id).map_err(serde::de::Error::custom)
    }
}

impl Segment {
    /// Creates a new [`Segment`] instance.
    ///
    /// # Errors
    ///
    /// Returns [`SegmentError::ZeroNumber`] if `number` is `0`, or
    /// [`SegmentError::EmptyMessageId`] if `message_id` is empty or whitespace-only.
    pub fn new(number: u32, size: u32, message_id: impl Into<String>) -> Result<Self, SegmentError> {
        if number == 0 {
            return Err(SegmentError::ZeroNumber);
        }

        let message_id = message_id.into();
        let trimmed = message_id.trim();
        if trimmed.is_empty() {
            return Err(SegmentError::EmptyMessageId);
        }

        let message_id = if trimmed.len() == message_id.len() {
            message_id
        } else {
            trimmed.to_owned()
        };

        Ok(Self {
            number,
            size,
            message_id,
        })
    }

    /// Sequence number of the segment within the file.
    #[must_use]
    pub fn number(&self) -> u32 {
        self.number
    }

    /// Size of the segment in bytes.
    #[must_use]
    pub fn size(&self) -> u32 {
        self.size
    }

    /// `Message-ID` of the segment.
    #[must_use]
    pub fn message_id(&self) -> &str {
        &self.message_id
    }
}

/// Borrowed view over the missing segment numbers of a [`File`](crate::File).
#[derive(Copy, Clone)]
pub struct Gaps<'a>(&'a [Segment]);

impl<'a> Gaps<'a> {
    /// Returns an iterator over contiguous missing segment ranges in ascending order.
    pub fn iter(&self) -> iter::GapsIter<'a> {
        iter::GapsIter::new(self.0)
    }

    /// Returns [`true`] if no segment numbers in `1..=last().number()` are missing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        let last = self.0.last().expect("segments should be non-empty");
        // fast path: if the last number is greater than the length,
        // then there are definitely gaps.
        if u64::from(last.number()) > self.0.len() as u64 {
            return false;
        }
        self.iter().next().is_none()
    }

    /// Total number of missing segment numbers in `1..=last().number()`.
    #[must_use]
    pub fn total(&self) -> u32 {
        // This used to be a single line method:
        // self.iter().map(|r| r.last - r.start + 1).sum()
        //
        // But for some reason the above did not get optimized by the compiler
        // to be equivalent to a hand written loop (which is faster here).

        // Imagine: `segments = [2, 2, 5, 6]` (missing `1` and `3..=4`, total = 3):
        let mut total = 0u32;
        let mut expected = 1u32; // segment numbers are 1-based, so we expect 1 first
        for seg in self.0 {
            let num = seg.number();
            if num > expected {
                // - `num = 2, expected = 1`: missed `1` (`2 - 1 = 1`)
                // - `num = 5, expected = 3`: missed `3, 4` (`5 - 3 = 2`)
                total += num - expected;
            }
            // Expected is always the last number we saw plus 1.
            expected = num.saturating_add(1);
        }
        total
    }
}

impl fmt::Debug for Gaps<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Gaps<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(serde::Serialize)]
        struct Gap {
            start: u32,
            last: u32,
        }

        serializer.collect_seq(self.iter().map(|r| Gap {
            start: r.start,
            last: r.last,
        }))
    }
}

impl fmt::Display for Gaps<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn write_gap(f: &mut fmt::Formatter<'_>, gap: RangeInclusive<u32>) -> fmt::Result {
            if gap.start == gap.last {
                write!(f, "{}", gap.start)
            } else {
                write!(f, "{}-{}", gap.start, gap.last)
            }
        }

        let mut gaps = self.iter();
        if let Some(first) = gaps.next() {
            write_gap(f, first)?;
            for gap in gaps {
                f.write_str(", ")?;
                write_gap(f, gap)?;
            }
        }
        Ok(())
    }
}

impl PartialEq for Gaps<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.iter().eq(other.iter())
    }
}

impl Eq for Gaps<'_> {}

impl PartialOrd for Gaps<'_> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Gaps<'_> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.iter()
            .map(|r| (r.start, r.last))
            .cmp(other.iter().map(|r| (r.start, r.last)))
    }
}

impl Hash for Gaps<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut count = 0usize;
        for gap in self.iter() {
            gap.hash(state);
            count += 1;
        }
        count.hash(state);
    }
}

impl<'a> IntoIterator for Gaps<'a> {
    type Item = RangeInclusive<u32>;
    type IntoIter = iter::GapsIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &Gaps<'a> {
    type Item = RangeInclusive<u32>;
    type IntoIter = iter::GapsIter<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Borrowed view over the non-empty, sequence-ordered segments of a [`File`](crate::File).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Segments<'a>(&'a [Segment]);

impl<'a> Segments<'a> {
    pub(crate) fn new(segments: &'a [Segment]) -> Self {
        debug_assert!(!segments.is_empty());
        debug_assert!(segments.is_sorted_by_key(Segment::number));
        Self(segments)
    }

    /// Returns the underlying slice of segments.
    #[must_use]
    pub fn as_slice(&self) -> &'a [Segment] {
        self.0
    }

    /// Returns an iterator over the segments.
    pub fn iter(&self) -> slice::Iter<'a, Segment> {
        self.0.iter()
    }

    /// Number of segments. Always at least `1`.
    #[allow(clippy::len_without_is_empty)]
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns a segment or subslice depending on the index, or [`None`] if out of bounds.
    #[must_use]
    pub fn get<I: SliceIndex<[Segment]>>(&self, index: I) -> Option<&'a I::Output> {
        self.0.get(index)
    }

    /// First segment in sequence order.
    #[must_use]
    pub fn first(&self) -> &'a Segment {
        self.0.first().expect("segments should be non-empty")
    }

    /// Last segment in sequence order.
    #[must_use]
    pub fn last(&self) -> &'a Segment {
        self.0.last().expect("segments should be non-empty")
    }

    /// Returns a view over the missing segment numbers in `1..=last().number()`.
    #[must_use]
    pub fn gaps(&self) -> Gaps<'a> {
        Gaps(self.0)
    }
}

impl AsRef<[Segment]> for Segments<'_> {
    fn as_ref(&self) -> &[Segment] {
        self.0
    }
}

impl<'a> From<Segments<'a>> for &'a [Segment] {
    fn from(segments: Segments<'a>) -> Self {
        segments.0
    }
}

impl<I: SliceIndex<[Segment]>> Index<I> for Segments<'_> {
    type Output = I::Output;

    fn index(&self, index: I) -> &Self::Output {
        &self.0[index]
    }
}

impl<'a> IntoIterator for Segments<'a> {
    type Item = &'a Segment;
    type IntoIter = slice::Iter<'a, Segment>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &Segments<'a> {
    type Item = &'a Segment;
    type IntoIter = slice::Iter<'a, Segment>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_segment_validation() {
        assert_eq!(Segment::new(0, 100, "id@example"), Err(SegmentError::ZeroNumber));
        assert_eq!(Segment::new(1, 100, ""), Err(SegmentError::EmptyMessageId));
        assert_eq!(Segment::new(1, 100, "   \t\n "), Err(SegmentError::EmptyMessageId));

        let zero_size = Segment::new(1, 0, "  id@example  ").unwrap();
        assert_eq!(zero_size.number(), 1);
        assert_eq!(zero_size.size(), 0);
        assert_eq!(zero_size.message_id(), "id@example");
    }

    #[test]
    fn test_segment_ord_sorts_by_number_first() {
        let s1 = Segment::new(1, 999, "z@example").unwrap();
        let s2 = Segment::new(2, 100, "a@example").unwrap();
        assert!(s1 < s2);
    }

    #[test]
    fn test_segments_view_complete_and_duplicates() {
        let segs = [
            Segment::new(1, 100, "id1@example").unwrap(),
            Segment::new(2, 100, "id2a@example").unwrap(),
            Segment::new(2, 100, "id2b@example").unwrap(),
            Segment::new(3, 100, "id3@example").unwrap(),
        ];
        let view = Segments::new(&segs);

        assert_eq!(view.len(), 4);
        assert_eq!(view.first().number(), 1);
        assert_eq!(view.last().number(), 3);
        assert_eq!(view.get(1).unwrap().number(), 2);
        assert_eq!(view.get(4), None);
        assert_eq!(view.get(1..3).unwrap().len(), 2);
        assert_eq!(view[0].number(), 1);
        assert_eq!(view[1..3].len(), 2);
        assert_eq!(view.as_ref(), &segs);
        let seg_slice: &[Segment] = view.into();
        assert_eq!(seg_slice, &segs);
        assert_eq!(view.into_iter().count(), 4);
        assert!(view.gaps().is_empty());
        assert_eq!(view.gaps().total(), 0);
        assert_eq!(view.gaps().to_string(), "");
        assert_eq!(
            view.gaps().iter().collect::<Vec<_>>(),
            Vec::<RangeInclusive<u32>>::new()
        );
    }

    #[test]
    fn test_segments_view_gaps_and_duplicate_masked_gap() {
        // Missing at start and middle.
        let gapped = [
            Segment::new(3, 100, "id3@example").unwrap(),
            Segment::new(4, 100, "id4@example").unwrap(),
            Segment::new(7, 100, "id7@example").unwrap(),
        ];
        let view = Segments::new(&gapped);
        let gaps = view.gaps();
        assert!(!gaps.is_empty());
        assert_eq!(gaps.total(), 4);
        assert_eq!(gaps.to_string(), "1-2, 5-6");
        let collected: Vec<_> = gaps.into_iter().collect();
        assert_eq!(
            collected,
            vec![RangeInclusive::from(1..=2), RangeInclusive::from(5..=6)]
        );
        assert_eq!(gaps.iter().flatten().collect::<Vec<_>>(), vec![1, 2, 5, 6]);

        // Duplicate masks the naive `last().number() == len()` check: len is 4, last is 4, but 3 is missing.
        let masked = [
            Segment::new(1, 100, "id1@example").unwrap(),
            Segment::new(2, 100, "id2a@example").unwrap(),
            Segment::new(2, 100, "id2b@example").unwrap(),
            Segment::new(4, 100, "id4@example").unwrap(),
        ];
        let masked_gaps = Segments::new(&masked).gaps();
        assert!(!masked_gaps.is_empty());
        assert_eq!(masked_gaps.total(), 1);
        assert_eq!(masked_gaps.to_string(), "3");
        let collected: Vec<_> = (&masked_gaps).into_iter().collect();
        assert_eq!(collected, vec![RangeInclusive::from(3..=3)]);

        // Semantic equality: different underlying segments yielding the same gaps are equal.
        let unmasked = [
            Segment::new(1, 100, "id1@example").unwrap(),
            Segment::new(2, 100, "id2@example").unwrap(),
            Segment::new(4, 100, "id4@example").unwrap(),
        ];
        assert_eq!(masked_gaps, Segments::new(&unmasked).gaps());
        assert!(gaps < masked_gaps);

        // Adversarial huge segment number yields a single gap rather than billions of items.
        let huge = [
            Segment::new(u32::MAX, 100, "id-max-a@example").unwrap(),
            Segment::new(u32::MAX, 100, "id-max-b@example").unwrap(),
        ];
        let huge_gaps = Segments::new(&huge).gaps();
        assert!(!huge_gaps.is_empty());
        assert_eq!(huge_gaps.total(), u32::MAX - 1);
        let collected: Vec<_> = huge_gaps.iter().collect();
        assert_eq!(collected, vec![RangeInclusive::from(1..=u32::MAX - 1)]);
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_segment_serde_validation() {
        let zero_number = r#"{
            "size": 100,
            "number": 0,
            "message_id": "id@example"
        }"#;
        assert!(serde_json::from_str::<Segment>(zero_number).is_err());

        let blank_id = r#"{
            "size": 100,
            "number": 1,
            "message_id": "   "
        }"#;
        assert!(serde_json::from_str::<Segment>(blank_id).is_err());

        let padded = r#"{
            "size": 100,
            "number": 2,
            "message_id": " id@example "
        }"#;
        let seg: Segment = serde_json::from_str(padded).unwrap();
        assert_eq!(seg, Segment::new(2, 100, "id@example").unwrap());
    }
}
