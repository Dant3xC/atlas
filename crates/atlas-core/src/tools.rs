//! ATLAS tool registry: the closed menu a local model can be handed (S1–S5).
//!
//! Every tool declares a JSON-schema-like argument contract and answers from
//! data already stored in the context, computed in Rust. No model, no network
//! and no downloads: nutrition and exercise use a small local table and say
//! plainly that the packaged dataset is not installed yet (S5).

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use crate::assistant::{extract_search_query, Source};
use crate::{due, sanitize_query, streak, text_matches, CaptureKind, DayEntry, Profile};

const CAPTURE_KINDS: &[&str] = &["Idea", "Tarea", "Recordatorio", "Gasto"];

/// A tool the registry exposes, ready to be serialized as JSON for an LLM.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ToolSpec {
    pub name: &'static str,
    pub description: &'static str,
    pub args: ArgsSchema,
}

/// JSON-schema-like declaration of a tool's argument object.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArgsSchema {
    #[serde(rename = "type")]
    pub schema_type: &'static str,
    pub properties: BTreeMap<String, ArgSpec>,
    pub required: Vec<&'static str>,
}

/// One declared argument.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ArgSpec {
    #[serde(rename = "type")]
    pub json_type: &'static str,
    pub description: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minimum: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub maximum: Option<i64>,
    #[serde(rename = "enum", skip_serializing_if = "Option::is_none")]
    pub choices: Option<&'static [&'static str]>,
}

/// One stored capture with its optional due date, as tools need it.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolCapture {
    pub kind: CaptureKind,
    pub text: String,
    pub amount: Option<f64>,
    pub due_date: Option<String>,
}

/// Spanish-to-dataset term mapping stored alongside a packaged dataset.
#[derive(Clone, Debug, PartialEq)]
pub struct Synonym {
    pub term: String,
    pub target: String,
}

/// One food row with values per 100 g.
#[derive(Clone, Debug, PartialEq)]
pub struct FoodEntry {
    pub name: String,
    pub kcal: f64,
    pub protein: f64,
    pub carbs: f64,
    pub fat: f64,
}

/// Packaged nutrition dataset loaded locally, with its recorded provenance.
#[derive(Clone, Debug, PartialEq)]
pub struct FoodDataset {
    pub source: String,
    pub license: String,
    pub entries: Vec<FoodEntry>,
    pub synonyms: Vec<Synonym>,
}

/// One exercise row from the packaged dataset, with its MET estimate.
#[derive(Clone, Debug, PartialEq)]
pub struct ExerciseEntry {
    pub name: String,
    pub category: String,
    pub level: String,
    pub equipment: String,
    pub primary_muscles: String,
    pub met: f64,
}

/// Packaged exercise dataset loaded locally, with its recorded provenance.
#[derive(Clone, Debug, PartialEq)]
pub struct ExerciseDataset {
    pub source: String,
    pub license: String,
    pub entries: Vec<ExerciseEntry>,
    pub synonyms: Vec<Synonym>,
}

/// Everything a tool may read (and, for `registrar_dia`, update in place).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ToolContext {
    pub profile: Option<Profile>,
    pub today: Option<DayEntry>,
    pub streak: usize,
    pub captures: Vec<ToolCapture>,
    pub days: Vec<DayEntry>,
    pub retrieval: Vec<Source>,
    pub food_dataset: Option<FoodDataset>,
    pub exercise_dataset: Option<ExerciseDataset>,
}

/// A grounded answer computed in Rust, with the stored sources it used.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolResult {
    pub tool: String,
    pub answer: String,
    pub sources: Vec<Source>,
}

/// Rejected input. Every error leaves the context unchanged (S4).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ToolError {
    UnknownTool(String),
    MissingArgument(String),
    InvalidArgument(String),
    OutOfRange(String),
    Unavailable(String),
}

impl ToolError {
    /// Stable machine-readable code for HTTP clients.
    pub fn code(&self) -> &'static str {
        match self {
            ToolError::UnknownTool(_) => "unknown_tool",
            ToolError::MissingArgument(_) => "missing_argument",
            ToolError::InvalidArgument(_) => "invalid_argument",
            ToolError::OutOfRange(_) => "out_of_range",
            ToolError::Unavailable(_) => "unavailable",
        }
    }
}

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolError::UnknownTool(name) => write!(f, "La herramienta «{name}» no existe."),
            ToolError::MissingArgument(key) => {
                write!(f, "Falta el argumento obligatorio «{key}».")
            }
            ToolError::InvalidArgument(message) => f.write_str(message),
            ToolError::OutOfRange(message) => write!(f, "Valor fuera de rango: {message}"),
            ToolError::Unavailable(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for ToolError {}

const TOOL_NAMES: [&str; 8] = [
    "estado_del_dia",
    "gastos",
    "recordatorio",
    "capturas",
    "buscar",
    "nutricion",
    "ejercicio",
    "registrar_dia",
];

fn string_arg(description: &'static str) -> ArgSpec {
    ArgSpec {
        json_type: "string",
        description,
        minimum: None,
        maximum: None,
        choices: None,
    }
}

fn integer_arg(description: &'static str, minimum: i64, maximum: i64) -> ArgSpec {
    ArgSpec {
        json_type: "integer",
        description,
        minimum: Some(minimum),
        maximum: Some(maximum),
        choices: None,
    }
}

fn schema(properties: Vec<(&'static str, ArgSpec)>, required: &[&'static str]) -> ArgsSchema {
    ArgsSchema {
        schema_type: "object",
        properties: properties
            .into_iter()
            .map(|(name, spec)| (name.to_string(), spec))
            .collect(),
        required: required.to_vec(),
    }
}

/// The tool menu: names, descriptions and argument schemas.
pub fn tool_specs() -> Vec<ToolSpec> {
    vec![
        ToolSpec {
            name: "estado_del_dia",
            description: "Resume el día de hoy: prioridades hechas, ánimo, nota, racha y perfil.",
            args: schema(vec![], &[]),
        },
        ToolSpec {
            name: "gastos",
            description: "Suma y detalla los gastos registrados en tus capturas.",
            args: schema(vec![], &[]),
        },
        ToolSpec {
            name: "recordatorio",
            description: "Lista los recordatorios vencidos o que vencen en la fecha indicada.",
            args: schema(
                vec![(
                    "fecha",
                    string_arg("Fecha YYYY-MM-DD; si falta, usa la fecha de hoy."),
                )],
                &[],
            ),
        },
        ToolSpec {
            name: "capturas",
            description: "Lista tus capturas guardadas, filtrando por tipo y cantidad.",
            args: schema(
                vec![
                    (
                        "tipo",
                        ArgSpec {
                            json_type: "string",
                            description: "Tipo de captura a mostrar.",
                            minimum: None,
                            maximum: None,
                            choices: Some(CAPTURE_KINDS),
                        },
                    ),
                    (
                        "limite",
                        integer_arg("Cantidad máxima de capturas a devolver.", 1, 100),
                    ),
                ],
                &[],
            ),
        },
        ToolSpec {
            name: "buscar",
            description: "Busca un tema en tus capturas, notas y metas, sin inventar resultados.",
            args: schema(
                vec![(
                    "consulta",
                    string_arg("Palabras clave a buscar en tus datos guardados."),
                )],
                &["consulta"],
            ),
        },
        ToolSpec {
            name: "nutricion",
            description: "Consulta alimentos en el dataset empaquetado si está instalado o en la tabla local mínima, citando la fuente.",
            args: schema(
                vec![
                    (
                        "alimento",
                        string_arg("Alimento a consultar en la tabla local mínima."),
                    ),
                    (
                        "gramos",
                        integer_arg("Cantidad en gramos (por defecto 100).", 1, 5000),
                    ),
                ],
                &["alimento"],
            ),
        },
        ToolSpec {
            name: "ejercicio",
            description: "Consulta ejercicios en el dataset empaquetado si está instalado o en la tabla local mínima, citando la fuente.",
            args: schema(
                vec![
                    (
                        "actividad",
                        string_arg("Actividad a consultar en la tabla local mínima."),
                    ),
                    (
                        "minutos",
                        integer_arg("Duración en minutos.", 1, 1440),
                    ),
                    (
                        "peso_kg",
                        integer_arg("Peso corporal en kg (por defecto 70).", 20, 300),
                    ),
                ],
                &["actividad", "minutos"],
            ),
        },
        ToolSpec {
            name: "registrar_dia",
            description: "Registra el ánimo de hoy (1 a 10) y una nota opcional en el día abierto.",
            args: schema(
                vec![
                    (
                        "animo",
                        integer_arg("Lectura del día, de 1 a 10.", 1, 10),
                    ),
                    (
                        "nota",
                        string_arg("Nota opcional sobre cómo te fue hoy."),
                    ),
                ],
                &["animo"],
            ),
        },
    ]
}

/// Execute a named tool with strict JSON arguments against the stored context.
///
/// Unknown tools, malformed JSON, missing arguments and out-of-range values
/// return a typed error before touching `ctx` (S4).
pub fn call_tool(
    name: &str,
    args_json: &str,
    ctx: &mut ToolContext,
) -> Result<ToolResult, ToolError> {
    if !TOOL_NAMES.contains(&name) {
        return Err(ToolError::UnknownTool(name.to_string()));
    }
    let args = parse_args_object(args_json)?;
    match name {
        "estado_del_dia" => {
            check_known_keys(&args, &[])?;
            Ok(estado_del_dia(ctx))
        }
        "gastos" => {
            check_known_keys(&args, &[])?;
            Ok(gastos(ctx))
        }
        "recordatorio" => recordatorio(&args, ctx),
        "capturas" => capturas(&args, ctx),
        "buscar" => buscar(&args, ctx),
        "nutricion" => nutricion(&args, ctx),
        "ejercicio" => ejercicio(&args, ctx),
        "registrar_dia" => registrar_dia(&args, ctx),
        _ => unreachable!("TOOL_NAMES and the match stay in sync"),
    }
}

fn estado_del_dia(ctx: &ToolContext) -> ToolResult {
    let Some(day) = ctx.today.as_ref().filter(|day| !day.date.is_empty()) else {
        return ToolResult {
            tool: "estado_del_dia".into(),
            answer: "Todavía no tenés prioridades guardadas para hoy.".into(),
            sources: Vec::new(),
        };
    };
    if day.items.is_empty() {
        return ToolResult {
            tool: "estado_del_dia".into(),
            answer: "Todavía no tenés prioridades guardadas para hoy.".into(),
            sources: Vec::new(),
        };
    }

    let mut parts = Vec::new();
    parts.push(format!(
        "Hoy llevás {}/{} prioridades hechas.",
        day.done_count(),
        day.items.len()
    ));
    let lines: Vec<String> = day
        .items
        .iter()
        .map(|item| format!("{} {}", if item.done { "✓" } else { "·" }, item.text))
        .collect();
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
    ToolResult {
        tool: "estado_del_dia".into(),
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

fn gastos(ctx: &ToolContext) -> ToolResult {
    let expenses: Vec<&ToolCapture> = ctx
        .captures
        .iter()
        .filter(|capture| capture.kind == CaptureKind::Gasto && capture.amount.is_some())
        .collect();
    if expenses.is_empty() {
        return ToolResult {
            tool: "gastos".into(),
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
    ToolResult {
        tool: "gastos".into(),
        answer: format!(
            "Tus gastos registrados suman ${} en {count} {}.",
            format_number(total),
            if count == 1 { "gasto" } else { "gastos" }
        ),
        sources,
    }
}

fn recordatorio(args: &[(String, JsonValue)], ctx: &ToolContext) -> Result<ToolResult, ToolError> {
    check_known_keys(args, &["fecha"])?;
    let date = match optional_string(args, "fecha")? {
        Some(raw) => {
            if !due::is_valid_date(&raw) {
                return Err(ToolError::InvalidArgument(
                    "El argumento «fecha» debe tener formato YYYY-MM-DD y ser una fecha real."
                        .into(),
                ));
            }
            raw
        }
        None => ctx
            .today
            .as_ref()
            .map(|day| day.date.clone())
            .filter(|date| due::is_valid_date(date))
            .ok_or_else(|| {
                ToolError::MissingArgument(
                    "fecha (no hay un día de hoy abierto para usar por defecto)".into(),
                )
            })?,
    };

    let mut due_items: Vec<&ToolCapture> = ctx
        .captures
        .iter()
        .filter(|capture| due::is_due_today(capture.due_date.as_deref(), &date))
        .collect();
    due_items.sort_by(|a, b| {
        a.due_date
            .cmp(&b.due_date)
            .then_with(|| a.text.cmp(&b.text))
    });

    if due_items.is_empty() {
        return Ok(ToolResult {
            tool: "recordatorio".into(),
            answer: format!("No hay recordatorios vencidos ni para el {date}."),
            sources: Vec::new(),
        });
    }

    let lines: Vec<String> = due_items
        .iter()
        .map(|capture| {
            let due_date = capture.due_date.as_deref().unwrap_or("");
            let verb = if due_date < date.as_str() {
                "venció"
            } else {
                "vence"
            };
            format!("· {} ({verb} {due_date})", capture.text)
        })
        .collect();
    let sources = due_items
        .iter()
        .map(|capture| Source {
            kind: "captura".into(),
            source: capture
                .due_date
                .clone()
                .unwrap_or_else(|| capture.kind.label().to_string()),
            text: capture.text.clone(),
        })
        .collect();
    Ok(ToolResult {
        tool: "recordatorio".into(),
        answer: format!(
            "Recordatorios vencidos o para el {date}:\n{}",
            lines.join("\n")
        ),
        sources,
    })
}

fn capturas(args: &[(String, JsonValue)], ctx: &ToolContext) -> Result<ToolResult, ToolError> {
    check_known_keys(args, &["tipo", "limite"])?;
    let kind_filter = match optional_string(args, "tipo")? {
        Some(raw) => {
            if !CAPTURE_KINDS.contains(&raw.as_str()) {
                return Err(ToolError::InvalidArgument(format!(
                    "El argumento «tipo» debe ser uno de: {}.",
                    CAPTURE_KINDS.join(", ")
                )));
            }
            Some(raw)
        }
        None => None,
    };
    let limit = optional_integer(args, "limite", 1, 100)?.unwrap_or(10) as usize;

    let filtered: Vec<&ToolCapture> = ctx
        .captures
        .iter()
        .filter(|capture| match kind_filter.as_deref() {
            Some(kind) => capture.kind.label() == kind,
            None => true,
        })
        .collect();
    let total = filtered.len();
    if total == 0 {
        let answer = match kind_filter {
            Some(kind) => format!("No tenés capturas de tipo {kind}."),
            None => "Todavía no tenés capturas guardadas.".into(),
        };
        return Ok(ToolResult {
            tool: "capturas".into(),
            answer,
            sources: Vec::new(),
        });
    }

    let shown: Vec<&ToolCapture> = filtered.into_iter().take(limit).collect();
    let header = if total == 1 {
        "Tenés 1 captura guardada.".to_string()
    } else {
        format!("Tenés {total} capturas guardadas.")
    };
    let header = if shown.len() < total {
        format!("{header} Mostrándote {}:", shown.len())
    } else {
        header
    };
    let lines: Vec<String> = shown
        .iter()
        .map(|capture| format!("· {}: {}", capture.kind.label(), capture.text))
        .collect();
    let sources = shown
        .iter()
        .map(|capture| Source {
            kind: "captura".into(),
            source: capture.kind.label().to_string(),
            text: capture.text.clone(),
        })
        .collect();
    Ok(ToolResult {
        tool: "capturas".into(),
        answer: format!("{header}\n{}", lines.join("\n")),
        sources,
    })
}

fn buscar(args: &[(String, JsonValue)], ctx: &ToolContext) -> Result<ToolResult, ToolError> {
    check_known_keys(args, &["consulta"])?;
    let raw = required_string(args, "consulta")?;
    let query = extract_search_query(&raw);
    if query.is_empty() || sanitize_query(&query).is_empty() {
        return Err(ToolError::InvalidArgument(
            "La consulta no tiene palabras para buscar.".into(),
        ));
    }

    let mut sources: Vec<Source> = Vec::new();
    for hit in &ctx.retrieval {
        push_source(&mut sources, hit.clone());
    }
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
    sources.truncate(5);

    if sources.is_empty() {
        return Ok(ToolResult {
            tool: "buscar".into(),
            answer: format!(
                "No encontré nada sobre «{query}» en tus notas, capturas ni metas."
            ),
            sources,
        });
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
    Ok(ToolResult {
        tool: "buscar".into(),
        answer: format!("Encontré esto en tus datos:\n{}", lines.join("\n")),
        sources,
    })
}

fn nutricion(args: &[(String, JsonValue)], ctx: &ToolContext) -> Result<ToolResult, ToolError> {
    check_known_keys(args, &["alimento", "gramos"])?;
    let alimento = required_string(args, "alimento")?;
    let gramos = optional_integer(args, "gramos", 1, 5000)?.unwrap_or(100);

    if let Some(dataset) = ctx.food_dataset.as_ref() {
        if let Some(entry) = find_food(dataset, &alimento) {
            let factor = gramos as f64 / 100.0;
            let kcal = entry.kcal * factor;
            let protein = entry.protein * factor;
            let carbs = entry.carbs * factor;
            let fat = entry.fat * factor;
            let source = Source {
                kind: "dataset".into(),
                source: dataset.source.clone(),
                text: entry.name.clone(),
            };
            return Ok(ToolResult {
                tool: "nutricion".into(),
                answer: format!(
                    "{gramos} g de {} aportan aproximadamente {} kcal, {} g de proteínas, \
                     {} g de carbohidratos y {} g de grasas (dataset empaquetado: {}; \
                     licencia: {}).",
                    entry.name,
                    format_number(kcal),
                    format_number(protein),
                    format_number(carbs),
                    format_number(fat),
                    dataset.source,
                    dataset.license
                ),
                sources: vec![source],
            });
        }
        return Ok(ToolResult {
            tool: "nutricion".into(),
            answer: format!(
                "No tengo «{alimento}» en el dataset empaquetado de nutrición ({}). \
                 No invento macros.",
                dataset.source
            ),
            sources: Vec::new(),
        });
    }

    let norm = normalize(&alimento);
    let row = FOODS.iter().find(|row| {
        normalize(row.name) == norm
            || row
                .aliases
                .iter()
                .any(|alias| normalize(alias) == norm)
    });

    let Some(row) = row else {
        let names: Vec<&str> = FOODS.iter().map(|row| row.name).collect();
        return Ok(ToolResult {
            tool: "nutricion".into(),
            answer: format!(
                "No tengo «{alimento}» en la tabla local mínima de nutrición (tengo: {}). \
                 El conjunto de datos empaquetado de nutrición todavía no está instalado, \
                 así que no invento macros.",
                names.join(", ")
            ),
            sources: Vec::new(),
        });
    };

    let factor = gramos as f64 / 100.0;
    let kcal = row.kcal * factor;
    let protein = row.protein * factor;
    let carbs = row.carbs * factor;
    let fat = row.fat * factor;
    Ok(ToolResult {
        tool: "nutricion".into(),
        answer: format!(
            "{gramos} g de {} aportan aproximadamente {} kcal, {} g de proteínas, \
             {} g de carbohidratos y {} g de grasas (tabla local mínima). \
             El conjunto de datos empaquetado de nutrición todavía no está instalado, \
             así que son valores aproximados de la tabla incluida.",
            row.name,
            format_number(kcal),
            format_number(protein),
            format_number(carbs),
            format_number(fat)
        ),
        sources: Vec::new(),
    })
}

fn ejercicio(args: &[(String, JsonValue)], ctx: &ToolContext) -> Result<ToolResult, ToolError> {
    check_known_keys(args, &["actividad", "minutos", "peso_kg"])?;
    let actividad = required_string(args, "actividad")?;
    let minutos = required_integer(args, "minutos", 1, 1440)?;
    let peso = optional_integer(args, "peso_kg", 20, 300)?.unwrap_or(70);

    if let Some(dataset) = ctx.exercise_dataset.as_ref() {
        if let Some(entry) = find_exercise(dataset, &actividad) {
            let kcal = entry.met * 3.5 * (peso as f64) / 200.0 * minutos as f64;
            let muscles = if entry.primary_muscles.trim().is_empty() {
                "sin datos".to_string()
            } else {
                entry.primary_muscles.clone()
            };
            let source = Source {
                kind: "dataset".into(),
                source: dataset.source.clone(),
                text: entry.name.clone(),
            };
            return Ok(ToolResult {
                tool: "ejercicio".into(),
                answer: format!(
                    "{minutos} minutos de {} para {peso} kg son aproximadamente {} kcal \
                     (MET {} estimado; dataset empaquetado: {}; licencia: {}). \
                     Nivel: {}; equipo: {}; músculos: {}.",
                    entry.name,
                    format_number(kcal),
                    format_number(entry.met),
                    dataset.source,
                    dataset.license,
                    entry.level,
                    entry.equipment,
                    muscles
                ),
                sources: vec![source],
            });
        }
        return Ok(ToolResult {
            tool: "ejercicio".into(),
            answer: format!(
                "No tengo «{actividad}» en el dataset empaquetado de ejercicio ({}). \
                 No invento calorías.",
                dataset.source
            ),
            sources: Vec::new(),
        });
    }

    let norm = normalize(&actividad);
    let row = ACTIVITIES.iter().find(|row| {
        normalize(row.name) == norm
            || row
                .aliases
                .iter()
                .any(|alias| normalize(alias) == norm)
    });

    let Some(row) = row else {
        let names: Vec<&str> = ACTIVITIES.iter().map(|row| row.name).collect();
        return Ok(ToolResult {
            tool: "ejercicio".into(),
            answer: format!(
                "No tengo «{actividad}» en la tabla local mínima de ejercicio (tengo: {}). \
                 El conjunto de datos empaquetado de ejercicio todavía no está instalado, \
                 así que no invento calorías.",
                names.join(", ")
            ),
            sources: Vec::new(),
        });
    };

    let kcal = row.kcal_per_min_at_70kg * (peso as f64 / 70.0) * minutos as f64;
    Ok(ToolResult {
        tool: "ejercicio".into(),
        answer: format!(
            "{minutos} minutos de {} para {peso} kg son aproximadamente {} kcal \
             (tabla local mínima). El conjunto de datos empaquetado de ejercicio \
             todavía no está instalado, así que es una estimación aproximada.",
            row.name,
            format_number(kcal)
        ),
        sources: Vec::new(),
    })
}

fn registrar_dia(
    args: &[(String, JsonValue)],
    ctx: &mut ToolContext,
) -> Result<ToolResult, ToolError> {
    check_known_keys(args, &["animo", "nota"])?;
    let animo = required_integer(args, "animo", 1, 10)?;
    let note = match optional_string(args, "nota")? {
        Some(note) => Some(note),
        None => None,
    };

    let updated = {
        let Some(day) = ctx.today.as_mut() else {
            return Err(ToolError::Unavailable(
                "Todavía no hay un día abierto para registrar.".into(),
            ));
        };
        if day.date.is_empty() {
            return Err(ToolError::Unavailable(
                "Todavía no hay un día abierto para registrar.".into(),
            ));
        }
        day.set_mood(animo as u8)
            .map_err(|_| ToolError::OutOfRange("«animo» debe estar entre 1 y 10.".into()))?;
        if let Some(note) = note.as_deref() {
            day.set_note(note);
        }
        day.clone()
    };

    if let Some(existing) = ctx
        .days
        .iter_mut()
        .find(|day| day.date == updated.date)
    {
        *existing = updated.clone();
    } else {
        ctx.days.push(updated.clone());
    }
    ctx.streak = streak(&ctx.days);

    let mut parts = vec![format!(
        "Registré tu día {}: ánimo {}/10 y {}/{} prioridades hechas.",
        updated.date,
        updated.mood.unwrap_or(animo as u8),
        updated.done_count(),
        updated.items.len()
    )];
    if let Some(note) = updated.note.as_deref() {
        parts.push(format!("Tu nota: «{note}»."));
    }
    parts.push(racha_sentence(ctx.streak));

    Ok(ToolResult {
        tool: "registrar_dia".into(),
        answer: parts.join(" "),
        sources: Vec::new(),
    })
}

struct FoodRow {
    name: &'static str,
    aliases: &'static [&'static str],
    kcal: f64,
    protein: f64,
    carbs: f64,
    fat: f64,
}

const FOODS: &[FoodRow] = &[
    FoodRow {
        name: "manzana",
        aliases: &["manzana roja", "manzana verde"],
        kcal: 52.0,
        protein: 0.3,
        carbs: 14.0,
        fat: 0.2,
    },
    FoodRow {
        name: "banana",
        aliases: &["platano"],
        kcal: 89.0,
        protein: 1.1,
        carbs: 22.8,
        fat: 0.3,
    },
    FoodRow {
        name: "arroz blanco cocido",
        aliases: &["arroz"],
        kcal: 130.0,
        protein: 2.7,
        carbs: 28.2,
        fat: 0.3,
    },
    FoodRow {
        name: "pechuga de pollo cocida",
        aliases: &["pollo", "pechuga"],
        kcal: 165.0,
        protein: 31.0,
        carbs: 0.0,
        fat: 3.6,
    },
    FoodRow {
        name: "huevo",
        aliases: &["huevos"],
        kcal: 155.0,
        protein: 13.0,
        carbs: 1.1,
        fat: 11.0,
    },
    FoodRow {
        name: "pan",
        aliases: &["pan blanco"],
        kcal: 265.0,
        protein: 9.0,
        carbs: 49.0,
        fat: 3.2,
    },
    FoodRow {
        name: "lentejas cocidas",
        aliases: &["lentejas"],
        kcal: 116.0,
        protein: 9.0,
        carbs: 20.0,
        fat: 0.4,
    },
    FoodRow {
        name: "yogur natural",
        aliases: &["yogur", "yogurt"],
        kcal: 61.0,
        protein: 3.5,
        carbs: 4.7,
        fat: 3.3,
    },
];

struct ActivityRow {
    name: &'static str,
    aliases: &'static [&'static str],
    kcal_per_min_at_70kg: f64,
}

const ACTIVITIES: &[ActivityRow] = &[
    ActivityRow {
        name: "caminar",
        aliases: &["caminata"],
        kcal_per_min_at_70kg: 4.0,
    },
    ActivityRow {
        name: "correr",
        aliases: &["running"],
        kcal_per_min_at_70kg: 10.0,
    },
    ActivityRow {
        name: "bicicleta",
        aliases: &["bici", "ciclismo"],
        kcal_per_min_at_70kg: 7.0,
    },
    ActivityRow {
        name: "natación",
        aliases: &["natacion", "nadar"],
        kcal_per_min_at_70kg: 8.0,
    },
    ActivityRow {
        name: "yoga",
        aliases: &[],
        kcal_per_min_at_70kg: 3.0,
    },
    ActivityRow {
        name: "fuerza",
        aliases: &["pesas", "gimnasio"],
        kcal_per_min_at_70kg: 6.0,
    },
    ActivityRow {
        name: "bailar",
        aliases: &["baile", "danza"],
        kcal_per_min_at_70kg: 6.0,
    },
];

fn normalized_tokens(s: &str) -> Vec<String> {
    normalize(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(|part| part.to_string())
        .collect()
}

fn token_matches(target: &str, candidate: &str) -> bool {
    target == candidate
        || (target.len() >= 2 && candidate.starts_with(target))
        || (candidate.len() >= 2 && target.starts_with(candidate))
}

fn synonym_targets(synonyms: &[Synonym], query: &str) -> Vec<String> {
    let query_tokens = normalized_tokens(query);
    if query_tokens.is_empty() {
        return Vec::new();
    }
    synonyms
        .iter()
        .filter(|synonym| {
            let term_tokens = normalized_tokens(&synonym.term);
            term_tokens == query_tokens
        })
        .map(|synonym| synonym.target.clone())
        .collect()
}

fn match_score(name: &str, target: &str) -> Option<i64> {
    let target_tokens = normalized_tokens(target);
    if target_tokens.is_empty() {
        return None;
    }
    let name_tokens = normalized_tokens(name);
    let matched = target_tokens
        .iter()
        .filter(|target_token| {
            name_tokens
                .iter()
                .any(|name_token| token_matches(target_token, name_token))
        })
        .count();
    if matched == 0 {
        return None;
    }
    let name_joined = name_tokens.join(" ");
    let target_joined = target_tokens.join(" ");
    let mut score = matched as i64 * 20;
    if matched == target_tokens.len() {
        score += 200;
    }
    if name_joined == target_joined {
        score += 1000;
    } else if name_joined.starts_with(&target_joined) {
        score += 50;
    }
    score -= name_tokens.len().saturating_sub(target_tokens.len()) as i64;
    Some(score)
}

fn find_food<'a>(dataset: &'a FoodDataset, query: &str) -> Option<&'a FoodEntry> {
    let mut targets = synonym_targets(&dataset.synonyms, query);
    if targets.is_empty() {
        targets.push(query.to_string());
    }
    let mut best: Option<(i64, &FoodEntry)> = None;
    for entry in &dataset.entries {
        let Some(score) = targets
            .iter()
            .filter_map(|target| match_score(&entry.name, target))
            .max()
        else {
            continue;
        };
        let better = match best {
            None => true,
            Some((best_score, best_entry)) => {
                score > best_score || (score == best_score && entry.name < best_entry.name)
            }
        };
        if better {
            best = Some((score, entry));
        }
    }
    best.map(|(_, entry)| entry)
}

fn find_exercise<'a>(dataset: &'a ExerciseDataset, query: &str) -> Option<&'a ExerciseEntry> {
    let mut targets = synonym_targets(&dataset.synonyms, query);
    if targets.is_empty() {
        targets.push(query.to_string());
    }
    let mut best: Option<(i64, &ExerciseEntry)> = None;
    for entry in &dataset.entries {
        let Some(score) = targets
            .iter()
            .filter_map(|target| match_score(&entry.name, target))
            .max()
        else {
            continue;
        };
        let better = match best {
            None => true,
            Some((best_score, best_entry)) => {
                score > best_score || (score == best_score && entry.name < best_entry.name)
            }
        };
        if better {
            best = Some((score, entry));
        }
    }
    best.map(|(_, entry)| entry)
}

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
        .collect::<String>()
        .trim()
        .to_string()
}

fn format_number(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    if rounded.fract().abs() < f64::EPSILON {
        format!("{}", rounded as i64)
    } else {
        let mut text = format!("{rounded:.2}");
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text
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

fn push_source(sources: &mut Vec<Source>, source: Source) {
    let duplicate = sources
        .iter()
        .any(|s| s.kind == source.kind && s.source == source.source && s.text == source.text);
    if !duplicate {
        sources.push(source);
    }
}

/* ---------- strict argument parsing ---------- */

#[derive(Clone, Debug, PartialEq)]
enum JsonValue {
    Null,
    Bool(bool),
    Int(i64),
    Float(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(Vec<(String, JsonValue)>),
}

fn parse_args_object(args_json: &str) -> Result<Vec<(String, JsonValue)>, ToolError> {
    let mut parser = Parser::new(args_json);
    parser.skip_ws();
    let value = parser
        .parse_value()
        .map_err(|message| ToolError::InvalidArgument(format!("Argumentos JSON inválidos: {message}")))?;
    parser.skip_ws();
    if !parser.at_end() {
        return Err(ToolError::InvalidArgument(
            "Argumentos JSON inválidos: sobran caracteres al final.".into(),
        ));
    }
    match value {
        JsonValue::Object(entries) => Ok(entries),
        _ => Err(ToolError::InvalidArgument(
            "Los argumentos deben ser un objeto JSON.".into(),
        )),
    }
}

fn check_known_keys(
    args: &[(String, JsonValue)],
    allowed: &[&str],
) -> Result<(), ToolError> {
    for (key, _) in args {
        if !allowed.contains(&key.as_str()) {
            return Err(ToolError::InvalidArgument(format!(
                "Argumento desconocido «{key}»."
            )));
        }
    }
    Ok(())
}

fn lookup<'a>(args: &'a [(String, JsonValue)], key: &str) -> Option<&'a JsonValue> {
    args.iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value)
}

fn required_string(args: &[(String, JsonValue)], key: &str) -> Result<String, ToolError> {
    match lookup(args, key) {
        None => Err(ToolError::MissingArgument(key.to_string())),
        Some(JsonValue::String(value)) => {
            let trimmed = value.trim();
            if trimmed.is_empty() {
                return Err(ToolError::InvalidArgument(format!(
                    "El argumento «{key}» no puede estar vacío."
                )));
            }
            Ok(trimmed.to_string())
        }
        Some(_) => Err(ToolError::InvalidArgument(format!(
            "El argumento «{key}» debe ser un texto."
        ))),
    }
}

fn optional_string(
    args: &[(String, JsonValue)],
    key: &str,
) -> Result<Option<String>, ToolError> {
    match lookup(args, key) {
        None => Ok(None),
        Some(JsonValue::String(value)) => Ok(Some(value.trim().to_string())),
        Some(_) => Err(ToolError::InvalidArgument(format!(
            "El argumento «{key}» debe ser un texto."
        ))),
    }
}

fn required_integer(
    args: &[(String, JsonValue)],
    key: &str,
    minimum: i64,
    maximum: i64,
) -> Result<i64, ToolError> {
    match lookup(args, key) {
        None => Err(ToolError::MissingArgument(key.to_string())),
        Some(value) => validate_integer(key, value, minimum, maximum),
    }
}

fn optional_integer(
    args: &[(String, JsonValue)],
    key: &str,
    minimum: i64,
    maximum: i64,
) -> Result<Option<i64>, ToolError> {
    match lookup(args, key) {
        None => Ok(None),
        Some(value) => validate_integer(key, value, minimum, maximum).map(Some),
    }
}

fn validate_integer(
    key: &str,
    value: &JsonValue,
    minimum: i64,
    maximum: i64,
) -> Result<i64, ToolError> {
    let number = match value {
        JsonValue::Int(number) => *number,
        _ => {
            return Err(ToolError::InvalidArgument(format!(
                "El argumento «{key}» debe ser un número entero."
            )));
        }
    };
    if number < minimum || number > maximum {
        return Err(ToolError::OutOfRange(format!(
            "«{key}» debe estar entre {minimum} y {maximum} (recibido {number})."
        )));
    }
    Ok(number)
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn new(input: &str) -> Self {
        Parser {
            chars: input.chars().collect(),
            pos: 0,
        }
    }

    fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn bump(&mut self) -> Option<char> {
        let ch = self.peek()?;
        self.pos += 1;
        Some(ch)
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(' ' | '\n' | '\r' | '\t')) {
            self.pos += 1;
        }
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        match self.peek() {
            Some('{') => self.parse_object(),
            Some('[') => self.parse_array(),
            Some('"') => self.parse_string().map(JsonValue::String),
            Some('t') => self.parse_literal("true", JsonValue::Bool(true)),
            Some('f') => self.parse_literal("false", JsonValue::Bool(false)),
            Some('n') => self.parse_literal("null", JsonValue::Null),
            Some(c) if c == '-' || c.is_ascii_digit() => self.parse_number(),
            Some(c) => Err(format!("carácter inesperado «{c}»")),
            None => Err("fin inesperado del JSON".into()),
        }
    }

    fn parse_literal(&mut self, literal: &str, value: JsonValue) -> Result<JsonValue, String> {
        for expected in literal.chars() {
            match self.bump() {
                Some(ch) if ch == expected => {}
                _ => return Err(format!("se esperaba «{literal}»")),
            }
        }
        Ok(value)
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.bump(); // '{'
        let mut entries: Vec<(String, JsonValue)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some('}') {
            self.bump();
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some('"') {
                return Err("se esperaba una clave de objeto entre comillas".into());
            }
            let key = self.parse_string()?;
            if entries.iter().any(|(existing, _)| existing == &key) {
                return Err(format!("clave duplicada «{key}»"));
            }
            self.skip_ws();
            if self.bump() != Some(':') {
                return Err("se esperaba «:» después de la clave".into());
            }
            let value = self.parse_value()?;
            entries.push((key, value));
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some('}') => return Ok(JsonValue::Object(entries)),
                _ => return Err("se esperaba «,» o «}» en el objeto".into()),
            }
        }
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.bump(); // '['
        let mut items = Vec::new();
        self.skip_ws();
        if self.peek() == Some(']') {
            self.bump();
            return Ok(JsonValue::Array(items));
        }
        loop {
            let value = self.parse_value()?;
            items.push(value);
            self.skip_ws();
            match self.bump() {
                Some(',') => continue,
                Some(']') => return Ok(JsonValue::Array(items)),
                _ => return Err("se esperaba «,» o «]» en el arreglo".into()),
            }
        }
    }

    fn parse_string(&mut self) -> Result<String, String> {
        if self.bump() != Some('"') {
            return Err("se esperaba «\"»".into());
        }
        let mut out = String::new();
        loop {
            match self.bump() {
                None => return Err("cadena sin cerrar".into()),
                Some('"') => return Ok(out),
                Some('\\') => match self.bump() {
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some('/') => out.push('/'),
                    Some('b') => out.push('\u{0008}'),
                    Some('f') => out.push('\u{000c}'),
                    Some('n') => out.push('\n'),
                    Some('r') => out.push('\r'),
                    Some('t') => out.push('\t'),
                    Some('u') => {
                        let mut code = 0u32;
                        for _ in 0..4 {
                            let digit = self
                                .bump()
                                .and_then(|c| c.to_digit(16))
                                .ok_or_else(|| "escape \\u inválido".to_string())?;
                            code = code * 16 + digit;
                        }
                        let ch = char::from_u32(code)
                            .ok_or_else(|| "escape \\u fuera de rango".to_string())?;
                        out.push(ch);
                    }
                    _ => return Err("escape inválido".into()),
                },
                Some(ch) if (ch as u32) < 0x20 => {
                    return Err("carácter de control dentro de la cadena".into());
                }
                Some(ch) => out.push(ch),
            }
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some('-') {
            self.bump();
        }
        match self.peek() {
            Some('0') => {
                self.bump();
                if matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                    return Err("número con cero inicial inválido".into());
                }
            }
            Some(c) if c.is_ascii_digit() => {
                while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                    self.bump();
                }
            }
            _ => return Err("número inválido".into()),
        }
        let mut is_float = false;
        if self.peek() == Some('.') {
            is_float = true;
            self.bump();
            if !matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                return Err("falta la parte decimal del número".into());
            }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.bump();
            }
        }
        if matches!(self.peek(), Some('e' | 'E')) {
            is_float = true;
            self.bump();
            if matches!(self.peek(), Some('+' | '-')) {
                self.bump();
            }
            if !matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                return Err("falta el exponente del número".into());
            }
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.bump();
            }
        }
        let raw: String = self.chars[start..self.pos].iter().collect();
        if is_float {
            raw.parse::<f64>()
                .map(JsonValue::Float)
                .map_err(|_| "número decimal inválido".to_string())
        } else {
            raw.parse::<i64>()
                .map(JsonValue::Int)
                .map_err(|_| "número entero fuera de rango".to_string())
        }
    }
}
