use std::ops::{Index, RangeInclusive};
use std::slice::{self, SliceIndex};

use crate::errors::SegmentError;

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
            size: u32,
            number: u32,
            message_id: String,
        }

        let raw = RawSegment::deserialize(deserializer)?;
        Self::new(raw.size, raw.number, raw.message_id).map_err(serde::de::Error::custom)
    }
}

impl Segment {
    /// Creates a new [`Segment`] instance.
    ///
    /// # Errors
    ///
    /// Returns [`SegmentError::ZeroNumber`] if `number` is `0`, or
    /// [`SegmentError::EmptyMessageId`] if `message_id` is empty or whitespace-only.
    pub fn new(size: u32, number: u32, message_id: impl Into<String>) -> Result<Self, SegmentError> {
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

    /// Size of the segment in bytes.
    #[must_use]
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Sequence number of the segment within the file.
    #[must_use]
    pub fn number(&self) -> u32 {
        self.number
    }

    /// `Message-ID` of the segment.
    #[must_use]
    pub fn message_id(&self) -> &str {
        &self.message_id
    }
}

/// Borrowed view over the non-empty, sequence-ordered segments of a [`File`](crate::File).
#[derive(Copy, Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Segments<'a>(&'a [Segment]);

impl<'a> Segments<'a> {
    pub(crate) fn new(segments: &'a [Segment]) -> Self {
        debug_assert!(!segments.is_empty());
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

    /// Returns [`true`] if any segment number in `1..=last().number()` is missing.
    #[must_use]
    pub fn is_incomplete(&self) -> bool {
        if u64::from(self.last().number()) > self.0.len() as u64 {
            return true;
        }
        self.missing().next().is_some()
    }

    /// Iterator over contiguous ranges of missing segment numbers in `1..=last().number()`,
    /// in ascending order.
    pub fn missing(&self) -> impl Iterator<Item = RangeInclusive<u32>> + use<'a> {
        let mut expected: u32 = 1;
        self.0.iter().filter_map(move |seg| {
            let num = seg.number();
            let gap = (expected < num).then(|| expected..=num - 1);
            expected = expected.max(num.saturating_add(1));
            gap
        })
    }
}

impl AsRef<[Segment]> for Segments<'_> {
    fn as_ref(&self) -> &[Segment] {
        self.0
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
        assert_eq!(Segment::new(100, 0, "id@example"), Err(SegmentError::ZeroNumber));
        assert_eq!(Segment::new(100, 1, ""), Err(SegmentError::EmptyMessageId));
        assert_eq!(Segment::new(100, 1, "   \t\n "), Err(SegmentError::EmptyMessageId));

        let zero_size = Segment::new(0, 1, "  id@example  ").unwrap();
        assert_eq!(zero_size.size(), 0);
        assert_eq!(zero_size.number(), 1);
        assert_eq!(zero_size.message_id(), "id@example");
    }

    #[test]
    fn test_segment_ord_sorts_by_number_first() {
        let s1 = Segment::new(999, 1, "z@example").unwrap();
        let s2 = Segment::new(100, 2, "a@example").unwrap();
        assert!(s1 < s2);
    }

    #[test]
    fn test_segments_view_complete_and_duplicates() {
        let segs = [
            Segment::new(100, 1, "id1@example").unwrap(),
            Segment::new(100, 2, "id2a@example").unwrap(),
            Segment::new(100, 2, "id2b@example").unwrap(),
            Segment::new(100, 3, "id3@example").unwrap(),
        ];
        let view = Segments::new(&segs);

        assert_eq!(view.len(), 4);
        assert_eq!(view.first().number(), 1);
        assert_eq!(view.last().number(), 3);
        assert_eq!(view[0].number(), 1);
        assert_eq!(view[1..3].len(), 2);
        assert_eq!(view.as_ref(), &segs);
        assert_eq!(view.into_iter().count(), 4);
        assert!(!view.is_incomplete());
        assert_eq!(view.missing().collect::<Vec<_>>(), Vec::<RangeInclusive<u32>>::new());
    }

    #[test]
    fn test_segments_view_missing_and_duplicate_masked_gap() {
        // Missing at start and middle.
        let gapped = [
            Segment::new(100, 3, "id3@example").unwrap(),
            Segment::new(100, 4, "id4@example").unwrap(),
            Segment::new(100, 7, "id7@example").unwrap(),
        ];
        let view = Segments::new(&gapped);
        assert!(view.is_incomplete());
        let missing = Segments::new(&gapped).missing();
        assert_eq!(missing.collect::<Vec<_>>(), vec![1..=2, 5..=6]);

        // Duplicate masks the naive `last().number() == len()` check: len is 4, last is 4, but 3 is missing.
        let masked = [
            Segment::new(100, 1, "id1@example").unwrap(),
            Segment::new(100, 2, "id2a@example").unwrap(),
            Segment::new(100, 2, "id2b@example").unwrap(),
            Segment::new(100, 4, "id4@example").unwrap(),
        ];
        let view = Segments::new(&masked);
        assert!(view.is_incomplete());
        assert_eq!(view.missing().collect::<Vec<_>>(), vec![3..=3]);

        // Adversarial huge segment number yields a single range rather than billions of items.
        let huge = [
            Segment::new(100, u32::MAX, "id-max-a@example").unwrap(),
            Segment::new(100, u32::MAX, "id-max-b@example").unwrap(),
        ];
        let view = Segments::new(&huge);
        assert!(view.is_incomplete());
        assert_eq!(view.missing().collect::<Vec<_>>(), vec![1..=u32::MAX - 1]);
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
        assert_eq!(seg, Segment::new(100, 2, "id@example").unwrap());
    }
}
