use atlas_core::assistant::{detect_intent, respond, Context, Intent};
use atlas_core::{Area, Capture, CaptureKind, DayEntry, GoalEntry, Profile};

fn profile() -> Profile {
    Profile {
        check_in: 7,
        areas: vec![Area::Salud, Area::Dinero],
        goals: vec![GoalEntry {
            area: Area::Salud,
            text: "Correr tres veces por semana".into(),
        }],
        daily_minutes: 30,
        normal_day: "Trabajo, almuerzo y un rato de lectura".into(),
        priority: Area::Salud,
    }
}

fn today() -> DayEntry {
    let mut day = DayEntry::new(
        "2026-01-05",
        vec![
            "Salud: Definí un horario fijo para moverte.".into(),
            "Reservá 30 minutos para vos, sin pantalla.".into(),
            "Contale a ATLAS cómo te fue.".into(),
        ],
    );
    day.toggle(0).unwrap();
    day.set_mood(7).unwrap();
    day.set_note("Me trabé con lo segundo".into());
    day
}

fn context() -> Context {
    let mut cafe_day = DayEntry::new("2026-01-04", vec![]);
    cafe_day.set_note("Tomar café después de almorzar");
    Context {
        profile: Some(profile()),
        today: Some(today()),
        streak: 2,
        captures: vec![
            Capture {
                kind: CaptureKind::Gasto,
                text: "Gasté 1500.5 en comida".into(),
                amount: Some(1500.5),
            },
            Capture {
                kind: CaptureKind::Gasto,
                text: "Gasté 2500 en transporte".into(),
                amount: Some(2500.0),
            },
            Capture {
                kind: CaptureKind::Recordatorio,
                text: "Turno con el médico".into(),
                amount: None,
            },
            Capture {
                kind: CaptureKind::Idea,
                text: "Una app para organizar la heladera".into(),
                amount: None,
            },
        ],
        days: vec![today(), cafe_day],
        retrieval: Vec::new(),
    }
}

#[test]
fn detects_spanish_phrasings_for_the_five_facets() {
    assert_eq!(detect_intent("¿Qué tengo que hacer hoy?"), Intent::Today);
    assert_eq!(detect_intent("¿Cuánto gasté este mes?"), Intent::Money);
    assert_eq!(detect_intent("¿Cómo viene mi racha?"), Intent::Streak);
    assert_eq!(detect_intent("¿Cuáles son mis metas?"), Intent::Profile);
    assert_eq!(detect_intent("estoy cansado"), Intent::Tired);
    assert_eq!(
        detect_intent("¿Qué anoté sobre el café?"),
        Intent::Search
    );
    assert_eq!(
        detect_intent("Me gustaría pintar el techo de azul"),
        Intent::Unknown
    );
}

#[test]
fn answers_how_am_i_doing_with_real_numbers() {
    for phrasing in ["¿Cómo vengo?", "como voy", "¿Cómo estoy?"] {
        let reply = respond(phrasing, &context());
        assert_eq!(reply.intent, Intent::Today, "phrasing: {phrasing}");
        assert!(reply.answer.contains("1/3"), "{}", reply.answer);
    }
}

#[test]
fn today_answer_quotes_real_day_and_profile_numbers() {
    let reply = respond("¿Qué tengo que hacer hoy?", &context());
    assert_eq!(reply.intent, Intent::Today);
    assert!(
        reply.answer.contains("1/3"),
        "expected done/total in answer: {}",
        reply.answer
    );
    assert!(
        reply.answer.contains("7/10"),
        "expected mood in answer: {}",
        reply.answer
    );
    assert!(
        reply.answer.contains("racha de 2"),
        "expected streak in answer: {}",
        reply.answer
    );
    assert!(
        reply.answer.contains("30"),
        "expected daily minutes in answer: {}",
        reply.answer
    );
    assert!(
        reply.answer.contains("Salud"),
        "expected today's priority in answer: {}",
        reply.answer
    );
    assert!(!reply.answer.contains("{"),
        "answer must not contain placeholders: {}",
        reply.answer
    );
}

#[test]
fn today_answer_does_not_invent_numbers_when_day_is_missing() {
    let mut ctx = context();
    ctx.today = None;
    let reply = respond("¿Qué hago hoy?", &ctx);
    assert_eq!(reply.intent, Intent::Today);
    let lower = reply.answer.to_lowercase();
    assert!(
        lower.contains("todavía no") && lower.contains("prioridades"),
        "expected an honest empty day: {}",
        reply.answer
    );
    assert!(
        !reply.answer.contains("0/3"),
        "must not invent an empty 0/3 day: {}",
        reply.answer
    );
}

#[test]
fn money_answer_totals_only_real_expenses_from_context() {
    let reply = respond("¿Cuánto gasté este mes?", &context());
    assert_eq!(reply.intent, Intent::Money);
    assert!(
        reply.answer.contains("4000.5"),
        "expected summed expenses in answer: {}",
        reply.answer
    );
    assert!(
        reply.answer.contains("2"),
        "expected expense count in answer: {}",
        reply.answer
    );

    let mut ctx = context();
    ctx.captures.retain(|c| c.kind != CaptureKind::Gasto);
    let empty = respond("¿Cuánto gasté?", &ctx);
    assert!(empty.answer.to_lowercase().contains("todavía no"));
    assert!(!empty.answer.contains("$0"));
}

#[test]
fn streak_answer_quotes_context_streak() {
    let mut ctx = context();
    ctx.streak = 4;
    let reply = respond("¿Cómo viene mi racha?", &ctx);
    assert_eq!(reply.intent, Intent::Streak);
    assert!(reply.answer.to_lowercase().contains("racha"));
    assert!(
        reply.answer.contains("4"),
        "expected stored streak in answer: {}",
        reply.answer
    );
}

#[test]
fn profile_answer_quotes_goals_priority_and_minutes() {
    let reply = respond("¿Cuáles son mis metas?", &context());
    assert_eq!(reply.intent, Intent::Profile);
    assert!(reply.answer.contains("Correr tres veces por semana"));
    assert!(reply.answer.contains("Salud"));
    assert!(reply.answer.contains("30"));
}

#[test]
fn tired_acknowledges_first_and_asks_before_proposing() {
    let reply = respond("estoy cansado", &context());
    assert_eq!(reply.intent, Intent::Tired);
    let lower = reply.answer.to_lowercase();
    let ack = lower
        .find("cansad")
        .or_else(|| lower.find("gracias"))
        .expect("tired answer should acknowledge the feeling");
    let question = reply
        .answer
        .find('?')
        .expect("tired answer should ask before proposing");
    assert!(
        ack < question,
        "acknowledgement must come before the question: {}",
        reply.answer
    );
    for order in ["tenés que", "tienes que", "deberías", "debes ", "hacé "] {
        assert!(
            !lower.contains(order),
            "mentor/trainer must not order: {}",
            reply.answer
        );
    }
}

#[test]
fn unknown_input_is_honest_and_offers_a_capture() {
    let reply = respond("Me gustaría pintar el techo de azul", &context());
    assert_eq!(reply.intent, Intent::Unknown);
    let lower = reply.answer.to_lowercase();
    assert!(
        lower.contains("no lo puedo ubicar") || lower.contains("no entendí"),
        "unknown input must not fake understanding: {}",
        reply.answer
    );
    assert!(
        lower.contains("captura"),
        "unknown input must offer to save it as a capture: {}",
        reply.answer
    );
    assert!(reply.sources.is_empty());
}

#[test]
fn question_about_past_notes_searches_and_names_sources() {
    let reply = respond("¿Qué anoté sobre el café?", &context());
    assert_eq!(reply.intent, Intent::Search);
    assert!(reply.answer.contains("Tomar café después de almorzar"));
    assert!(reply.answer.contains("2026-01-04"));
    assert!(reply.sources.iter().any(|s| {
        s.kind == "nota"
            && s.source == "2026-01-04"
            && s.text == "Tomar café después de almorzar"
    }));
}

#[test]
fn question_about_past_captures_searches_accent_insensitively() {
    let reply = respond("¿Qué anoté sobre MEDICO?", &context());
    assert_eq!(reply.intent, Intent::Search);
    assert!(reply.answer.contains("Turno con el médico"));
    assert!(reply.answer.contains("Recordatorio"));
    assert!(reply.sources.iter().any(|s| {
        s.kind == "captura" && s.source == "Recordatorio" && s.text == "Turno con el médico"
    }));
}

#[test]
fn search_with_only_symbols_never_panics_and_reports_no_match() {
    let reply = respond("¿Qué anoté sobre ***()?", &context());
    assert_eq!(reply.intent, Intent::Search);
    assert!(reply.sources.is_empty());
    let lower = reply.answer.to_lowercase();
    assert!(
        lower.contains("busque") || lower.contains("no encontré"),
        "symbol-only search should ask or report no results: {}",
        reply.answer
    );
}

#[test]
fn retrieval_hits_supplied_by_the_server_are_named_as_sources() {
    let mut ctx = context();
    ctx.retrieval = vec![atlas_core::assistant::Source {
        kind: "nota".into(),
        source: "2026-01-01".into(),
        text: "Dormí poco y rendí mal".into(),
    }];
    let reply = respond("¿Qué anoté sobre dormir?", &ctx);
    assert_eq!(reply.intent, Intent::Search);
    assert!(reply.answer.contains("Dormí poco y rendí mal"));
    assert!(reply.answer.contains("2026-01-01"));
    assert!(reply.sources.iter().any(|s| s.source == "2026-01-01"));
}
