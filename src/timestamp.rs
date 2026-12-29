use std::fmt;
use std::str::FromStr;
use std::time::{Duration, SystemTime};

use crate::errors::TimestampError;

const SECS_PER_MINUTE: u64 = 60;
const SECS_PER_HOUR: u64 = 3_600;
const SECS_PER_DAY: u64 = 86_400;

/// A UTC Unix timestamp in whole seconds (`1970-01-01T00:00:00Z` through `9999-12-31T23:59:59Z`).
#[derive(Copy, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(u64);

impl Timestamp {
    /// The minimum representable timestamp, corresponding to the Unix epoch (`1970-01-01T00:00:00Z`).
    pub const MIN: Self = Self(0);

    /// The maximum representable timestamp (`9999-12-31T23:59:59Z`).
    pub const MAX: Self = Self(253_402_300_799);

    /// Creates a [`Timestamp`] from whole seconds since the Unix epoch.
    ///
    /// # Errors
    ///
    /// Returns [`TimestampError::OutOfRange`] if `secs` exceeds [`Timestamp::MAX`].
    #[inline]
    pub const fn from_secs(secs: u64) -> Result<Self, TimestampError> {
        if secs <= Self::MAX.0 {
            Ok(Self(secs))
        } else {
            Err(TimestampError::OutOfRange)
        }
    }

    /// Returns the number of whole seconds since `1970-01-01T00:00:00Z`.
    #[inline]
    #[must_use]
    pub const fn as_secs(&self) -> u64 {
        self.0
    }
}

impl fmt::Display for Timestamp {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        format_rfc3339(self.0, f)
    }
}

impl fmt::Debug for Timestamp {
    #[inline]
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        format_rfc3339(self.0, f)
    }
}

impl FromStr for Timestamp {
    type Err = TimestampError;

    /// Parses a whole-second UTC RFC 3339 timestamp (`YYYY-MM-DDTHH:MM:SSZ`).
    ///
    /// # Errors
    ///
    /// Returns [`TimestampError::InvalidFormat`] if the string is not a valid whole-second
    /// UTC RFC 3339 timestamp, or [`TimestampError::OutOfRange`] if it represents a date
    /// before [`Timestamp::MIN`].
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_rfc3339(s)
    }
}

impl TryFrom<Timestamp> for SystemTime {
    type Error = TimestampError;

    /// Converts a [`Timestamp`] to a [`SystemTime`].
    ///
    /// # Errors
    ///
    /// Returns [`TimestampError::OutOfRange`] if the platform's [`SystemTime`]
    /// cannot represent this timestamp.
    #[inline]
    fn try_from(ts: Timestamp) -> Result<Self, Self::Error> {
        SystemTime::UNIX_EPOCH
            .checked_add(Duration::from_secs(ts.0))
            .ok_or(TimestampError::OutOfRange)
    }
}

impl TryFrom<SystemTime> for Timestamp {
    type Error = TimestampError;

    /// Converts a [`SystemTime`] to a [`Timestamp`], truncating any subsecond component.
    #[inline]
    fn try_from(time: SystemTime) -> Result<Self, Self::Error> {
        let dur = time
            .duration_since(SystemTime::UNIX_EPOCH)
            .map_err(|_| TimestampError::OutOfRange)?;
        Self::from_secs(dur.as_secs())
    }
}

#[cfg(feature = "serde")]
impl serde::Serialize for Timestamp {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Timestamp {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl serde::de::Visitor<'_> for Visitor {
            type Value = Timestamp;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a UTC RFC 3339 timestamp string (YYYY-MM-DDTHH:MM:SSZ)")
            }

            fn visit_str<E: serde::de::Error>(self, v: &str) -> Result<Self::Value, E> {
                v.parse().map_err(E::custom)
            }
        }

        deserializer.deserialize_str(Visitor)
    }
}

// ---------------------------------------------------------------------------
// RFC 3339 UTC formatting and parsing
// ---------------------------------------------------------------------------

fn format_rfc3339(secs: u64, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    let (year, month, day) = to_date(secs / SECS_PER_DAY);
    let time = secs % SECS_PER_DAY;
    let hour = time / SECS_PER_HOUR;
    let minute = (time % SECS_PER_HOUR) / SECS_PER_MINUTE;
    let second = time % SECS_PER_MINUTE;
    write!(f, "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

fn parse_rfc3339(s: &str) -> Result<Timestamp, TimestampError> {
    let &[
        y1 @ b'0'..=b'9',
        y2 @ b'0'..=b'9',
        y3 @ b'0'..=b'9',
        y4 @ b'0'..=b'9',
        b'-',
        m1 @ b'0'..=b'9',
        m2 @ b'0'..=b'9',
        b'-',
        d1 @ b'0'..=b'9',
        d2 @ b'0'..=b'9',
        b'T' | b't',
        h1 @ b'0'..=b'9',
        h2 @ b'0'..=b'9',
        b':',
        mi1 @ b'0'..=b'5',
        mi2 @ b'0'..=b'9',
        b':',
        s1 @ b'0'..=b'5',
        s2 @ b'0'..=b'9',
        b'Z' | b'z',
    ] = s.as_bytes()
    else {
        return Err(TimestampError::InvalidFormat);
    };

    let year =
        u16::from(y1 - b'0') * 1000 + u16::from(y2 - b'0') * 100 + u16::from(y3 - b'0') * 10 + u16::from(y4 - b'0');
    let month = (m1 - b'0') * 10 + (m2 - b'0');
    let day = (d1 - b'0') * 10 + (d2 - b'0');
    let hour = (h1 - b'0') * 10 + (h2 - b'0');
    let minute = (mi1 - b'0') * 10 + (mi2 - b'0');
    let second = (s1 - b'0') * 10 + (s2 - b'0');

    if !(1..=12).contains(&month) || day == 0 || day > days_in_month(year, month) || hour > 23 {
        return Err(TimestampError::InvalidFormat);
    }

    if year < 1970 {
        return Err(TimestampError::OutOfRange);
    }

    let secs = to_unix_epoch_day(year, month, day) * SECS_PER_DAY
        + u64::from(hour) * SECS_PER_HOUR
        + u64::from(minute) * SECS_PER_MINUTE
        + u64::from(second);
    Ok(Timestamp(secs))
}

// ---------------------------------------------------------------------------
// Gonna be honest, the functions and algorithms below are beyond me.
// I have copied them from [`jiff`](https://github.com/BurntSushi/jiff)
// almost verbatim because they are already used in a battle-tested
// library and are faster than anything I would have written anyway.
//
// I've also made sure to link back to the original with proper credit.
// ---------------------------------------------------------------------------

/// Converts days since `1970-01-01` (`0..=2_932_896`) to `(year, month, day)`.
///
/// Copied from `jiff-core`'s `UnixEpochDay::to_date` (`Unlicense OR MIT`):
/// <https://github.com/BurntSushi/jiff/blob/3655c2fe0a546984b8b6e64bc77db44e7ad25eaf/crates/jiff-core/src/civil/date.rs#L1001-L1030>
///
/// which in turn references the original Neri-Schneider algorithm:
/// <https://github.com/cassioneri/eaf/blob/684d3cc32d14eee371d0abe4f683d6d6a49ed5c1/algorithms/neri_schneider.hpp#L40-L71>
#[expect(
    non_upper_case_globals,
    non_snake_case,
    clippy::cast_possible_truncation,
    reason = "mimics jiff-core source, values are bounded to 1970..=9999, 1..=12, 1..=31"
)]
fn to_date(days: u64) -> (u16, u8, u8) {
    const s: u32 = 82;
    const K: u32 = 719_468 + 146_097 * s;
    const L: u32 = 400 * s;

    let N_U = days as u32;
    let N = N_U.wrapping_add(K);

    let N_1 = 4 * N + 3;
    let C = N_1 / 146_097;
    let N_C = (N_1 % 146_097) / 4;

    let N_2 = 4 * N_C + 3;
    let P_2 = 2_939_745 * u64::from(N_2);
    let Z = (P_2 / 4_294_967_296) as u32;
    let N_Y = (P_2 % 4_294_967_296) as u32 / 2_939_745 / 4;
    let Y = 100 * C + Z;

    let N_3 = 2141 * N_Y + 197_913;
    let M = N_3 / 65_536;
    let D = (N_3 % 65_536) / 2141;

    let J = N_Y >= 306;
    let year = Y.wrapping_sub(L).wrapping_add(u32::from(J)) as u16;
    let month = (if J { M - 12 } else { M }) as u8;
    let day = (D + 1) as u8;
    (year, month, day)
}

/// Converts a validated date in `1970-01-01..=9999-12-31` to days since `1970-01-01`.
///
/// Adapted from `jiff-core`'s `Date::to_unix_epoch_day` (`Unlicense OR MIT`):
/// <https://github.com/BurntSushi/jiff/blob/3655c2fe0a546984b8b6e64bc77db44e7ad25eaf/crates/jiff-core/src/civil/date.rs#L525-L548>
///
/// which in turn references the original Neri-Schneider algorithm:
/// <https://github.com/cassioneri/eaf/blob/684d3cc32d14eee371d0abe4f683d6d6a49ed5c1/algorithms/neri_schneider.hpp#L83-L102>
#[expect(non_upper_case_globals, non_snake_case, reason = "mimics jiff-core source")]
fn to_unix_epoch_day(year: u16, month: u8, day: u8) -> u64 {
    const s: u32 = 82;
    const K: u32 = 719_468 + 146_097 * s;
    const L: u32 = 400 * s;

    let year = u32::from(year);
    let month = u32::from(month);
    let day = u32::from(day);

    let J = month <= 2;
    let Y = year.wrapping_add(L).wrapping_sub(u32::from(J));
    let M = if J { month + 12 } else { month };
    let D = day - 1;
    let C = Y / 100;

    let y_star = 1461 * Y / 4 - C + C / 4;
    let m_star = (979 * M - 2919) / 32;
    let N = y_star + m_star + D;

    let N_U = N.wrapping_sub(K);
    u64::from(N_U)
}

/// Returns `true` if `year` (in `0..=9999`) is a leap year.
///
/// Adapted from `jiff-core`'s `civil::is_leap_year` (`Unlicense OR MIT`):
/// <https://github.com/BurntSushi/jiff/blob/3655c2fe0a546984b8b6e64bc77db44e7ad25eaf/crates/jiff-core/src/civil/mod.rs#L173-L193>
///
/// The above linked source goes into more detail on this algorithm (Falk Hüffner's),
/// which is a great read and you should consider checking it out.
#[inline]
fn is_leap_year(year: u16) -> bool {
    const MUL: u32 = 1_073_750_999;
    const MASK: u32 = 3_221_352_463;
    const CUTOFF: u32 = 126_976;

    let year = u32::from(year);
    (year.wrapping_mul(MUL) & MASK) <= CUTOFF
}

/// Returns the number of days in `month` (caller must ensure `month` is in `1..=12`).
///
/// Adapted from `jiff-core`'s `civil::days_in_month` (`Unlicense OR MIT`):
/// <https://github.com/BurntSushi/jiff/blob/3655c2fe0a546984b8b6e64bc77db44e7ad25eaf/crates/jiff-core/src/civil/mod.rs#L206-L214>
#[expect(clippy::decimal_bitwise_operands, reason = "mimics jiff-core source")]
#[inline]
fn days_in_month(year: u16, month: u8) -> u8 {
    debug_assert!((1..=12).contains(&month));
    if month == 2 {
        if is_leap_year(year) { 29 } else { 28 }
    } else {
        30 | (month ^ (month >> 3))
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime};

    use rstest::rstest;

    use super::*;

    #[test]
    fn test_constants_and_bounds() {
        assert_eq!(Timestamp::default(), Timestamp::MIN);
        assert_eq!(Timestamp::MIN.as_secs(), 0);
        assert_eq!(Timestamp::MIN.to_string(), "1970-01-01T00:00:00Z");

        assert_eq!(Timestamp::MAX.as_secs(), 253_402_300_799);
        assert_eq!(Timestamp::MAX.to_string(), "9999-12-31T23:59:59Z");

        assert_eq!(Timestamp::from_secs(0), Ok(Timestamp::MIN));
        assert_eq!(Timestamp::from_secs(Timestamp::MAX.as_secs()), Ok(Timestamp::MAX));
        assert_eq!(
            Timestamp::from_secs(Timestamp::MAX.as_secs() + 1),
            Err(TimestampError::OutOfRange)
        );
        assert_eq!(Timestamp::from_secs(u64::MAX), Err(TimestampError::OutOfRange));
    }

    #[test]
    fn test_display_and_debug() {
        let ts = Timestamp::from_secs(1_706_440_708).unwrap();
        assert_eq!(ts.as_secs(), 1_706_440_708);
        assert_eq!(ts.to_string(), "2024-01-28T11:18:28Z");
        assert_eq!(format!("{ts:?}"), "2024-01-28T11:18:28Z");
    }

    #[rstest]
    #[case::epoch("1970-01-01T00:00:00Z", 0)]
    #[case::end_of_epoch_day("1970-01-01T23:59:59Z", 86_399)]
    #[case::second_day("1970-01-02T00:00:00Z", 86_400)]
    #[case::single_digit_padded("2024-01-02T03:04:05Z", 1_704_164_645)]
    #[case::utc("2024-01-28T11:18:28Z", 1_706_440_708)]
    #[case::lowercase_t_and_z("2024-01-28t11:18:28z", 1_706_440_708)]
    #[case::mixed_case_upper_t_lower_z("2024-01-28T11:18:28z", 1_706_440_708)]
    #[case::mixed_case_lower_t_upper_z("2024-01-28t11:18:28Z", 1_706_440_708)]
    #[case::leap_day_2000("2000-02-29T00:00:00Z", 951_782_400)]
    #[case::leap_day_2024("2024-02-29T23:59:59Z", 1_709_251_199)]
    #[case::max("9999-12-31T23:59:59Z", 253_402_300_799)]
    fn test_from_str_valid(#[case] input: &str, #[case] expected: u64) {
        let ts: Timestamp = input.parse().unwrap();
        assert_eq!(ts.as_secs(), expected);
        assert_eq!(ts.to_string(), input.to_ascii_uppercase());
    }

    #[rstest]
    #[case::empty("", TimestampError::InvalidFormat)]
    #[case::garbage("not-a-timestamp", TimestampError::InvalidFormat)]
    #[case::date_only("2024-01-28", TimestampError::InvalidFormat)]
    #[case::leading_whitespace(" 2024-01-28T11:18:28Z", TimestampError::InvalidFormat)]
    #[case::trailing_whitespace("2024-01-28T11:18:28Z ", TimestampError::InvalidFormat)]
    #[case::space_separator("2024-01-28 11:18:28Z", TimestampError::InvalidFormat)]
    #[case::wrong_date_sep("2024/01/28T11:18:28Z", TimestampError::InvalidFormat)]
    #[case::wrong_time_sep("2024-01-28T11-18-28Z", TimestampError::InvalidFormat)]
    #[case::wrong_tz_suffix("2024-01-28T11:18:28Q", TimestampError::InvalidFormat)]
    #[case::numeric_offset("2024-01-28T16:48:28+05:30", TimestampError::InvalidFormat)]
    #[case::subseconds("2024-01-28T11:18:28.5Z", TimestampError::InvalidFormat)]
    #[case::zero_subseconds("2024-01-28T11:18:28.000Z", TimestampError::InvalidFormat)]
    #[case::trailing_chars("2024-01-28T11:18:28Z!", TimestampError::InvalidFormat)]
    #[case::multibyte_20_bytes("éééééééééé", TimestampError::InvalidFormat)]
    #[case::non_digit_year("202a-01-28T11:18:28Z", TimestampError::InvalidFormat)]
    #[case::month_zero("2024-00-28T11:18:28Z", TimestampError::InvalidFormat)]
    #[case::month_thirteen("2024-13-28T11:18:28Z", TimestampError::InvalidFormat)]
    #[case::day_zero("2024-01-00T11:18:28Z", TimestampError::InvalidFormat)]
    #[case::day_32("2024-01-32T00:00:00Z", TimestampError::InvalidFormat)]
    #[case::day_overflow("2024-04-31T11:18:28Z", TimestampError::InvalidFormat)]
    #[case::non_leap_feb_29("2023-02-29T00:00:00Z", TimestampError::InvalidFormat)]
    #[case::century_non_leap_feb_29("2100-02-29T00:00:00Z", TimestampError::InvalidFormat)]
    #[case::pre_epoch_invalid_date("1969-02-29T00:00:00Z", TimestampError::InvalidFormat)]
    #[case::hour_24("2024-01-28T24:00:00Z", TimestampError::InvalidFormat)]
    #[case::minute_60("2024-01-28T11:60:00Z", TimestampError::InvalidFormat)]
    #[case::second_60("2024-01-28T11:18:60Z", TimestampError::InvalidFormat)]
    #[case::pre_epoch("1969-12-31T23:59:59Z", TimestampError::OutOfRange)]
    #[case::year_zero("0000-01-01T00:00:00Z", TimestampError::OutOfRange)]
    #[case::year_zero_leap_day("0000-02-29T00:00:00Z", TimestampError::OutOfRange)]
    fn test_from_str_invalid(#[case] input: &str, #[case] expected: TimestampError) {
        assert_eq!(input.parse::<Timestamp>(), Err(expected));
    }

    #[test]
    fn test_leap_year_and_days_in_month_exhaustive() {
        for year in 0u16..=9999 {
            let expected_leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
            assert_eq!(is_leap_year(year), expected_leap, "year {year}");

            let expected_days = [
                31,
                if expected_leap { 29 } else { 28 },
                31,
                30,
                31,
                30,
                31,
                31,
                30,
                31,
                30,
                31,
            ];
            for (i, &expected) in expected_days.iter().enumerate() {
                let month = u8::try_from(i + 1).unwrap();
                assert_eq!(days_in_month(year, month), expected, "{year}-{month:02}");
            }
        }
    }

    #[test]
    fn test_calendar_exhaustive_1970_to_9999() {
        let mut year: u16 = 1970;
        let mut month: u8 = 1;
        let mut day: u8 = 1;
        let mut days: u64 = 0;

        loop {
            assert_eq!(to_date(days), (year, month, day));
            assert_eq!(to_unix_epoch_day(year, month, day), days);

            if year == 9999 && month == 12 && day == 31 {
                break;
            }

            days += 1;
            day += 1;
            if day > days_in_month(year, month) {
                day = 1;
                month += 1;
                if month > 12 {
                    month = 1;
                    year += 1;
                }
            }
        }

        assert_eq!(days * SECS_PER_DAY + (SECS_PER_DAY - 1), Timestamp::MAX.as_secs());
    }

    #[test]
    fn test_system_time_roundtrip_and_truncation() {
        assert_eq!(SystemTime::try_from(Timestamp::MIN), Ok(SystemTime::UNIX_EPOCH));
        assert_eq!(Timestamp::try_from(SystemTime::UNIX_EPOCH), Ok(Timestamp::MIN));

        let ts = Timestamp::from_secs(1_706_440_708).unwrap();
        let sys = SystemTime::try_from(ts).unwrap();
        assert_eq!(sys, SystemTime::UNIX_EPOCH + Duration::from_secs(1_706_440_708));
        assert_eq!(Timestamp::try_from(sys), Ok(ts));

        // Subsecond precision is truncated toward zero.
        let with_nanos = sys + Duration::from_millis(999);
        assert_eq!(Timestamp::try_from(with_nanos), Ok(ts));

        if let Ok(max_sys) = SystemTime::try_from(Timestamp::MAX) {
            assert_eq!(Timestamp::try_from(max_sys), Ok(Timestamp::MAX));
        }

        if let Some(pre_epoch) = SystemTime::UNIX_EPOCH.checked_sub(Duration::from_secs(1)) {
            assert_eq!(Timestamp::try_from(pre_epoch), Err(TimestampError::OutOfRange));
        }

        if let Some(above_max) = SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(Timestamp::MAX.as_secs() + 1)) {
            assert_eq!(Timestamp::try_from(above_max), Err(TimestampError::OutOfRange));
        }
    }

    #[cfg(feature = "serde")]
    #[test]
    fn test_serde_roundtrip_and_validation() {
        for (ts, expected) in [
            (Timestamp::MIN, r#""1970-01-01T00:00:00Z""#),
            (
                Timestamp::from_secs(1_706_440_708).unwrap(),
                r#""2024-01-28T11:18:28Z""#,
            ),
            (Timestamp::MAX, r#""9999-12-31T23:59:59Z""#),
        ] {
            let json = serde_json::to_string(&ts).unwrap();
            assert_eq!(json, expected);
            assert_eq!(serde_json::from_str::<Timestamp>(&json).unwrap(), ts);
            assert_eq!(serde_json::from_reader::<_, Timestamp>(json.as_bytes()).unwrap(), ts);
            let value = serde_json::to_value(ts).unwrap();
            assert_eq!(serde_json::from_value::<Timestamp>(value).unwrap(), ts);
        }

        assert!(serde_json::from_str::<Timestamp>(r#""1969-12-31T23:59:59Z""#).is_err());
        assert!(serde_json::from_str::<Timestamp>(r#""2024-01-28T16:48:28+05:30""#).is_err());
        assert!(serde_json::from_str::<Timestamp>(r#""2024-01-28T11:18:28.123Z""#).is_err());
        assert!(serde_json::from_str::<Timestamp>(r#""not-a-timestamp""#).is_err());
        assert!(serde_json::from_str::<Timestamp>("1706440708").is_err());
    }
}
