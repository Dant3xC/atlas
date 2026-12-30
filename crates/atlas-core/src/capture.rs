//! Instant capture: ATLAS takes whatever the user throws at it and files it.
//!
//! Classification is plain Rust over Spanish text so it costs nothing, needs no
//! network and works with the phone in airplane mode (S2).

use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CaptureKind {
    Idea,
    Tarea,
    Recordatorio,
    Gasto,
}

impl CaptureKind {
    pub fn label(self) -> &'static str {
        match self {
            CaptureKind::Idea => "Idea",
            CaptureKind::Tarea => "Tarea",
            CaptureKind::Recordatorio => "Recordatorio",
            CaptureKind::Gasto => "Gasto",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Capture {
    pub kind: CaptureKind,
    pub text: String,
    pub amount: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureError {
    Empty,
}

impl fmt::Display for CaptureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CaptureError::Empty => f.write_str("No hay nada para guardar."),
        }
    }
}

impl std::error::Error for CaptureError {}

/// File one piece of text as an idea, a task, a reminder or an expense.
pub fn classify(text: &str) -> Result<Capture, CaptureError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return Err(CaptureError::Empty);
    }
    let norm = normalize(trimmed);
    let amount = extract_amount(trimmed);

    let kind = if is_reminder(&norm) {
        CaptureKind::Recordatorio
    } else if is_money(&norm, amount) {
        CaptureKind::Gasto
    } else if is_task(&norm) {
        CaptureKind::Tarea
    } else {
        CaptureKind::Idea
    };

    Ok(Capture {
        kind,
        text: trimmed.to_string(),
        amount: if kind == CaptureKind::Gasto {
            amount
        } else {
            None
        },
    })
}

/// Lowercase, accent-free text so matching does not miss "Gasté" vs "gaste".
fn normalize(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'á' | 'à' | 'ä' | 'â' => 'a',
            'é' | 'è' | 'ë' | 'ê' => 'e',
            'í' | 'ì' | 'ï' | 'î' => 'i',
            'ó' | 'ò' | 'ö' | 'ô' => 'o',
            'ú' | 'ù' | 'ü' | 'û' => 'u',
            'ñ' => 'n',
            other => other,
        })
        .flat_map(|c| c.to_lowercase())
        .collect()
}

fn is_reminder(norm: &str) -> bool {
    const SIGNALS: [&str; 5] = [
        "recorda",
        "recuerda",
        "acordate",
        "no me olvide",
        "no te olvides",
    ];
    SIGNALS.iter().any(|s| norm.contains(s))
}

fn is_money(norm: &str, amount: Option<f64>) -> bool {
    if norm.contains('$') {
        return true;
    }
    const SIGNALS: [&str; 6] = ["gast", "pagu", "compre", "compr", "abone", "abono"];
    amount.is_some() && SIGNALS.iter().any(|s| norm.contains(s))
}

fn is_task(norm: &str) -> bool {
    let first = norm.split_whitespace().next().unwrap_or("");
    let infinitive = first.len() > 3
        && (first.ends_with("ar") || first.ends_with("er") || first.ends_with("ir"));
    if infinitive {
        return true;
    }
    const SIGNALS: [&str; 5] = ["tengo que", "hay que", "debo ", "pendiente", "llamar"];
    SIGNALS.iter().any(|s| norm.contains(s))
}

/// First run of digits in the text, honouring "." / "," separators.
fn extract_amount(text: &str) -> Option<f64> {
    let mut run = String::new();
    for ch in text.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == ',' {
            run.push(ch);
        } else if !run.is_empty() {
            break;
        }
    }
    parse_amount(&run)
}

fn parse_amount(raw: &str) -> Option<f64> {
    if !raw.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    let dots = raw.matches('.').count();
    let commas = raw.matches(',').count();
    let cleaned = if dots > 0 && commas > 0 {
        // The last separator is the decimal one.
        let last = raw.rfind(['.', ',']).unwrap();
        let (head, tail) = raw.split_at(last);
        format!("{}.{}", strip_seps(head), tail[1..].to_string())
    } else if dots + commas == 0 {
        raw.to_string()
    } else {
        let sep = if dots > 0 { '.' } else { ',' };
        let last = raw.rfind(sep).unwrap();
        let tail_len = raw.len() - last - 1;
        if tail_len == 3 && raw.matches(sep).count() == 1 {
            strip_seps(raw) // 2.500 is two thousand five hundred
        } else {
            let (head, tail) = raw.split_at(last);
            format!("{}.{}", strip_seps(head), tail[1..].to_string())
        }
    };
    cleaned.parse().ok()
}

fn strip_seps(s: &str) -> String {
    s.chars().filter(|c| *c != '.' && *c != ',').collect()
}
