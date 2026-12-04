//! Jiff parsing with the existing stored-timestamp compatibility boundary.
//!
//! Chrono remains the storage/API type. The adapters retain its strict RFC3339
//! syntax, truncated subnanosecond digits, leap-second representation, and the
//! older session-name format; Jiff's wider ISO8601 grammar must not widen these.

use chrono::DateTime;
use chrono::FixedOffset;
use chrono::NaiveDate;
use chrono::Utc;

#[derive(Debug, thiserror::Error)]
#[error("invalid stored RFC3339 timestamp")]
pub(crate) struct TimestampParseError;

pub(crate) fn parse_rfc3339(value: &str) -> Result<DateTime<Utc>, TimestampParseError> {
    parse_rfc3339_inner(value).ok_or(TimestampParseError)
}

fn parse_rfc3339_inner(value: &str) -> Option<DateTime<Utc>> {
    let prefix = value.as_bytes().get(..19)?;
    for index in [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18] {
        if !prefix[index].is_ascii_digit() {
            return None;
        }
    }
    if prefix[4] != b'-'
        || prefix[7] != b'-'
        || !matches!(prefix[10], b'T' | b't' | b' ')
        || prefix[13] != b':'
        || prefix[16] != b':'
    {
        return None;
    }

    let leap_second = &prefix[17..19] == b"60";
    let mut normalized = value[..19].to_owned();
    normalized.replace_range(10..11, "T");
    if leap_second {
        normalized.replace_range(17..19, "59");
    }
    let mut offset_start = 19;
    if value.as_bytes().get(19) == Some(&b'.') {
        let digits = value.as_bytes()[20..]
            .iter()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        normalized.push('.');
        normalized.push_str(&value[20..20 + digits.min(9)]);
        offset_start = 20 + digits;
    }

    let offset_text = &value[offset_start..];
    let offset_seconds = match offset_text {
        "Z" | "z" => 0,
        _ => {
            let sign = offset_text.chars().next()?;
            let magnitude = offset_text.strip_prefix(sign)?;
            let bytes = magnitude.as_bytes();
            if !matches!(sign, '+' | '-' | '−')
                || bytes.len() != 5
                || bytes[2] != b':'
                || ![0, 1, 3, 4]
                    .iter()
                    .all(|&index| bytes[index].is_ascii_digit())
            {
                return None;
            }
            let hours: i32 = magnitude[..2].parse().ok()?;
            let minutes: i32 = magnitude[3..].parse().ok()?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            let seconds = hours * 3600 + minutes * 60;
            if sign == '+' { seconds } else { -seconds }
        }
    };
    let parsed = normalized.parse::<jiff::civil::DateTime>().ok()?;
    to_stored_timestamp(
        parsed,
        i32::from(parsed.year()),
        offset_seconds,
        leap_second,
    )
}

pub(crate) fn parse_session_timestamp(value: &str) -> Option<DateTime<Utc>> {
    parse_rfc3339(value)
        .ok()
        .or_else(|| parse_legacy_session_timestamp(value))
}

fn parse_legacy_session_timestamp(value: &str) -> Option<DateTime<Utc>> {
    // The previous %Y-%m-%dT%H-%M-%S parser accepts short numeric fields,
    // whitespace before each numeric field, and explicitly signed wide years.
    // Normalize only those forms, leaving calendar/time validation to Jiff.
    let input = value.trim_start();
    let (sign, width, input) = if let Some(rest) = input.strip_prefix('-') {
        (-1, usize::MAX, rest)
    } else if let Some(rest) = input.strip_prefix('+') {
        (1, usize::MAX, rest)
    } else {
        (1, 4, input)
    };
    let (year, mut rest) = numeric_prefix(input, width)?;
    let year = i32::try_from(year.checked_mul(sign)?).ok()?;
    let mut fields = [0; 5];
    for (field, separator) in fields.iter_mut().zip(['-', '-', 'T', '-', '-']) {
        let input = rest.strip_prefix(separator)?.trim_start();
        let (number, remaining) = numeric_prefix(input, /*width*/ 2)?;
        *field = number;
        rest = remaining;
    }
    if !rest.is_empty() {
        return None;
    }
    let [month, day, hour, minute, second] = fields;
    let leap_second = second == 60;
    let second = if leap_second { 59 } else { second };
    // Gregorian calendars repeat every 400 years. Normalize wide historical
    // years into Jiff's civil range, then restore the existing Chrono year.
    // This also preserves rejection at Chrono's original representable bounds.
    let calendar_year = year.rem_euclid(400) + 2000;
    let normalized =
        format!("{calendar_year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}");
    let parsed = normalized.parse::<jiff::civil::DateTime>().ok()?;
    to_stored_timestamp(parsed, year, /*offset_seconds*/ 0, leap_second)
}

fn numeric_prefix(input: &str, width: usize) -> Option<(i64, &str)> {
    let digits = input
        .bytes()
        .take(width)
        .take_while(u8::is_ascii_digit)
        .count();
    let (number, remaining) = input.split_at(digits);
    Some((number.parse().ok()?, remaining))
}

fn to_stored_timestamp(
    parsed: jiff::civil::DateTime,
    year: i32,
    offset_seconds: i32,
    leap_second: bool,
) -> Option<DateTime<Utc>> {
    let nanos = u32::try_from(parsed.subsec_nanosecond()).ok()?
        + if leap_second { 1_000_000_000 } else { 0 };
    let local = NaiveDate::from_ymd_opt(
        year,
        u32::try_from(parsed.month()).ok()?,
        u32::try_from(parsed.day()).ok()?,
    )?
    .and_hms_nano_opt(
        u32::try_from(parsed.hour()).ok()?,
        u32::try_from(parsed.minute()).ok()?,
        u32::try_from(parsed.second()).ok()?,
        nanos,
    )?;
    local
        .and_local_timezone(FixedOffset::east_opt(offset_seconds)?)
        .single()
        .map(|timestamp| timestamp.with_timezone(&Utc))
}

#[cfg(test)]
#[path = "timestamps_tests.rs"]
mod tests;
