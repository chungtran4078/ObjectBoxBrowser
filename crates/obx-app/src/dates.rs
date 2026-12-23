//! ISO 8601 in UTC, without a date library.

/// Formats a time given in units of 1/`per_second` seconds since 1970. Returns None outside the
/// years 0 to 9999, where the format is not defined.
pub fn iso(value: i64, per_second: i64) -> Option<String> {
    let digits = per_second.ilog10() as usize;
    let (seconds, fraction) = (value.div_euclid(per_second), value.rem_euclid(per_second));
    let (days, time) = (seconds.div_euclid(86400), seconds.rem_euclid(86400));
    let (year, month, day) = civil(days);
    (0..=9999).contains(&year).then(|| {
        let (hour, minute, second) = (time / 3600, time / 60 % 60, time % 60);
        format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{fraction:0digits$}Z"
        )
    })
}

/// Days since 1970 to a Gregorian date, after Howard Hinnant's `civil_from_days`.
fn civil(days: i64) -> (i64, i64, i64) {
    let days = days + 719_468;
    let era = days.div_euclid(146_097);
    let day_of_era = days.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * shifted + 2) / 5 + 1;
    let month = if shifted < 10 { shifted + 3 } else { shifted - 9 };
    (year_of_era + era * 400 + i64::from(month <= 2), month, day)
}

#[cfg(test)]
mod tests {
    use super::iso;

    #[test]
    fn formats_dates() {
        let cases = [
            (0, "1970-01-01T00:00:00.000Z"),
            (-1, "1969-12-31T23:59:59.999Z"),
            (951_782_400_000, "2000-02-29T00:00:00.000Z"),
            (1_750_000_000_123, "2025-06-15T15:06:40.123Z"),
            (253_402_300_799_999, "9999-12-31T23:59:59.999Z"),
        ];
        for (ms, text) in cases {
            assert_eq!(iso(ms, 1000).as_deref(), Some(text));
        }
        let nano = iso(1_750_000_000_123_456_789, 1_000_000_000);
        assert_eq!(nano.as_deref(), Some("2025-06-15T15:06:40.123456789Z"));
        assert_eq!(iso(i64::MAX, 1000), None);
        assert_eq!(iso(i64::MIN, 1000), None);
    }
}
