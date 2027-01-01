//! Spanish date resolution against an explicit reference day (S3, S4, S5).
//!
//! Pure Rust with no clock and no model: every phrase is resolved relative to
//! the caller-supplied `YYYY-MM-DD` day. Clear phrases resolve to a real date;
//! anything unclear or contradictory yields `None` instead of guessing.

/// Resolve a Spanish date expression in `text` relative to `reference`
/// (`YYYY-MM-DD`). Returns `Some("YYYY-MM-DD")` or `None`.
pub fn resolve(text: &str, reference: &str) -> Option<String> {
    let reference_days = parse_date(reference)?;
    let normalized = normalize(text);
    let tokens: Vec<&str> = normalized
        .split(|c: char| !(c.is_alphanumeric() || c == '/'))
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.is_empty() {
        return None;
    }

    let mut candidates: Vec<i64> = Vec::new();
    let mut i = 0;
    while i < tokens.len() {
        let token = tokens[i];

        if token == "pasado" && tokens.get(i + 1) == Some(&"manana") {
            candidates.push(reference_days + 2);
            i += 2;
            continue;
        }

        if token == "manana" {
            let prev = if i > 0 { tokens[i - 1] } else { "" };
            let morning = matches!(
                prev,
                "la" | "esta" | "una" | "de" | "cada" | "por" | "pasado"
            );
            if !morning {
                candidates.push(reference_days + 1);
            }
            i += 1;
            continue;
        }

        if token == "hoy" {
            candidates.push(reference_days);
            i += 1;
            continue;
        }

        if let Some(target) = weekday_index(token) {
            let prev = if i > 0 { tokens[i - 1] } else { "" };
            let next = tokens.get(i + 1).copied().unwrap_or("");
            if prev == "el" && next != "pasado" && next != "anterior" {
                let mut ahead = (target - weekday(reference_days)).rem_euclid(7);
                if ahead == 0 {
                    ahead = 7;
                }
                candidates.push(reference_days + ahead);
            }
            i += 1;
            continue;
        }

        if token.contains('/') {
            if let Some(days) = resolve_slash(token, reference_days) {
                candidates.push(days);
            }
            i += 1;
            continue;
        }

        if is_digits(token) && tokens.get(i + 1) == Some(&"de") {
            if let Some(month) = tokens.get(i + 2).and_then(|m| month_index(m)) {
                let day = token.parse::<u32>().ok();
                if let Some(day) = day {
                    let has_year_marker = tokens.get(i + 3) == Some(&"de");
                    let resolved = if has_year_marker {
                        let year = tokens.get(i + 4).and_then(|y| parse_year(y));
                        year.and_then(|year| make_date(year, month, day))
                    } else {
                        next_occurrence(month, day, reference_days)
                    };
                    if let Some(days) = resolved {
                        candidates.push(days);
                    }
                    i += 3;
                    continue;
                }
            }
        }

        i += 1;
    }

    candidates.sort_unstable();
    candidates.dedup();
    if candidates.len() == 1 {
        Some(format_date(candidates[0]))
    } else {
        None
    }
}

fn normalize(s: &str) -> String {
    s.chars()
        .flat_map(|c| c.to_lowercase())
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .collect()
}

fn is_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn parse_year(s: &str) -> Option<u32> {
    if s.len() != 4 || !is_digits(s) {
        return None;
    }
    s.parse().ok()
}

fn weekday_index(token: &str) -> Option<i64> {
    match token {
        "lunes" => Some(0),
        "martes" => Some(1),
        "miercoles" => Some(2),
        "jueves" => Some(3),
        "viernes" => Some(4),
        "sabado" => Some(5),
        "domingo" => Some(6),
        _ => None,
    }
}

fn month_index(token: &str) -> Option<u32> {
    match token {
        "enero" => Some(1),
        "febrero" => Some(2),
        "marzo" => Some(3),
        "abril" => Some(4),
        "mayo" => Some(5),
        "junio" => Some(6),
        "julio" => Some(7),
        "agosto" => Some(8),
        "septiembre" | "setiembre" => Some(9),
        "octubre" => Some(10),
        "noviembre" => Some(11),
        "diciembre" => Some(12),
        _ => None,
    }
}

fn resolve_slash(token: &str, reference_days: i64) -> Option<i64> {
    let parts: Vec<&str> = token.split('/').collect();
    let (day, month, year) = match parts.as_slice() {
        [day, month] => (
            parse_u32(day)?,
            parse_u32(month)?,
            None,
        ),
        [day, month, year] => (
            parse_u32(day)?,
            parse_u32(month)?,
            Some(parse_year(year)?),
        ),
        _ => return None,
    };
    if day == 0 || month == 0 || month > 12 || day > 31 {
        return None;
    }
    match year {
        Some(year) => make_date(year, month, day),
        None => next_occurrence(month, day, reference_days),
    }
}

fn parse_u32(s: &str) -> Option<u32> {
    if !is_digits(s) {
        return None;
    }
    s.parse().ok()
}

/// Next valid date with `day`/`month` at or after the reference day.
fn next_occurrence(month: u32, day: u32, reference_days: i64) -> Option<i64> {
    let (ref_year, _, _) = civil_from_days(reference_days);
    for offset in 0..=400 {
        let year = ref_year + offset;
        if year > 9999 {
            break;
        }
        if let Some(days) = make_date(year as u32, month, day) {
            if days >= reference_days {
                return Some(days);
            }
        }
    }
    None
}

fn parse_date(raw: &str) -> Option<i64> {
    let bytes = raw.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let raw_parts = [&raw[0..4], &raw[5..7], &raw[8..10]];
    if !raw_parts.iter().all(|part| is_digits(part)) {
        return None;
    }
    let year = raw_parts[0].parse::<u32>().ok()?;
    let month = raw_parts[1].parse::<u32>().ok()?;
    let day = raw_parts[2].parse::<u32>().ok()?;
    make_date(year, month, day)
}

fn make_date(year: u32, month: u32, day: u32) -> Option<i64> {
    if year == 0 || !(1..=12).contains(&month) {
        return None;
    }
    let year = year as i64;
    let month = month as i64;
    let day = day as i64;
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
    if day < 1 || day > days_in_month {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

fn format_date(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

fn weekday(days: i64) -> i64 {
    // 1970-01-01 was a Thursday (index 3 with Monday = 0).
    (days + 3).rem_euclid(7)
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Days since 1970-01-01 (Howard Hinnant's civil-from-days).
fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = (if y >= 0 { y } else { y - 399 }) / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Inverse of `days_from_civil`.
fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719468;
    let era = (if z >= 0 { z } else { z - 146096 }) / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year, month, day)
}
