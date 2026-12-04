use chrono::DateTime;
use chrono::NaiveDateTime;
use chrono::Utc;
use pretty_assertions::assert_eq;

use super::parse_rfc3339;
use super::parse_session_timestamp;

// These are the exact parser operations used at the pinned migration baseline,
// retained only as test oracles. Compare values AND their stored representations.
fn original_rfc3339(input: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(input)
        .ok()
        .map(|value| value.with_timezone(&Utc))
}

fn original_session(input: &str) -> Option<DateTime<Utc>> {
    original_rfc3339(input).or_else(|| {
        NaiveDateTime::parse_from_str(input, "%Y-%m-%dT%H-%M-%S")
            .ok()
            .map(|value| DateTime::from_naive_utc_and_offset(value, Utc))
    })
}

fn representation(value: Option<DateTime<Utc>>) -> serde_json::Value {
    value.map_or(serde_json::Value::Null, |value| {
        serde_json::json!({
            "seconds": value.timestamp(),
            "nanoseconds": value.timestamp_subsec_nanos(),
            "milliseconds": value.timestamp_millis(),
            "rfc3339": value.to_rfc3339(),
            "json": serde_json::to_string(&value).unwrap(),
        })
    })
}

fn assert_compatible(input: &str) {
    let before_rfc = original_rfc3339(input);
    let after_rfc = parse_rfc3339(input).ok();
    assert_eq!(after_rfc, before_rfc, "RFC3339 input: {input:?}");
    assert_eq!(
        representation(after_rfc),
        representation(before_rfc),
        "RFC3339 output: {input:?}"
    );
    let before_session = original_session(input);
    let after_session = parse_session_timestamp(input);
    assert_eq!(after_session, before_session, "session input: {input:?}");
    assert_eq!(
        representation(after_session),
        representation(before_session),
        "session output: {input:?}"
    );
}

#[test]
fn stored_timestamp_compatibility_matrix() {
    let cases = [
        "2026-12-04T07:00:00Z",
        "2026-12-04t07:00:00z",
        "2026-12-04 07:00:00Z",
        "2026-12-04T07:00:00+01:30",
        "2026-12-04T07:00:00-01:30",
        "2026-12-04T07:00:00−01:30",
        "2026-12-04T07:00:00-00:00",
        "2026-12-04T07:00:00.1Z",
        "2026-12-04T07:00:00.123456789Z",
        "2026-12-04T07:00:00.123456789999999Z",
        "1969-12-31T23:59:59.999Z",
        "2016-12-31T23:59:60Z",
        "2016-12-31T23:59:60.123456789999Z",
        "2026-01-01T00:00:60+23:59",
        "0000-01-01T00:00:00+23:59",
        "9999-12-31T23:59:60-23:59",
        "2000-02-29T00:00:00Z",
        "1900-02-29T00:00:00Z",
        "2024-02-30T00:00:00Z",
        "2024-00-01T00:00:00Z",
        "2024-13-01T00:00:00Z",
        "2024-01-00T00:00:00Z",
        "2024-01-01T24:00:00Z",
        "2024-01-01T00:60:00Z",
        "2024-01-01T00:00:61Z",
        "2024-01-01T00:00:00+24:00",
        "2024-01-01T00:00:00+01:60",
        "2024-01-01T00:00:00+01",
        "2024-01-01T00:00:00+0100",
        "2024-01-01T00:00:00+01:00:00",
        "2024-01-01T00:00Z",
        "20240101T000000Z",
        "2024-01-01T00:00:00Z[UTC]",
        "2024-01-01T00:00:00,1Z",
        "2024-01-01T00:00:00.Z",
        "2024-01-01T00:00:00",
        "2024-01-01",
        "",
        "garbage",
        " 2024-01-01T00:00:00Z",
        "2024-01-01T00:00:00Z ",
        "2024-01-01T00:00:00\n",
        "2024-01-01T00:00:00Z\0",
        "+2024-01-01T00:00:00Z",
        "-0001-01-01T00:00:00Z",
        "2024-1-1T0:0:0Z",
        "2024-01-01T00-00-00",
        "1-1-1T1-1-1",
        "2024-02-29T23-59-60",
        "2024-02-29T23-59-61",
        " 2024- 2- 29T 1- 2- 3",
        "2024-\u{2003}2-29T1-2-3",
        "2024-01-01T00-00-00 ",
        "2024-01-01t00-00-00",
        "+10000-01-01T00-00-00",
        "+12000-02-29T23-59-60",
        "-12000-02-29T23-59-60",
        "+12100-02-29T00-00-00",
        "+262142-12-31T23-59-60",
        "+262143-01-01T00-00-00",
        "-262143-01-01T00-00-00",
        "-262144-01-01T00-00-00",
        "10000-01-01T00-00-00",
        "+00002024-01-01T00-00-00",
        "- 2024-01-01T00-00-00",
        "+9223372036854775808-01-01T00-00-00",
    ];
    for input in cases {
        assert_compatible(input);
        println!(
            "{}",
            serde_json::json!({
                "input": input,
                "beforeRfc3339": representation(original_rfc3339(input)),
                "afterRfc3339": representation(parse_rfc3339(input).ok()),
                "beforeSession": representation(original_session(input)),
                "afterSession": representation(parse_session_timestamp(input)),
            })
        );
    }
}

#[test]
fn timestamp_grammar_mutations_preserve_acceptance() {
    for seed in [
        "2024-02-29T23:59:60.123456789123+23:59",
        "2024-02-29T23-59-60",
    ] {
        for index in 0..seed.len() {
            for replacement in 0u8..=127 {
                let mut bytes = seed.as_bytes().to_vec();
                bytes[index] = replacement;
                let input = String::from_utf8(bytes).unwrap();
                assert_compatible(&input);
            }
        }
    }
}

#[test]
fn historical_calendar_boundaries_preserve_values() {
    for year in [
        -262144, -262143, -12000, -10000, -9999, -400, -1, 0, 1, 1900, 2000, 2024, 9999, 10000,
        12000, 12100, 262142, 262143,
    ] {
        for month in [0, 1, 2, 4, 12, 13] {
            for day in [0, 1, 28, 29, 30, 31, 32] {
                for second in [0, 59, 60, 61] {
                    let input = format!("{year:+}- {month}- {day}T23-59-{second}");
                    assert_compatible(&input);
                }
            }
        }
    }
}
