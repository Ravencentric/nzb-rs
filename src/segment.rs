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
