//! Due-today selection over dated captures (S1, S5).
//!
//! Pure Rust with no clock: every check takes an explicit `YYYY-MM-DD` day.
//! Missing, malformed or impossible dates are never guessed and never count as
//! due.

/// True when `raw` is a real calendar date in `YYYY-MM-DD` form.
pub fn is_valid_date(raw: &str) -> bool {
    parse_date(raw).is_some()
}

/// True when the dated capture is due on or before `today`: today's items and
/// overdue items both belong in the in-app banner (S1).
pub fn is_due_today(due_date: Option<&str>, today: &str) -> bool {
    let (Some(due), Some(day)) = (due_date.and_then(parse_date), parse_date(today)) else {
        return false;
    };
    due <= day
}

/// True when the dated capture falls inside the inclusive `from..=to` range.
/// Invalid dates or an inverted range never match.
pub fn due_between(due_date: Option<&str>, from: &str, to: &str) -> bool {
    let (Some(due), Some(start), Some(end)) = (
        due_date.and_then(parse_date),
        parse_date(from),
        parse_date(to),
    ) else {
        return false;
    };
    due >= start && due <= end
}

/// Parse `YYYY-MM-DD` into days since 1970-01-01 after validating the calendar.
fn parse_date(raw: &str) -> Option<i64> {
    let bytes = raw.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year = parse_digits(&raw[0..4])? as i64;
    let month = parse_digits(&raw[5..7])? as i64;
    let day = parse_digits(&raw[8..10])? as i64;
    if year < 1 || !(1..=12).contains(&month) {
        return None;
    }
    let days_in_month = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if is_leap(year) {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    if !(1..=days_in_month).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

fn parse_digits(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days since 1970-01-01 (Howard Hinnant's civil-from-days inverse).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
