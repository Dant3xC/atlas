use atlas_core::{sanitize_query, text_matches};

#[test]
fn sanitize_query_keeps_words_and_strips_fts_syntax_and_quotes() {
    assert_eq!(
        sanitize_query("\"CafÉ\" AND (médico*) OR NOT NEAR(gato, perro)"),
        "cafe medico gato perro"
    );
}

#[test]
fn sanitize_query_returns_empty_for_only_symbols() {
    assert_eq!(sanitize_query("  \"*()^:-+  "), "");
}

#[test]
fn text_matches_is_accent_and_case_insensitive() {
    assert!(text_matches("Turno con el médico", "medico"));
    assert!(text_matches("Tomar café", "CafÉ"));
    assert!(text_matches("CafÉ con leche", "cafe"));
}

#[test]
fn text_matches_requires_every_word_of_a_multi_word_query() {
    assert!(text_matches("Llamar al médico mañana", "medico manana"));
    assert!(!text_matches("Llamar al médico", "medico dentista"));
}

#[test]
fn malformed_symbol_only_query_matches_nothing() {
    assert!(!text_matches("cualquier texto", "  \"*()^:-+  "));
    assert!(!text_matches("texto", ""));
    assert!(!text_matches("texto", "   "));
}
