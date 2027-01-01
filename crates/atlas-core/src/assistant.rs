//! Talk to ATLAS: deterministic Spanish intent detection over real local data.
//!
//! Every answer is built from the `Context` the caller read from storage. ATLAS
//! never invents numbers, never calls a model or the network, and when it cannot
//! place a message it says so and offers to keep it as a capture (S2–S5).

use serde::{Deserialize, Serialize};

use crate::{sanitize_query, text_matches, Capture, CaptureKind, DayEntry, Profile};

/// What the user seems to be asking for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Intent {
    Today,
    Money,
    Streak,
    Profile,
    Tired,
    Search,
    Unknown,
}

/// One stored fragment used to ground an answer.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Source {
    pub kind: String,
    pub source: String,
    pub text: String,
}

/// Everything ATLAS is allowed to talk about. The server gathers it from the
/// local profile, today's day, stored captures, days and retrieval results.
#[derive(Clone, Debug, Default)]
pub struct Context {
    pub profile: Option<Profile>,
    pub today: Option<DayEntry>,
    pub streak: usize,
    pub captures: Vec<Capture>,
    pub days: Vec<DayEntry>,
    pub retrieval: Vec<Source>,
}

/// The answer plus the stored sources it came from.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub intent: Intent,
    pub answer: String,
    pub sources: Vec<Source>,
}

const SEARCH_SIGNALS: &[&str] = &[
    "anote",
    "anotado",
    "anotaste",
    "escribi",
    "escribiste",
    "escrito",
    "dije",
    "dijiste",
    "guarde",
    "guardado",
    "capture",
    "capturado",
    "registre",
    "registrado",
    "busca",
    "buscame",
    "buscar",
    "encontra",
    "encontrame",
    "encontrar",
    "recordas",
    "te acordas",
    "acordate",
    "donde dice",
    "donde anote",
    "donde escribi",
    "que sabes",
    "que hay sobre",
    "algo sobre",
    "te conte",
    "historial",
    "en mis notas",
    "en mis capturas",
    "notas sobre",
    "apuntes sobre",
    "capturas sobre",
];

const STOPWORDS: &[&str] = &[
    "que",
    "cual",
    "cuales",
    "como",
    "cuando",
    "donde",
    "cuanto",
    "cuanta",
    "cuantos",
    "cuantas",
    "anote",
    "anotado",
    "anotaste",
    "escribi",
    "escribiste",
    "escrito",
    "dije",
    "dijiste",
    "guarde",
    "guardado",
    "capture",
    "capturado",
    "registre",
    "registrado",
    "busca",
    "buscame",
    "buscar",
    "encontra",
    "encontrame",
    "encontrar",
    "recordas",
    "recorda",
    "acordate",
    "acordas",
    "sabes",
    "sabe",
    "sobre",
    "acerca",
    "de",
    "del",
    "la",
    "el",
    "los",
    "las",
    "lo",
    "le",
    "me",
    "te",
    "se",
    "mi",
    "mis",
    "tu",
    "tus",
    "un",
    "una",
    "unos",
    "unas",
    "y",
    "o",
    "en",
    "a",
    "al",
    "por",
    "para",
    "con",
    "sin",
    "hay",
    "habia",
    "tengo",
    "tenia",
    "tenes",
    "tienes",
    "es",
    "son",
    "era",
    "fue",
    "esta",
    "estaba",
    "algo",
    "cosa",
    "cosas",
    "texto",
    "nota",
    "notas",
    "apunte",
    "apuntes",
    "captura",
    "capturas",
    "quiero",
    "podes",
    "puedes",
    "mostrame",
    "decime",
    "ver",
    "saber",
    "favor",
    "porfa",
    "te",
    "conte",
    "dijiste",
    "hablamos",
];

/// Classify a Spanish message into one of ATLAS's facets.
pub fn detect_intent(input: &str) -> Intent {
    let norm = sanitize_query(input);
    if norm.is_empty() {
        return Intent::Unknown;
    }

    if contains_any(&norm, &["cansad", "agotad", "sin energia", "no puedo mas", "fatigad", "exhaust"]) {
        return Intent::Tired;
    }
    if SEARCH_SIGNALS.iter().any(|signal| norm.contains(signal)) {
        return Intent::Search;
    }
    if contains_any(
        &norm,
        &[
            "gast",
            "plata",
            "dinero",
            "presupuesto",
            "cuanto pague",
            "cuanto salio",
        ],
    ) {
        return Intent::Money;
    }
    if contains_any(&norm, &["racha", "dias seguidos", "constancia"]) {
        return Intent::Streak;
    }
    if contains_any(
        &norm,
        &[
            "meta",
            "metas",
            "objetivo",
            "objetivos",
            "minutos",
            "cuanto tiempo",
            "tiempo por dia",
            "mi plan",
            "mis prioridades",
            "prioridad del ano",
        ],
    ) {
        return Intent::Profile;
    }
    if contains_any(
        &norm,
        &[
            "hoy",
            "que hago",
            "que tengo",
            "como vengo",
            "como voy",
            "como estoy",
            "que tal vengo",
            "resumen",
            "balance",
            "pendiente",
            "tu dia",
            "mi dia",
            "prioridad",
            "prioridades",
            "dia",
        ],
    ) {
        return Intent::Today;
    }
    Intent::Unknown
}

fn contains_any(haystack: &str, needles: &[&str]) -> bool {
    needles.iter().any(|needle| haystack.contains(needle))
}

/// The meaningful words of a natural-language question, ready for the existing
/// search helpers (`sanitize_query` + `text_matches`) or the server's FTS5.
pub fn extract_search_query(input: &str) -> String {
    sanitize_query(input)
        .split_whitespace()
        .filter(|word| !STOPWORDS.contains(word))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Build ATLAS's answer from the message and the stored context.
pub fn respond(input: &str, ctx: &Context) -> Reply {
    match detect_intent(input) {
        Intent::Today => today_reply(ctx),
        Intent::Money => money_reply(ctx),
        Intent::Streak => streak_reply(ctx),
        Intent::Profile => profile_reply(ctx),
        Intent::Tired => Reply {
            intent: Intent::Tired,
            answer: "Gracias por contarme. Estoy con vos: estar cansado pesa, y hoy no hace falta rendir. ¿Preferís que te proponga algo muy chico o que lo dejemos para otro momento?".into(),
            sources: Vec::new(),
        },
        Intent::Search => search_reply(input, ctx),
        Intent::Unknown => Reply {
            intent: Intent::Unknown,
            answer: "No lo puedo ubicar todavía, así que no te voy a inventar una respuesta. Si querés, guardalo como captura y queda anotado.".into(),
            sources: Vec::new(),
        },
    }
}

/// Alias with the same behaviour, for callers that name the operation "answer".
pub fn answer(input: &str, ctx: &Context) -> Reply {
    respond(input, ctx)
}

fn today_reply(ctx: &Context) -> Reply {
    let Some(day) = ctx.today.as_ref().filter(|day| !day.date.is_empty()) else {
        return Reply {
            intent: Intent::Today,
            answer: "Todavía no tenés prioridades guardadas para hoy.".into(),
            sources: Vec::new(),
        };
    };
    if day.items.is_empty() {
        return Reply {
            intent: Intent::Today,
            answer: "Todavía no tenés prioridades guardadas para hoy.".into(),
            sources: Vec::new(),
        };
    }

    let mut parts = Vec::new();
    let done = day.done_count();
    let total = day.items.len();
    parts.push(format!("Hoy llevás {done}/{total} prioridades hechas."));

    let mut lines = Vec::new();
    for item in &day.items {
        let mark = if item.done { "✓" } else { "·" };
        lines.push(format!("{mark} {}", item.text));
    }
    parts.push(lines.join("\n"));

    match day.mood {
        Some(mood) => parts.push(format!("Tu lectura de hoy es {mood}/10.")),
        None => parts.push("Todavía no registraste cómo te fue hoy.".into()),
    }
    if let Some(note) = day.note.as_deref() {
        parts.push(format!("Tu nota de hoy: «{note}»."));
    }
    parts.push(racha_sentence(ctx.streak));
    if let Some(profile) = &ctx.profile {
        parts.push(format!(
            "Tenés {} {} por día para vos y tu prioridad del año es {}.",
            profile.daily_minutes,
            if profile.daily_minutes == 1 {
                "minuto"
            } else {
                "minutos"
            },
            profile.priority.label()
        ));
    }

    Reply {
        intent: Intent::Today,
        answer: parts.join(" "),
        sources: Vec::new(),
    }
}

fn racha_sentence(streak: usize) -> String {
    if streak == 0 {
        "Todavía no tenés racha: marcá al menos una prioridad como hecha para empezar.".into()
    } else if streak == 1 {
        "Tenés una racha de 1 día consecutivo.".into()
    } else {
        format!("Tenés una racha de {streak} días consecutivos.")
    }
}

fn money_reply(ctx: &Context) -> Reply {
    let expenses: Vec<&Capture> = ctx
        .captures
        .iter()
        .filter(|capture| capture.kind == CaptureKind::Gasto && capture.amount.is_some())
        .collect();
    if expenses.is_empty() {
        return Reply {
            intent: Intent::Money,
            answer: "Todavía no tenés gastos registrados.".into(),
            sources: Vec::new(),
        };
    }
    let total: f64 = expenses.iter().filter_map(|capture| capture.amount).sum();
    let count = expenses.len();
    let sources = expenses
        .iter()
        .map(|capture| Source {
            kind: "captura".into(),
            source: capture.kind.label().to_string(),
            text: capture.text.clone(),
        })
        .collect();
    Reply {
        intent: Intent::Money,
        answer: format!(
            "Tus gastos registrados suman ${} en {count} {}.",
            format_amount(total),
            if count == 1 { "gasto" } else { "gastos" }
        ),
        sources,
    }
}

fn format_amount(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract().abs() < f64::EPSILON {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

fn streak_reply(ctx: &Context) -> Reply {
    Reply {
        intent: Intent::Streak,
        answer: racha_sentence(ctx.streak),
        sources: Vec::new(),
    }
}

fn profile_reply(ctx: &Context) -> Reply {
    let Some(profile) = &ctx.profile else {
        return Reply {
            intent: Intent::Profile,
            answer: "Todavía no terminamos tu entrevista, así que no tengo metas guardadas.".into(),
            sources: Vec::new(),
        };
    };
    let mut parts = Vec::new();
    parts.push(format!(
        "Tu prioridad del año es {} y tenés {} {} por día para vos.",
        profile.priority.label(),
        profile.daily_minutes,
        if profile.daily_minutes == 1 {
            "minuto"
        } else {
            "minutos"
        }
    ));
    if !profile.goals.is_empty() {
        let goals: Vec<String> = profile
            .goals
            .iter()
            .map(|goal| format!("{}: «{}»", goal.area.label(), goal.text))
            .collect();
        parts.push(format!("Tus metas son: {}.", goals.join("; ")));
    }
    let sources = profile
        .goals
        .iter()
        .map(|goal| Source {
            kind: "meta".into(),
            source: goal.area.label().to_string(),
            text: goal.text.clone(),
        })
        .collect();
    Reply {
        intent: Intent::Profile,
        answer: parts.join(" "),
        sources,
    }
}

fn search_reply(input: &str, ctx: &Context) -> Reply {
    let query = extract_search_query(input);
    let mut sources: Vec<Source> = Vec::new();

    for hit in &ctx.retrieval {
        push_source(&mut sources, hit.clone());
    }

    if !query.is_empty() {
        for capture in &ctx.captures {
            if text_matches(&capture.text, &query) {
                push_source(
                    &mut sources,
                    Source {
                        kind: "captura".into(),
                        source: capture.kind.label().to_string(),
                        text: capture.text.clone(),
                    },
                );
            }
        }
        for day in &ctx.days {
            if let Some(note) = day.note.as_deref() {
                if text_matches(note, &query) {
                    push_source(
                        &mut sources,
                        Source {
                            kind: "nota".into(),
                            source: day.date.clone(),
                            text: note.trim().to_string(),
                        },
                    );
                }
            }
        }
        if let Some(profile) = &ctx.profile {
            for goal in &profile.goals {
                if text_matches(&goal.text, &query) {
                    push_source(
                        &mut sources,
                        Source {
                            kind: "meta".into(),
                            source: goal.area.label().to_string(),
                            text: goal.text.clone(),
                        },
                    );
                }
            }
        }
    }

    sources.truncate(5);

    if sources.is_empty() {
        let answer = if query.is_empty() {
            "Decime sobre qué tema querés que busque en tus notas, capturas y metas.".to_string()
        } else {
            format!("No encontré nada sobre «{query}» en tus notas, capturas ni metas.")
        };
        return Reply {
            intent: Intent::Search,
            answer,
            sources,
        };
    }

    let lines: Vec<String> = sources
        .iter()
        .map(|source| {
            format!(
                "- «{}» ({}: {})",
                source.text,
                kind_label(&source.kind),
                source.source
            )
        })
        .collect();
    Reply {
        intent: Intent::Search,
        answer: format!("Encontré esto en tus datos:\n{}", lines.join("\n")),
        sources,
    }
}

fn push_source(sources: &mut Vec<Source>, source: Source) {
    let duplicate = sources
        .iter()
        .any(|s| s.kind == source.kind && s.source == source.source && s.text == source.text);
    if !duplicate {
        sources.push(source);
    }
}

fn kind_label(kind: &str) -> &str {
    match kind {
        "captura" => "captura",
        "nota" => "nota",
        "meta" => "meta",
        other => other,
    }
}
