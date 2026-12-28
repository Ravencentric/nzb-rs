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
    #[inline]
    #[must_use]
    pub fn number(&self) -> u32 {
        self.number
    }

    /// Size of the segment in bytes.
    #[inline]
    #[must_use]
    pub fn size(&self) -> u32 {
        self.size
    }

    /// `Message-ID` of the segment.
    #[inline]
    #[must_use]
    pub fn message_id(&self) -> &str {
        &self.message_id
    }
}

/// Borrowed view over the missing segment numbers of a [`File`](crate::File),
/// returned by [`Segments::gaps`].
#[derive(Copy, Clone)]
pub struct Gaps<'a>(&'a [Segment]);

impl<'a> Gaps<'a> {
    /// Returns an iterator over contiguous missing segment ranges in ascending order.
    #[inline]
    pub fn iter(&self) -> iter::GapsIter<'a> {
        iter::GapsIter::new(self.0)
    }

    /// Returns [`true`] if no segment numbers in `1..=last().number()` (see [`Segments::last`]) are missing.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.total() == 0
    }

    /// Total number of missing segment numbers in `1..=last().number()` (see [`Segments::last`]).
    #[inline]
    #[must_use]
    pub fn total(&self) -> u32 {
        let last = self.0.last().expect("segments should be non-empty");
        // Segments have strictly increasing positive numbers in `1..=last.number()`,
        // so `len <= last.number() <= u32::MAX` always holds.
        let len = u32::try_from(self.0.len()).expect("unique segment count cannot exceed u32::MAX");
        last.number() - len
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
        for gap in self {
            gap.hash(state);
            count += 1;
        }
        count.hash(state);
    }
}

impl<'a> IntoIterator for Gaps<'a> {
    type Item = RangeInclusive<u32>;
    type IntoIter = iter::GapsIter<'a>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl<'a> IntoIterator for &Gaps<'a> {
    type Item = RangeInclusive<u32>;
    type IntoIter = iter::GapsIter<'a>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Borrowed view over the non-empty, sequence-ordered segments of a [`File`](crate::File),
/// returned by [`File::segments`](crate::File::segments).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct Segments<'a>(&'a [Segment]);

impl<'a> Segments<'a> {
    #[inline]
    pub(crate) fn new(segments: &'a [Segment]) -> Self {
        debug_assert!(!segments.is_empty());
        debug_assert!(segments.is_sorted_by(|a, b| a.number() < b.number()));
        Self(segments)
    }

    /// Returns the underlying slice of segments.
    #[inline]
    #[must_use]
    pub fn as_slice(&self) -> &'a [Segment] {
        self.0
    }

    /// Returns an iterator over the segments.
    #[inline]
    pub fn iter(&self) -> slice::Iter<'a, Segment> {
        self.0.iter()
    }

    /// Number of segments. Always at least `1`.
    #[expect(clippy::len_without_is_empty, reason = "Segments is always non-empty")]
    #[inline]
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Returns a segment or subslice depending on the index, or [`None`] if out of bounds.
    #[inline]
    #[must_use]
    pub fn get<I: SliceIndex<[Segment]>>(&self, index: I) -> Option<&'a I::Output> {
        self.0.get(index)
    }

    /// First segment in sequence order.
    #[inline]
    #[must_use]
    pub fn first(&self) -> &'a Segment {
        self.0.first().expect("segments should be non-empty")
    }

    /// Last segment in sequence order.
    #[inline]
    #[must_use]
    pub fn last(&self) -> &'a Segment {
        self.0.last().expect("segments should be non-empty")
    }

    /// Returns a view over the missing segment numbers in `1..=last().number()`.
    #[inline]
    #[must_use]
    pub fn gaps(&self) -> Gaps<'a> {
        Gaps(self.0)
    }
}

impl AsRef<[Segment]> for Segments<'_> {
    #[inline]
    fn as_ref(&self) -> &[Segment] {
        self.0
    }
}

impl<'a> From<Segments<'a>> for &'a [Segment] {
    #[inline]
    fn from(segments: Segments<'a>) -> Self {
        segments.0
    }
}

impl<I: SliceIndex<[Segment]>> Index<I> for Segments<'_> {
    type Output = I::Output;

    #[inline]
    fn index(&self, index: I) -> &Self::Output {
        &self.0[index]
    }
}

impl<'a> IntoIterator for Segments<'a> {
    type Item = &'a Segment;
    type IntoIter = slice::Iter<'a, Segment>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl<'a> IntoIterator for &Segments<'a> {
    type Item = &'a Segment;
    type IntoIter = slice::Iter<'a, Segment>;

    #[inline]
    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;
    use rstest::rstest;

    use super::*;
    use crate::testing::segments;

    struct InvalidSegmentCase {
        number: u32,
        message_id: &'static str,
        error: SegmentError,
    }

    #[rstest]
    #[case::zero_number(InvalidSegmentCase {
        number: 0,
        message_id: "id@example",
        error: SegmentError::ZeroNumber,
    })]
    #[case::empty_message_id(InvalidSegmentCase {
        number: 1,
        message_id: "",
        error: SegmentError::EmptyMessageId,
    })]
    #[case::whitespace_message_id(InvalidSegmentCase {
        number: 1,
        message_id: "   \t\n ",
        error: SegmentError::EmptyMessageId,
    })]
    fn test_segment_new_rejects_invalid(#[case] case: InvalidSegmentCase) {
        assert_eq!(Segment::new(case.number, 100, case.message_id), Err(case.error));
    }

    #[test]
    fn test_segment_new_trims_message_id_and_allows_zero_size() {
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
    fn test_segments_view_accessors_and_conversions() {
        let segs = segments([1, 2, 3, 4]);
        let view = Segments::new(&segs);

        assert_eq!(view.len(), 4);
        assert_eq!(view.first().number(), 1);
        assert_eq!(view.last().number(), 4);
        assert_eq!(view.get(1).unwrap().number(), 2);
        assert_eq!(view.get(4), None);
        assert_eq!(view.get(1..3).unwrap().len(), 2);
        assert_eq!(view[0].number(), 1);
        assert_eq!(view[1..3].len(), 2);
        assert_eq!(view.as_ref(), segs.as_slice());

        let seg_slice: &[Segment] = view.into();
        assert_eq!(seg_slice, segs.as_slice());
        assert_eq!(view.into_iter().count(), 4);
    }

    struct GapsCase<'a> {
        numbers: &'a [u32],
        ranges: &'a [(u32, u32)],
        total: u32,
        display: &'a str,
    }

    #[rstest]
    #[case::single_complete(GapsCase {
        numbers: &[1],
        ranges: &[],
        total: 0,
        display: "",
    })]
    #[case::single_missing_prefix(GapsCase {
        numbers: &[5],
        ranges: &[(1, 4)],
        total: 4,
        display: "1-4",
    })]
    #[case::complete_multi(GapsCase {
        numbers: &[1, 2, 3],
        ranges: &[],
        total: 0,
        display: "",
    })]
    #[case::missing_start_and_middle(GapsCase {
        numbers: &[3, 4, 7],
        ranges: &[(1, 2), (5, 6)],
        total: 4,
        display: "1-2, 5-6",
    })]
    #[case::single_middle_gap(GapsCase {
        numbers: &[1, 2, 4],
        ranges: &[(3, 3)],
        total: 1,
        display: "3",
    })]
    #[case::adversarial_u32_max(GapsCase {
        numbers: &[u32::MAX],
        ranges: &[(1, u32::MAX - 1)],
        total: u32::MAX - 1,
        display: "1-4294967294",
    })]
    fn test_gaps(#[case] case: GapsCase<'_>) {
        let segs = segments(case.numbers.iter().copied());
        let gaps = Segments::new(&segs).gaps();

        assert_eq!(gaps.is_empty(), case.ranges.is_empty());
        assert_eq!(gaps.total(), case.total);
        assert_eq!(gaps.to_string(), case.display);

        let ranges: Vec<RangeInclusive<u32>> = case
            .ranges
            .iter()
            .map(|&(start, last)| RangeInclusive::from(start..=last))
            .collect();
        assert_eq!(gaps.iter().collect::<Vec<_>>(), ranges);
        assert_eq!(gaps.into_iter().collect::<Vec<_>>(), ranges);
        assert_eq!((&gaps).into_iter().collect::<Vec<_>>(), ranges);
    }

    #[test]
    fn test_gaps_semantic_eq_hash_and_ord() {
        use std::hash::{DefaultHasher, Hash, Hasher};

        let hash_of = |gaps: Gaps<'_>| {
            let mut hasher = DefaultHasher::new();
            gaps.hash(&mut hasher);
            hasher.finish()
        };

        let gapped = segments([3, 4, 7]);
        let gap_at_three_a = segments([1, 2, 4]);
        let gap_at_three_b = segments([1, 2, 4, 5]);

        let gapped_gaps = Segments::new(&gapped).gaps();
        let gaps_a = Segments::new(&gap_at_three_a).gaps();
        let gaps_b = Segments::new(&gap_at_three_b).gaps();

        // Different underlying segments yielding the same gaps are equal and hash identically.
        assert_eq!(gaps_a, gaps_b);
        assert_eq!(hash_of(gaps_a), hash_of(gaps_b));
        assert!(gapped_gaps < gaps_a);
        assert_eq!(gapped_gaps.iter().flatten().collect::<Vec<_>>(), [1, 2, 5, 6]);
    }

    #[cfg(feature = "serde")]
    #[rstest]
    #[case::zero_number(
        r#"{
            "size": 100,
            "number": 0,
            "message_id": "id@example"
        }"#
    )]
    #[case::blank_message_id(
        r#"{
            "size": 100,
            "number": 1,
            "message_id": "   "
        }"#
    )]
    fn test_segment_serde_rejects_invalid(#[case] json: &str) {
        assert!(serde_json::from_str::<Segment>(json).is_err());
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_segment_serde_trims_message_id() {
        let padded = r#"{
            "size": 100,
            "number": 2,
            "message_id": " id@example "
        }"#;
        let seg: Segment = serde_json::from_str(padded).unwrap();
        assert_eq!(seg, Segment::new(2, 100, "id@example").unwrap());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(1_000))]

        /// Verifies gap range ordering, non-adjacency, bounds, total count, and
        /// disjointness across sparse, dense, duplicate, and `u32::MAX` segment numbers.
        #[test]
        fn test_gaps_invariants_general(
            mut nums in prop::collection::vec(
                prop_oneof![
                    1u32..=200,
                    1u32..=u32::MAX,
                    Just(1u32),
                    Just(u32::MAX - 1),
                    Just(u32::MAX),
                ],
                1..=64,
            )
        ) {
            nums.sort_unstable();
            nums.dedup();

            let segs = segments(nums.iter().copied());
            let view = Segments::new(&segs);
            let gaps = view.gaps();
            let ranges: Vec<RangeInclusive<u32>> = gaps.iter().collect();

            prop_assert_eq!(gaps.is_empty(), gaps.total() == 0);
            prop_assert_eq!(gaps.is_empty(), ranges.is_empty());
            prop_assert_eq!(gaps.to_string().is_empty(), gaps.is_empty());

            for r in &ranges {
                prop_assert!(r.start >= 1);
                prop_assert!(r.start <= r.last);
                prop_assert!(r.last < view.last().number());
            }

            // Consecutive gap ranges must have at least one present segment between them.
            for pair in ranges.windows(2) {
                prop_assert!(u64::from(pair[0].last) + 1 < u64::from(pair[1].start));
            }

            let sum: u64 = ranges.iter().map(|r| u64::from(r.last - r.start) + 1).sum();
            prop_assert_eq!(sum, u64::from(gaps.total()));

            for &n in &nums {
                prop_assert!(ranges.iter().all(|r| !(r.start..=r.last).contains(&n)));
            }
        }

        /// Exhaustively checks over a small domain that present segments and reported
        /// gap ranges form an exact partition of `1..=last.number()`.
        #[test]
        fn test_gaps_exact_partition_small_domain(
            mut nums in prop::collection::vec(1u32..=128, 1..=32)
        ) {
            nums.sort_unstable();
            nums.dedup();

            let segs = segments(nums.iter().copied());
            let view = Segments::new(&segs);
            let ranges: Vec<RangeInclusive<u32>> = view.gaps().iter().collect();

            for n in 1..=view.last().number() {
                let in_segments = nums.binary_search(&n).is_ok();
                let in_gaps = ranges.iter().any(|r| (r.start..=r.last).contains(&n));
                prop_assert!(in_segments ^ in_gaps, "number {n}: in_segments={in_segments}, in_gaps={in_gaps}");
            }
        }
    }
}
