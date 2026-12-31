//! "Tu día de hoy": the three priorities of the day, how it went and the streak.
//!
//! Everything here is deterministic and local: no model, no network, no key
//! (S4). Dates are plain `YYYY-MM-DD` strings validated as real calendar dates.

use serde::{Deserialize, Serialize};
use std::fmt;

/// One priority of the day.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayItem {
    pub text: String,
    pub done: bool,
}

/// A single calendar day, from its three planned priorities to its reading.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DayEntry {
    pub date: String,
    pub items: Vec<DayItem>,
    pub mood: Option<u8>,
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DayError {
    OutOfRange,
}

impl fmt::Display for DayError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DayError::OutOfRange => f.write_str("Ese valor está fuera de rango."),
        }
    }
}

impl std::error::Error for DayError {}

impl DayEntry {
    /// A day starts from its priorities, all untouched. Invalid dates produce an
    /// empty day (no priorities) so they can never count towards a streak.
    pub fn new(date: &str, items: Vec<String>) -> Self {
        let valid = parse_date(date).is_some();
        DayEntry {
            date: if valid { date.to_string() } else { String::new() },
            items: if valid {
                items
                    .into_iter()
                    .map(|text| DayItem { text, done: false })
                    .collect()
            } else {
                Vec::new()
            },
            mood: None,
            note: None,
        }
    }

    /// Mark or unmark one priority. Out-of-range indices leave the day unchanged.
    pub fn toggle(&mut self, index: usize) -> Result<(), DayError> {
        let item = self.items.get_mut(index).ok_or(DayError::OutOfRange)?;
        item.done = !item.done;
        Ok(())
    }

    pub fn done_count(&self) -> usize {
        self.items.iter().filter(|item| item.done).count()
    }

    /// A day is closed once it has a 1–10 reading.
    pub fn is_closed(&self) -> bool {
        self.mood.is_some()
    }

    /// Record "¿cómo te fue?" (1–10). Rejected values leave the day unchanged.
    pub fn set_mood(&mut self, mood: u8) -> Result<(), DayError> {
        if !(1..=10).contains(&mood) {
            return Err(DayError::OutOfRange);
        }
        self.mood = Some(mood);
        Ok(())
    }

    /// Set or clear the optional free-text note.
    pub fn set_note(&mut self, note: &str) {
        let trimmed = note.trim();
        self.note = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
    }
}

/// Consecutive calendar days (ending at the most recent day with progress) where
/// at least one priority was completed. Insertion order does not matter and a
/// gap breaks the streak.
pub fn streak(days: &[DayEntry]) -> usize {
    let mut dates: Vec<i64> = days
        .iter()
        .filter(|day| day.done_count() > 0)
        .filter_map(|day| parse_date(&day.date))
        .collect();
    if dates.is_empty() {
        return 0;
    }
    dates.sort_unstable();
    dates.dedup();

    let mut run = 1usize;
    let mut prev = dates[dates.len() - 1];
    for &date in dates.iter().rev().skip(1) {
        if date == prev - 1 {
            run += 1;
            prev = date;
        } else {
            break;
        }
    }
    run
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
    if !s.bytes().all(|b| b.is_ascii_digit()) {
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
