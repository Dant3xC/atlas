//! Local search helpers: safe FTS5 queries and accent/case-insensitive matching.
//!
//! Everything here is plain Rust over text, so search stays free and offline
//! (S2) and malformed input can never reach SQLite's MATCH parser (S3).

/// Lowercase and strip common Latin diacritics so "CafÉ" and "café" compare
/// equal (S4). Also drops combining marks from decomposed input.
fn normalize(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .filter_map(|c| match c {
            'á' | 'à' | 'ä' | 'â' | 'ã' | 'å' => Some('a'),
            'é' | 'è' | 'ë' | 'ê' => Some('e'),
            'í' | 'ì' | 'ï' | 'î' => Some('i'),
            'ó' | 'ò' | 'ö' | 'ô' | 'õ' => Some('o'),
            'ú' | 'ù' | 'ü' | 'û' => Some('u'),
            'ñ' => Some('n'),
            'ç' => Some('c'),
            '\u{0300}'..='\u{036f}' => None,
            other => Some(other),
        })
        .collect()
}

/// Turn free-form user input into safe FTS5 terms.
///
/// Only alphanumeric words survive, normalized to lowercase and accent-free;
/// quotes, punctuation and FTS operators (`AND`, `OR`, `NOT`, `NEAR`) are
/// stripped instead of reaching MATCH. Returns the words joined by single
/// spaces, or an empty string when nothing searchable remains.
pub fn sanitize_query(raw: &str) -> String {
    normalize(raw)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .filter(|token| !matches!(*token, "and" | "or" | "not" | "near"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether `text` contains every word of `query`, case- and
/// accent-insensitively. An empty or symbol-only query matches nothing.
pub fn text_matches(text: &str, query: &str) -> bool {
    let cleaned = sanitize_query(query);
    if cleaned.is_empty() {
        return false;
    }
    let haystack = normalize(text);
    let hay_tokens: Vec<&str> = haystack
        .split(|c: char| !c.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .collect();
    cleaned
        .split(' ')
        .all(|wanted| hay_tokens.iter().any(|token| *token == wanted))
}
