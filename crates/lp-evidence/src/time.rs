//! Strict RFC 3339 timestamp check. Times are supplied by the caller and stored as given; the
//! crate never reads a clock (EV-05).

fn digits(s: &[u8], from: usize, n: usize) -> Option<u32> {
    let part = s.get(from..from + n)?;
    let mut v = 0_u32;
    for c in part {
        if !c.is_ascii_digit() {
            return None;
        }
        v = v * 10 + u32::from(c - b'0');
    }
    Some(v)
}

const fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        2 if (year.is_multiple_of(4) && !year.is_multiple_of(100)) || year.is_multiple_of(400) => {
            29
        }
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Checks an RFC 3339 `date-time` (§5.6) in the strict form
/// `YYYY-MM-DDTHH:MM:SS[.fraction](Z|+HH:MM|-HH:MM)`, upper-case `T` and `Z`, fraction of 1 to
/// 9 digits, calendar-valid date, second 60 allowed (leap second, as RFC 3339 allows).
///
/// # Errors
/// A message naming what is wrong.
pub fn check_rfc3339(text: &str) -> Result<(), String> {
    let s = text.as_bytes();
    let err = || {
        format!(
            "{text:?} is not an RFC 3339 date-time such as 2026-12-16T09:30:00Z or 2026-12-16T10:30:00+01:00"
        )
    };
    let year = digits(s, 0, 4).ok_or_else(err)?;
    let month = digits(s, 5, 2).ok_or_else(err)?;
    let day = digits(s, 8, 2).ok_or_else(err)?;
    let hour = digits(s, 11, 2).ok_or_else(err)?;
    let minute = digits(s, 14, 2).ok_or_else(err)?;
    let second = digits(s, 17, 2).ok_or_else(err)?;
    if s.get(4) != Some(&b'-')
        || s.get(7) != Some(&b'-')
        || s.get(10) != Some(&b'T')
        || s.get(13) != Some(&b':')
        || s.get(16) != Some(&b':')
    {
        return Err(err());
    }
    if !(1..=12).contains(&month)
        || day == 0
        || day > days_in_month(year, month)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return Err(err());
    }
    let mut i = 19;
    if s.get(i) == Some(&b'.') {
        let n = s[i + 1..].iter().take_while(|c| c.is_ascii_digit()).count();
        if !(1..=9).contains(&n) {
            return Err(err());
        }
        i += 1 + n;
    }
    match s.get(i) {
        Some(b'Z') if s.len() == i + 1 => Ok(()),
        Some(b'+' | b'-') if s.len() == i + 6 => {
            let oh = digits(s, i + 1, 2).ok_or_else(err)?;
            let om = digits(s, i + 4, 2).ok_or_else(err)?;
            if s[i + 3] != b':' || oh > 23 || om > 59 {
                return Err(err());
            }
            Ok(())
        }
        _ => Err(err()),
    }
}

#[cfg(test)]
mod tests {
    use super::check_rfc3339;

    #[test]
    fn accepts_strict_forms() {
        for ok in [
            "2026-12-16T09:30:00Z",
            "2026-12-16T09:30:00.5Z",
            "2026-12-16T09:30:00.123456789+01:00",
            "2024-02-29T23:59:60-05:30",
            "2000-02-29T00:00:00Z",
        ] {
            assert!(check_rfc3339(ok).is_ok(), "{ok}");
        }
    }

    #[test]
    fn rejects_everything_else() {
        for bad in [
            "",
            "2026-12-16",
            "2026-12-16 09:30:00Z",
            "2026-12-16t09:30:00z",
            "2026-13-16T09:30:00Z",
            "2026-02-29T09:30:00Z",
            "1900-02-29T09:30:00Z",
            "2026-12-16T24:00:00Z",
            "2026-12-16T09:30:00",
            "2026-12-16T09:30:00.Z",
            "2026-12-16T09:30:00.1234567890Z",
            "2026-12-16T09:30:00+0100",
            "2026-12-16T09:30:00+01:00 ",
            "2026-12-16T09:30:00Zx",
            "+2026-12-16T09:30:00Z",
        ] {
            assert!(check_rfc3339(bad).is_err(), "{bad}");
        }
    }
}
