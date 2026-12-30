use atlas_core::{classify, CaptureError, CaptureKind};

#[test]
fn classifies_an_expense_and_reads_the_amount() {
    let c = classify("Gasté 15000 en comida").unwrap();
    assert_eq!(c.kind, CaptureKind::Gasto);
    assert_eq!(c.amount, Some(15000.0));
}

#[test]
fn classifies_a_reminder() {
    let c = classify("Recordame mañana llamar al médico").unwrap();
    assert_eq!(c.kind, CaptureKind::Recordatorio);
}

#[test]
fn says_an_expense_verb_with_amount_is_money() {
    let c = classify("pagué 3200 de internet").unwrap();
    assert_eq!(c.kind, CaptureKind::Gasto);
    assert_eq!(c.amount, Some(3200.0));
}

#[test]
fn classifies_a_task_without_money() {
    let c = classify("Tengo que pagar el alquiler").unwrap();
    assert_eq!(c.kind, CaptureKind::Tarea);
    assert_eq!(c.amount, None);
}

#[test]
fn an_infinitive_verb_is_a_task() {
    let c = classify("Llamar al médico").unwrap();
    assert_eq!(c.kind, CaptureKind::Tarea);
}

#[test]
fn everything_else_is_an_idea() {
    let c = classify("Una app para organizar la heladera").unwrap();
    assert_eq!(c.kind, CaptureKind::Idea);
}

#[test]
fn rejects_empty_capture() {
    assert_eq!(classify("   "), Err(CaptureError::Empty));
}

#[test]
fn keeps_the_text_trimmed_and_untouched() {
    let c = classify("  Idea: mapa de la ciudad  ").unwrap();
    assert_eq!(c.text, "Idea: mapa de la ciudad");
}

#[test]
fn a_dollar_sign_alone_means_money() {
    let c = classify("$2500 café").unwrap();
    assert_eq!(c.kind, CaptureKind::Gasto);
    assert_eq!(c.amount, Some(2500.0));
}
