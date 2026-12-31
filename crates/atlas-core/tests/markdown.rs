use atlas_core::markdown::{render_area, render_captures, render_day};
use atlas_core::{Area, Capture, CaptureKind, DayEntry};

fn day(date: &str) -> DayEntry {
    DayEntry::new(date, vec!["Uno".into(), "Dos".into(), "Tres".into()])
}

#[test]
fn day_note_carries_obsidian_frontmatter() {
    let mut d = day("2026-01-05");
    d.toggle(0).unwrap();
    d.set_mood(7).unwrap();
    d.set_note("Me trabé con lo segundo");

    let md = render_day(&d, &[Area::Salud, Area::Trabajo]);

    assert!(md.starts_with("---\n"), "frontmatter must open the note: {md}");
    assert!(md.contains("date: 2026-01-05"));
    assert!(md.contains("mood: 7"));
    assert!(md.contains("done: 1/3"));
    assert!(md.contains("tags:"));
    let close = md[4..].find("\n---\n").expect("frontmatter must close");
    assert!(close < md.len());
}

#[test]
fn priorities_are_github_task_checkboxes() {
    let mut d = day("2026-01-05");
    d.toggle(0).unwrap();

    let md = render_day(&d, &[]);

    assert!(md.contains("- [x] Uno"), "done priority as [x]: {md}");
    assert!(md.contains("- [ ] Dos"), "pending priority as [ ]: {md}");
    assert!(md.contains("- [ ] Tres"));
}

#[test]
fn day_note_links_to_area_notes() {
    let d = day("2026-01-05");
    let md = render_day(&d, &[Area::Salud, Area::Trabajo]);

    assert!(md.contains("[[Salud]]"));
    assert!(md.contains("[[Trabajo]]"));
    assert!(!md.contains("[[Estudios]]"));
}

#[test]
fn a_day_without_reading_has_no_mood_line() {
    let d = day("2026-01-05");
    let md = render_day(&d, &[Area::Salud]);

    assert!(!md.contains("mood"), "no mood line when there is no reading: {md}");
}

#[test]
fn a_day_with_a_note_renders_the_note_section() {
    let mut d = day("2026-01-05");
    d.set_note("Me trabé con lo segundo");
    let md = render_day(&d, &[]);

    assert!(md.contains("## Nota"));
    assert!(md.contains("Me trabé con lo segundo"));
}

#[test]
fn a_day_without_a_note_has_no_note_section() {
    let d = day("2026-01-05");
    let md = render_day(&d, &[]);

    assert!(!md.contains("## Nota"), "no note section when there is no note: {md}");
    assert!(!md.contains("Nota"));
}

#[test]
fn an_area_without_a_goal_still_gets_a_note() {
    let md = render_area(Area::Salud, None, &[]);

    assert!(md.starts_with("# Salud\n"), "area heading: {md}");
    assert!(!md.contains("## Meta"), "no invented goal section: {md}");
}

#[test]
fn area_note_links_its_days_and_shows_its_goal() {
    let a = day("2026-01-01");
    let b = day("2026-01-05");
    let md = render_area(Area::Salud, Some("Correr tres veces por semana"), &[a, b]);

    assert!(md.starts_with("# Salud\n"));
    assert!(md.contains("Correr tres veces por semana"));
    assert!(md.contains("[[2026-01-01]]"));
    assert!(md.contains("[[2026-01-05]]"));
}

#[test]
fn captures_note_lists_every_capture_by_kind() {
    let captures = vec![
        Capture {
            kind: CaptureKind::Idea,
            text: "Una app para organizar la heladera".into(),
            amount: None,
        },
        Capture {
            kind: CaptureKind::Gasto,
            text: "Café".into(),
            amount: Some(2500.0),
        },
    ];

    let md = render_captures(&captures);

    assert!(md.starts_with("# Capturas\n"));
    assert!(md.contains("## Idea"));
    assert!(md.contains("Una app para organizar la heladera"));
    assert!(md.contains("## Gasto"));
    assert!(md.contains("Café"));
    assert!(md.contains("2500"));
    assert!(!md.contains("## Tarea"));
}

#[test]
fn an_empty_captures_note_invents_nothing() {
    let md = render_captures(&[]);

    assert!(md.starts_with("# Capturas\n"));
    assert!(!md.contains("## "), "no kind sections when there are no captures: {md}");
    assert!(!md.contains("- "), "no bullet items when there are no captures: {md}");
}
