//! Markdown/Obsidian export rendering (S2, S3).
//!
//! Pure text rendering: the server owns the filesystem so the core stays free
//! of I/O. Notes carry Obsidian frontmatter, task checkboxes and `[[links]]`,
//! and never invent a section for data that is not there.

use crate::{Area, Capture, CaptureKind, DayEntry};

/// Render `diario/YYYY-MM-DD.md`. `areas` are the chosen areas to link as
/// `[[Area]]`; an empty list renders no link section.
pub fn render_day(day: &DayEntry, areas: &[Area]) -> String {
    let mut out = String::new();
    out.push_str("---\n");
    out.push_str(&format!("date: {}\n", day.date));
    if let Some(mood) = day.mood {
        out.push_str(&format!("mood: {mood}\n"));
    }
    out.push_str(&format!("done: {}/{}\n", day.done_count(), day.items.len()));
    out.push_str("tags: [diario]\n");
    out.push_str("---\n");
    out.push_str(&format!("\n# {}\n", day.date));

    if !day.items.is_empty() {
        out.push_str("\n## Prioridades\n");
        for item in &day.items {
            let mark = if item.done { "x" } else { " " };
            out.push_str(&format!("- [{mark}] {}\n", item.text));
        }
    }

    if !areas.is_empty() {
        out.push_str("\n## Áreas\n");
        for area in areas {
            out.push_str(&format!("[[{}]]\n", area.label()));
        }
    }

    if let Some(note) = &day.note {
        out.push_str("\n## Nota\n");
        out.push_str(note);
        out.push('\n');
    }

    out
}

/// Render `areas/<Area>.md`. A day link is added for each day passed in; an
/// area without a goal still gets its note, just without the Meta section.
pub fn render_area(area: Area, goal: Option<&str>, days: &[DayEntry]) -> String {
    let mut out = format!("# {}\n", area.label());

    if let Some(goal) = goal.map(str::trim).filter(|text| !text.is_empty()) {
        out.push_str("\n## Meta\n");
        out.push_str(goal);
        out.push('\n');
    }

    let dates: Vec<&str> = days
        .iter()
        .map(|day| day.date.as_str())
        .filter(|date| !date.is_empty())
        .collect();
    if !dates.is_empty() {
        out.push_str("\n## Días\n");
        for date in dates {
            out.push_str(&format!("- [[{date}]]\n"));
        }
    }

    out
}

/// Render `capturas.md`, grouping captures by kind and omitting empty groups.
pub fn render_captures(captures: &[Capture]) -> String {
    let mut out = String::from("# Capturas\n");
    for kind in [
        CaptureKind::Idea,
        CaptureKind::Tarea,
        CaptureKind::Recordatorio,
        CaptureKind::Gasto,
    ] {
        let items: Vec<&Capture> = captures.iter().filter(|c| c.kind == kind).collect();
        if items.is_empty() {
            continue;
        }
        out.push_str(&format!("\n## {}\n", kind.label()));
        for capture in items {
            match capture.amount {
                Some(amount) => out.push_str(&format!("- {} — {}\n", capture.text, amount)),
                None => out.push_str(&format!("- {}\n", capture.text)),
            }
        }
    }
    out
}
