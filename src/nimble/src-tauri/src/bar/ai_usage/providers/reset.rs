//! Provider reset times are Unix seconds, UTC dates or RFC 3339 timestamps.

use serde_json::Value;

pub(super) fn timestamp(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| parse(value.as_str()?))
        .filter(|&at| at > 0)
}

fn number(digits: &[u8]) -> Option<i64> {
    digits.iter().try_fold(0, |number, &digit| {
        digit
            .is_ascii_digit()
            .then(|| number * 10 + i64::from(digit - b'0'))
    })
}

fn parse(value: &str) -> Option<i64> {
    let [y1, y2, y3, y4, b'-', m1, m2, b'-', d1, d2, time @ ..] = value.as_bytes() else {
        return None;
    };
    let year = number(&[*y1, *y2, *y3, *y4])?;
    let month = number(&[*m1, *m2])?;
    let day = number(&[*d1, *d2])?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let month_days = match month {
        2 => 28 + i64::from(leap),
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => return None,
    };
    if !(1..=month_days).contains(&day) {
        return None;
    }
    // Count days from 1970, starting the leap-year cycle in March.
    let year = year - i64::from(month <= 2);
    let era = year.div_euclid(400);
    let year_of_era = year.rem_euclid(400);
    let march_month = if month > 2 { month - 3 } else { month + 9 };
    let days = era * 146_097 + year_of_era * 365 + year_of_era / 4 - year_of_era / 100
        + (153 * march_month + 2) / 5
        + day
        - 1
        - 719_468;
    if time.is_empty() {
        return Some(days * 86_400);
    }
    let [b'T' | b't', h1, h2, b':', m1, m2, b':', s1, s2, zone @ ..] = time else {
        return None;
    };
    let hour = number(&[*h1, *h2])?;
    let minute = number(&[*m1, *m2])?;
    let second = number(&[*s1, *s2])?;
    if hour > 23 || minute > 59 || second > 60 {
        return None;
    }
    let zone = if let [b'.', fractional @ ..] = zone {
        let digits = fractional
            .iter()
            .take_while(|digit| digit.is_ascii_digit())
            .count();
        if digits == 0 {
            return None;
        }
        &fractional[digits..]
    } else {
        zone
    };
    let offset = match zone {
        [b'Z' | b'z'] => 0,
        [sign @ (b'+' | b'-'), h1, h2, b':', m1, m2] => {
            let hours = number(&[*h1, *h2])?;
            let minutes = number(&[*m1, *m2])?;
            if hours > 23 || minutes > 59 {
                return None;
            }
            (hours * 3600 + minutes * 60) * if *sign == b'+' { 1 } else { -1 }
        }
        _ => return None,
    };
    Some(days * 86_400 + hour * 3600 + minute * 60 + second - offset)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalises_utc_offset_fraction_and_date_only() {
        assert_eq!(timestamp(&json!("2024-02-29")), Some(1_709_164_800));
        assert_eq!(
            timestamp(&json!("2024-02-29T09:30:00.123456+09:30")),
            Some(1_709_164_800)
        );
        assert_eq!(
            timestamp(&json!("2024-02-28T18:00:00-06:00")),
            Some(1_709_164_800)
        );
        assert_eq!(
            timestamp(&json!("2024-02-29T00:00:00Z")),
            Some(1_709_164_800)
        );
        assert_eq!(timestamp(&json!(42)), Some(42));
        for invalid in [
            json!(0),
            json!("2023-02-29"),
            json!("2024-02-29T00:00:00"),
            json!("2024-01-01T24:00:00Z"),
            json!("2024-01-01T00:00:00+00:60"),
            json!("2024-01-01T00:00:00.Z"),
        ] {
            assert_eq!(timestamp(&invalid), None, "{invalid}");
        }
    }
}
