use atlas_core::{due_between, is_due_today};

// Miércoles 7 de enero de 2026.
const TODAY: &str = "2026-01-07";

#[test]
fn today_and_overdue_items_are_due_today() {
    assert!(is_due_today(Some(TODAY), TODAY));
    assert!(is_due_today(Some("2026-01-06"), TODAY));
    assert!(is_due_today(Some("2025-12-31"), TODAY));
}

#[test]
fn future_undated_and_invalid_items_are_never_due_today() {
    assert!(!is_due_today(Some("2026-01-08"), TODAY));
    assert!(!is_due_today(None, TODAY));
    assert!(!is_due_today(Some("2026-02-30"), TODAY));
    assert!(!is_due_today(Some("no-es-fecha"), TODAY));
    assert!(!is_due_today(Some(TODAY), "2026-13-01"));
    assert!(!is_due_today(Some(TODAY), ""));
}

#[test]
fn due_between_is_inclusive_and_rejects_bad_ranges_or_dates() {
    assert!(due_between(Some("2026-01-01"), "2026-01-01", "2026-01-31"));
    assert!(due_between(Some("2026-01-31"), "2026-01-01", "2026-01-31"));
    assert!(due_between(Some("2026-01-15"), "2026-01-01", "2026-01-31"));
    assert!(!due_between(Some("2025-12-31"), "2026-01-01", "2026-01-31"));
    assert!(!due_between(Some("2026-02-01"), "2026-01-01", "2026-01-31"));
    assert!(!due_between(None, "2026-01-01", "2026-01-31"));
    assert!(!due_between(Some("2026-01-15"), "2026-01-31", "2026-01-01"));
    assert!(!due_between(Some("2026-02-29"), "2026-01-01", "2026-12-31"));
    assert!(!due_between(Some("2026-01-01"), "2026-01-01", "2026-01-32"));
    assert!(due_between(Some("2028-02-29"), "2028-02-01", "2028-02-29"));
}

#[test]
fn selects_only_today_and_overdue_from_dated_captures() {
    let captures: Vec<(i64, Option<&str>)> = vec![
        (1, Some("2026-01-05")), // overdue
        (2, Some("2026-01-07")), // today
        (3, Some("2026-01-08")), // future
        (4, None),               // undated
        (5, Some("2026-02-30")), // impossible date
    ];
    let due: Vec<i64> = captures
        .iter()
        .filter(|(_, due_date)| is_due_today(*due_date, TODAY))
        .map(|(id, _)| *id)
        .collect();
    assert_eq!(due, vec![1, 2]);
}
