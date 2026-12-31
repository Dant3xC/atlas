use atlas_core::{streak, DayEntry, DayError};

fn entry(date: &str) -> DayEntry {
    DayEntry::new(date, vec!["Uno".into(), "Dos".into(), "Tres".into()])
}

#[test]
fn a_day_starts_from_its_three_priorities_untouched() {
    let day = entry("2026-01-05");
    assert_eq!(day.items.len(), 3);
    assert!(day.items.iter().all(|i| !i.done));
    assert_eq!(day.done_count(), 0);
    assert!(!day.is_closed());
}

#[test]
fn toggling_marks_and_unmarks() {
    let mut day = entry("2026-01-05");
    day.toggle(1).unwrap();
    assert!(day.items[1].done);
    assert_eq!(day.done_count(), 1);
    day.toggle(1).unwrap();
    assert!(!day.items[1].done);
    assert_eq!(day.done_count(), 0);
}

#[test]
fn rejects_an_index_that_does_not_exist_without_changing_anything() {
    let mut day = entry("2026-01-05");
    assert_eq!(day.toggle(9), Err(DayError::OutOfRange));
    assert_eq!(day.done_count(), 0);
}

#[test]
fn mood_is_validated_and_closes_the_day() {
    let mut day = entry("2026-01-05");
    assert_eq!(day.set_mood(0), Err(DayError::OutOfRange));
    assert_eq!(day.set_mood(11), Err(DayError::OutOfRange));
    assert!(!day.is_closed());
    day.set_mood(7).unwrap();
    assert_eq!(day.mood, Some(7));
    assert!(day.is_closed());
}

#[test]
fn a_note_can_be_set_and_cleared() {
    let mut day = entry("2026-01-05");
    day.set_note("  Me trabé con lo segundo  ");
    assert_eq!(day.note.as_deref(), Some("Me trabé con lo segundo"));
    day.set_note("   ");
    assert_eq!(day.note, None);
}

#[test]
fn streak_counts_consecutive_days_with_progress() {
    let mut a = entry("2026-01-01");
    let mut b = entry("2026-01-02");
    let mut c = entry("2026-01-03");
    a.toggle(0).unwrap();
    b.toggle(0).unwrap();
    c.toggle(1).unwrap();

    // Out of order on purpose: the streak must not depend on insertion order.
    assert_eq!(streak(&[c, a, b]), 3);
}

#[test]
fn a_gap_breaks_the_streak() {
    let mut a = entry("2026-01-01");
    let mut c = entry("2026-01-03");
    a.toggle(0).unwrap();
    c.toggle(0).unwrap();
    assert_eq!(streak(&[a, c]), 1);
}

#[test]
fn a_day_with_nothing_done_does_not_count() {
    let mut a = entry("2026-01-01");
    let b = entry("2026-01-02");
    a.toggle(0).unwrap();
    assert_eq!(streak(&[a, b]), 1);
}

#[test]
fn accepts_only_real_dates() {
    assert!(DayEntry::new("2026-13-40", vec![]).items.is_empty());
    assert_eq!(streak(&[entry("no-es-fecha")]), 0);
}
