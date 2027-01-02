//! atlas-server — HTTP shell around atlas-core with local SQLite persistence.
//!
//! Single user, single machine, no accounts and no paid services (S1).

use atlas_core::{
    assistant::{self, Context as AssistantContext, Intent, Source as AssistantSource},
    call_tool, classify, due, markdown::{render_area, render_captures, render_day},
    sanitize_query, streak, text_matches, tool_specs, top_k, when, Area, Answer, Capture,
    CaptureKind, DayEntry, DayError, DayItem, Doc, ExerciseDataset, ExerciseEntry, FoodDataset,
    FoodEntry, Interview, Plan, Profile, PromptKind, Synonym, ToolCapture, ToolContext, ToolError,
    ToolResult, ToolSpec,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex};
use tower_http::services::{ServeDir, ServeFile};

type Db = Arc<Mutex<rusqlite::Connection>>;

/// Local embedding backend. The server uses fastembed on CPU; tests inject a
/// deterministic fake so ranking and degradation stay testable without a model.
trait Embedder: Send + Sync {
    fn embed_query(&self, text: &str) -> Result<Vec<f32>, String>;
    fn embed_documents(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String>;
}

struct LocalEmbedder {
    model: Mutex<Option<fastembed::TextEmbedding>>,
}

impl LocalEmbedder {
    fn new() -> Self {
        Self {
            model: Mutex::new(None),
        }
    }

    fn ensure_loaded(&self) -> Result<std::sync::MutexGuard<'_, Option<fastembed::TextEmbedding>>, String> {
        let mut guard = self
            .model
            .lock()
            .map_err(|_| "el modelo local de embeddings quedó bloqueado".to_string())?;
        if guard.is_none() {
            let options = fastembed::TextInitOptions::new(
                fastembed::EmbeddingModel::ParaphraseMLMiniLML12V2,
            );
            let model = fastembed::TextEmbedding::try_new(options)
                .map_err(|e| format!("no se pudo cargar el modelo local de embeddings: {e}"))?;
            *guard = Some(model);
        }
        Ok(guard)
    }
}

impl Embedder for LocalEmbedder {
    fn embed_query(&self, text: &str) -> Result<Vec<f32>, String> {
        let guard = self.ensure_loaded()?;
        let model = guard.as_ref().expect("model is loaded");
        let vectors = model
            .query_embed([text], None)
            .map_err(|e| format!("no se pudo calcular el embedding: {e}"))?;
        vectors
            .into_iter()
            .next()
            .ok_or_else(|| "el modelo no devolvió ningún vector".to_string())
    }

    fn embed_documents(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
        if texts.is_empty() {
            return Ok(Vec::new());
        }
        let guard = self.ensure_loaded()?;
        let model = guard.as_ref().expect("model is loaded");
        model
            .passage_embed(texts, None)
            .map_err(|e| format!("no se pudieron calcular los embeddings: {e}"))
    }
}

#[derive(Clone, Default)]
struct Datasets {
    nutrition: Option<FoodDataset>,
    exercise: Option<ExerciseDataset>,
}

#[derive(Serialize)]
struct DatasetStatusDto {
    id: &'static str,
    label: &'static str,
    installed: bool,
    source: Option<String>,
    license: Option<String>,
    entries: usize,
}

impl Datasets {
    fn statuses(&self) -> Vec<DatasetStatusDto> {
        let nutrition = match &self.nutrition {
            Some(dataset) => DatasetStatusDto {
                id: "nutrition",
                label: "Nutrición",
                installed: true,
                source: Some(dataset.source.clone()),
                license: Some(dataset.license.clone()),
                entries: dataset.entries.len(),
            },
            None => DatasetStatusDto {
                id: "nutrition",
                label: "Nutrición",
                installed: false,
                source: None,
                license: None,
                entries: 0,
            },
        };
        let exercise = match &self.exercise {
            Some(dataset) => DatasetStatusDto {
                id: "exercise",
                label: "Ejercicio",
                installed: true,
                source: Some(dataset.source.clone()),
                license: Some(dataset.license.clone()),
                entries: dataset.entries.len(),
            },
            None => DatasetStatusDto {
                id: "exercise",
                label: "Ejercicio",
                installed: false,
                source: None,
                license: None,
                entries: 0,
            },
        };
        vec![nutrition, exercise]
    }
}

#[derive(Clone)]
struct AppState {
    db: Db,
    embedder: Arc<dyn Embedder>,
    datasets: Arc<Datasets>,
}

fn read_metadata(conn: &rusqlite::Connection) -> Result<BTreeMap<String, String>, String> {
    let mut stmt = conn
        .prepare("SELECT key, value FROM metadata")
        .map_err(|e| e.to_string())?;
    let rows = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| e.to_string())?;
    let mut meta = BTreeMap::new();
    for row in rows {
        let (key, value) = row.map_err(|e| e.to_string())?;
        meta.insert(key, value);
    }
    Ok(meta)
}

fn read_synonyms(conn: &rusqlite::Connection) -> Result<Vec<Synonym>, String> {
    let Ok(mut stmt) = conn.prepare("SELECT term, target FROM synonyms ORDER BY term, target") else {
        return Ok(Vec::new());
    };
    let rows = stmt
        .query_map([], |row| {
            Ok(Synonym {
                term: row.get(0)?,
                target: row.get(1)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut synonyms = Vec::new();
    for row in rows {
        synonyms.push(row.map_err(|e| e.to_string())?);
    }
    Ok(synonyms)
}

fn load_food_dataset(path: &FsPath) -> Result<Option<FoodDataset>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let conn = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
    let Ok(meta) = read_metadata(&conn) else {
        return Ok(None);
    };
    let source = meta.get("source").cloned().unwrap_or_default();
    let license = meta.get("license").cloned().unwrap_or_default();
    if source.trim().is_empty() || license.trim().is_empty() {
        return Ok(None);
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT name, kcal, protein, carbs, fat FROM foods ORDER BY name, id",
    ) else {
        return Ok(None);
    };
    let rows = stmt
        .query_map([], |row| {
            Ok(FoodEntry {
                name: row.get(0)?,
                kcal: row.get(1)?,
                protein: row.get(2)?,
                carbs: row.get(3)?,
                fat: row.get(4)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for row in rows {
        entries.push(row.map_err(|e| e.to_string())?);
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let synonyms = read_synonyms(&conn)?;
    Ok(Some(FoodDataset {
        source,
        license,
        entries,
        synonyms,
    }))
}

fn load_exercise_dataset(path: &FsPath) -> Result<Option<ExerciseDataset>, String> {
    if !path.exists() {
        return Ok(None);
    }
    let conn = rusqlite::Connection::open(path).map_err(|e| e.to_string())?;
    let Ok(meta) = read_metadata(&conn) else {
        return Ok(None);
    };
    let source = meta.get("source").cloned().unwrap_or_default();
    let license = meta.get("license").cloned().unwrap_or_default();
    if source.trim().is_empty() || license.trim().is_empty() {
        return Ok(None);
    }
    let Ok(mut stmt) = conn.prepare(
        "SELECT name, category, level, equipment, primary_muscles, met \
         FROM exercises ORDER BY name, id",
    ) else {
        return Ok(None);
    };
    let rows = stmt
        .query_map([], |row| {
            Ok(ExerciseEntry {
                name: row.get(0)?,
                category: row.get(1)?,
                level: row.get(2)?,
                equipment: row.get(3)?,
                primary_muscles: row.get(4)?,
                met: row.get(5)?,
            })
        })
        .map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for row in rows {
        entries.push(row.map_err(|e| e.to_string())?);
    }
    if entries.is_empty() {
        return Ok(None);
    }
    let synonyms = read_synonyms(&conn)?;
    Ok(Some(ExerciseDataset {
        source,
        license,
        entries,
        synonyms,
    }))
}

fn load_datasets(dir: &FsPath) -> Datasets {
    let nutrition = load_food_dataset(&dir.join("nutrition.sqlite"))
        .ok()
        .flatten();
    let exercise = load_exercise_dataset(&dir.join("exercise.sqlite"))
        .ok()
        .flatten();
    Datasets {
        nutrition,
        exercise,
    }
}

/// What the client needs to render the conversation.
#[derive(Serialize)]
struct StateDto {
    prompt: PromptDto,
    answers: usize,
    areas: Vec<Area>,
    done: bool,
    profile: Option<Profile>,
    plan: Option<Plan>,
}

#[derive(Serialize)]
struct PromptDto {
    kind: &'static str,
    area: Option<Area>,
    text: String,
}

impl StateDto {
    fn from(iv: &Interview) -> Self {
        let prompt = iv.current();
        let (kind, area) = match &prompt.kind {
            PromptKind::Score => ("score", None),
            PromptKind::Areas => ("areas", None),
            PromptKind::Goal(a) => ("goal", Some(*a)),
            PromptKind::Minutes => ("minutes", None),
            PromptKind::NormalDay => ("normal_day", None),
            PromptKind::Priority => ("priority", None),
            PromptKind::Done => ("done", None),
        };
        StateDto {
            prompt: PromptDto {
                kind,
                area,
                text: prompt.text,
            },
            answers: iv.answers_so_far(),
            areas: iv.chosen_areas().to_vec(),
            done: prompt.kind == PromptKind::Done,
            profile: iv.profile(),
            plan: iv.plan(),
        }
    }
}

/// Answers arriving from the browser (tagged so they survive JSON cleanly).
#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum AnswerInput {
    Score { value: u8 },
    Areas { areas: Vec<Area> },
    Text { value: String },
    Minutes { value: u32 },
    Area { area: Area },
}

impl From<AnswerInput> for Answer {
    fn from(input: AnswerInput) -> Answer {
        match input {
            AnswerInput::Score { value } => Answer::Score(value),
            AnswerInput::Areas { areas } => Answer::Areas(areas),
            AnswerInput::Text { value } => Answer::Text(value),
            AnswerInput::Minutes { value } => Answer::Minutes(value),
            AnswerInput::Area { area } => Answer::Area(area),
        }
    }
}

#[derive(Deserialize)]
struct GoalEdit {
    area: Area,
    text: String,
}

#[derive(Deserialize)]
struct NewCapture {
    text: String,
}

#[derive(Deserialize)]
struct AssistantInput {
    #[serde(
        default,
        alias = "text",
        alias = "prompt",
        alias = "input",
        alias = "question",
        alias = "q"
    )]
    message: String,
}

#[derive(Serialize)]
struct AssistantReplyDto {
    answer: String,
    sources: Vec<AssistantSource>,
}

#[derive(Serialize)]
struct CaptureDto {
    id: i64,
    kind: CaptureKind,
    text: String,
    amount: Option<f64>,
    created_at: i64,
    due_date: Option<String>,
}

#[derive(Deserialize)]
struct MinutesEdit {
    minutes: u32,
}

#[derive(Serialize)]
struct DayDto {
    date: String,
    items: Vec<DayItem>,
    mood: Option<u8>,
    note: Option<String>,
    done_count: usize,
    total: usize,
    closed: bool,
    streak: usize,
}

impl DayDto {
    fn from(day: DayEntry, streak: usize) -> Self {
        let done_count = day.done_count();
        let closed = day.is_closed();
        DayDto {
            date: day.date,
            total: day.items.len(),
            items: day.items,
            mood: day.mood,
            note: day.note,
            done_count,
            closed,
            streak,
        }
    }
}

#[derive(Serialize)]
struct CalendarDayDto {
    date: String,
    items: Vec<DayItem>,
    mood: Option<u8>,
    note: Option<String>,
    done_count: usize,
    total: usize,
    closed: bool,
    due: Vec<CaptureDto>,
}

#[derive(Serialize)]
struct CalendarDto {
    month: String,
    days: Vec<CalendarDayDto>,
}

#[derive(Deserialize)]
struct CalendarParams {
    month: String,
}

#[derive(Deserialize)]
struct DueParams {
    #[serde(default)]
    date: Option<String>,
}

#[derive(Serialize)]
struct ExportDto {
    paths: Vec<String>,
    days: usize,
    areas: usize,
    captures: usize,
}

#[derive(Deserialize)]
struct ToggleInput {
    index: usize,
}

#[derive(Deserialize)]
struct MoodInput {
    mood: u8,
}

#[derive(Deserialize)]
struct NoteInput {
    #[serde(default)]
    note: Option<String>,
}

#[derive(Deserialize)]
struct SearchParams {
    #[serde(default)]
    q: String,
    #[serde(default)]
    mode: Option<String>,
}

#[derive(Serialize)]
struct SearchHitDto {
    kind: &'static str,
    text: String,
    source: String,
    created_at: Option<i64>,
    mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    score: Option<f32>,
}

#[derive(Serialize)]
struct SearchResponseDto {
    hits: Vec<SearchHitDto>,
    semantic_ok: bool,
    semantic_message: Option<String>,
}

#[derive(Serialize)]
#[serde(untagged)]
enum SearchPayload {
    Keyword(Vec<SearchHitDto>),
    Semantic(SearchResponseDto),
}

#[derive(Debug)]
struct ApiError(String);

impl IntoResponse for ApiError {
    fn into_response(self) -> axum::response::Response {
        (StatusCode::BAD_REQUEST, Json(serde_json::json!({ "error": self.0 }))).into_response()
    }
}

impl From<atlas_core::InterviewError> for ApiError {
    fn from(err: atlas_core::InterviewError) -> Self {
        ApiError(err.to_string())
    }
}

impl From<atlas_core::CaptureError> for ApiError {
    fn from(err: atlas_core::CaptureError) -> Self {
        ApiError(err.to_string())
    }
}

impl From<DayError> for ApiError {
    fn from(err: DayError) -> Self {
        ApiError(err.to_string())
    }
}

fn load(db: &Db) -> Interview {
    let conn = db.lock().unwrap();
    let stored: Option<String> = conn
        .query_row("SELECT json FROM state WHERE id = 1", [], |row| row.get(0))
        .ok();
    stored
        .and_then(|json| serde_json::from_str::<Interview>(&json).ok())
        .unwrap_or_default()
}

fn save(db: &Db, iv: &Interview) -> Result<(), ApiError> {
    let conn = db.lock().unwrap();
    let json = serde_json::to_string(iv).map_err(|e| ApiError(e.to_string()))?;
    conn.execute(
        "INSERT INTO state (id, json) VALUES (1, ?1) \
         ON CONFLICT(id) DO UPDATE SET json = excluded.json",
        [json],
    )
    .map_err(|e| ApiError(e.to_string()))?;
    Ok(())
}

fn state_response(iv: &Interview) -> Json<StateDto> {
    Json(StateDto::from(iv))
}

async fn health() -> impl IntoResponse {
    Json(serde_json::json!({ "status": "ok", "app": "ATLAS" }))
}

async fn get_interview(State(state): State<AppState>) -> Json<StateDto> {
    let iv = load(&state.db);
    state_response(&iv)
}

async fn post_answer(
    State(state): State<AppState>,
    Json(input): Json<AnswerInput>,
) -> Result<Json<StateDto>, ApiError> {
    let mut iv = load(&state.db);
    iv.answer(input.into())?;
    save(&state.db, &iv)?;
    Ok(state_response(&iv))
}

async fn post_reset(State(state): State<AppState>) -> Result<Json<StateDto>, ApiError> {
    let iv = Interview::new();
    save(&state.db, &iv)?;
    Ok(state_response(&iv))
}

async fn post_goal(
    State(state): State<AppState>,
    Json(edit): Json<GoalEdit>,
) -> Result<Json<StateDto>, ApiError> {
    let mut iv = load(&state.db);
    iv.edit_goal(edit.area, &edit.text)?;
    save(&state.db, &iv)?;
    Ok(state_response(&iv))
}

async fn post_minutes(
    State(state): State<AppState>,
    Json(edit): Json<MinutesEdit>,
) -> Result<Json<StateDto>, ApiError> {
    let mut iv = load(&state.db);
    iv.edit_minutes(edit.minutes)?;
    save(&state.db, &iv)?;
    Ok(state_response(&iv))
}

fn capture_from_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<CaptureDto> {
    let kind: String = row.get(1)?;
    let kind = match kind.as_str() {
        "Tarea" => CaptureKind::Tarea,
        "Recordatorio" => CaptureKind::Recordatorio,
        "Gasto" => CaptureKind::Gasto,
        _ => CaptureKind::Idea,
    };
    Ok(CaptureDto {
        id: row.get(0)?,
        kind,
        text: row.get(2)?,
        amount: row.get(3)?,
        created_at: row.get(4)?,
        due_date: row.get(5)?,
    })
}

fn list_captures(db: &Db) -> Result<Vec<CaptureDto>, ApiError> {
    let conn = db.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, text, amount, created_at, due_date FROM captures \
             ORDER BY id DESC LIMIT 200",
        )
        .map_err(|e| ApiError(e.to_string()))?;
    let rows = stmt
        .query_map([], |row| capture_from_row(row))
        .map_err(|e| ApiError(e.to_string()))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| ApiError(e.to_string()))?);
    }
    Ok(out)
}

fn create_capture(db: &Db, text: &str) -> Result<Vec<CaptureDto>, ApiError> {
    let capture = classify(text)?;
    {
        let conn = db.lock().unwrap();
        let reference = today_date(&conn);
        let due_date = when::resolve(&capture.text, &reference);
        // Something dated that is not money is a reminder, not an idea (S3).
        let kind_label = if capture.kind == CaptureKind::Idea && due_date.is_some() {
            CaptureKind::Recordatorio.label()
        } else {
            capture.kind.label()
        };
        conn.execute(
            "INSERT INTO captures (kind, text, amount, created_at, due_date) \
             VALUES (?1, ?2, ?3, unixepoch(), ?4)",
            rusqlite::params![
                kind_label,
                capture.text,
                capture.amount,
                due_date
            ],
        )
        .map_err(|e| ApiError(e.to_string()))?;
    }
    list_captures(db)
}

async fn get_captures(State(state): State<AppState>) -> Result<Json<Vec<CaptureDto>>, ApiError> {
    Ok(Json(list_captures(&state.db)?))
}

async fn post_capture(
    State(state): State<AppState>,
    Json(body): Json<NewCapture>,
) -> Result<Json<Vec<CaptureDto>>, ApiError> {
    Ok(Json(create_capture(&state.db, &body.text)?))
}

fn assistant_context(db: &Db) -> Result<AssistantContext, ApiError> {
    let iv = load(db);
    let profile = iv.profile();
    let today = get_or_create_today(db)?;
    let days = {
        let conn = db.lock().unwrap();
        list_days(&conn)?
    };
    let streak_count = streak(&days);
    let captures = list_captures(db)?
        .into_iter()
        .map(|capture| Capture {
            kind: capture.kind,
            text: capture.text,
            amount: capture.amount,
        })
        .collect();
    Ok(AssistantContext {
        profile,
        today: Some(today),
        streak: streak_count,
        captures,
        days,
        retrieval: Vec::new(),
    })
}

fn assistant_reply(db: &Db, message: &str) -> Result<AssistantReplyDto, ApiError> {
    let mut ctx = assistant_context(db)?;
    if assistant::detect_intent(message) == Intent::Search {
        let query = assistant::extract_search_query(message);
        if !query.is_empty() {
            let hits = search_all(db, &query)?;
            ctx.retrieval = hits
                .into_iter()
                .map(|hit| AssistantSource {
                    kind: hit.kind.to_string(),
                    source: hit.source,
                    text: hit.text,
                })
                .collect();
        }
    }
    let reply = assistant::respond(message, &ctx);
    Ok(AssistantReplyDto {
        answer: reply.answer,
        sources: reply.sources,
    })
}

async fn post_assistant(
    State(state): State<AppState>,
    Json(body): Json<AssistantInput>,
) -> Result<Json<AssistantReplyDto>, ApiError> {
    let message = body.message.trim();
    if message.is_empty() {
        return Err(ApiError(
            "Escribí algo para que ATLAS te responda.".into(),
        ));
    }
    Ok(Json(assistant_reply(&state.db, message)?))
}

/// Read-only view for tools: `today` is built in memory when it was not saved
/// yet, so a rejected tool call never creates or changes stored state (S4).
fn tool_context(db: &Db, datasets: &Datasets) -> Result<ToolContext, ToolError> {
    let iv = load(db);
    let profile = iv.profile();
    let (date, days, existing_today) = {
        let conn = db.lock().unwrap();
        let date = today_date(&conn);
        let days = list_days(&conn).map_err(|e| ToolError::Unavailable(e.0))?;
        let existing = load_day(&conn, &date).map_err(|e| ToolError::Unavailable(e.0))?;
        (date, days, existing)
    };
    let today = match existing_today {
        Some(day) => day,
        None => {
            let items = iv.plan().map(|plan| plan.today).unwrap_or_default();
            DayEntry::new(&date, items)
        }
    };
    let streak_count = streak(&days);
    let captures = list_captures(db)
        .map_err(|e| ToolError::Unavailable(e.0))?
        .into_iter()
        .map(|capture| ToolCapture {
            kind: capture.kind,
            text: capture.text,
            amount: capture.amount,
            due_date: capture.due_date,
        })
        .collect();
    Ok(ToolContext {
        profile,
        today: Some(today),
        streak: streak_count,
        captures,
        days,
        retrieval: Vec::new(),
        food_dataset: datasets.nutrition.clone(),
        exercise_dataset: datasets.exercise.clone(),
    })
}

fn execute_tool(
    db: &Db,
    datasets: &Datasets,
    name: &str,
    args_json: &str,
) -> Result<ToolResult, ToolError> {
    let mut ctx = tool_context(db, datasets)?;
    let result = call_tool(name, args_json, &mut ctx)?;
    if name == "registrar_dia" {
        if let Some(day) = ctx.today.as_ref() {
            save_day(db, day).map_err(|e| ToolError::Unavailable(e.0))?;
        }
    }
    Ok(result)
}

#[derive(Deserialize)]
struct ToolCallInput {
    name: String,
    #[serde(default)]
    args: Option<serde_json::Value>,
    #[serde(default)]
    args_json: Option<String>,
}

struct ToolCallError(ToolError);

impl IntoResponse for ToolCallError {
    fn into_response(self) -> axum::response::Response {
        let code = self.0.code();
        let message = self.0.to_string();
        (
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": message, "code": code })),
        )
            .into_response()
    }
}

async fn get_tools() -> Json<Vec<ToolSpec>> {
    Json(tool_specs())
}

async fn get_datasets(State(state): State<AppState>) -> Json<Vec<DatasetStatusDto>> {
    Json(state.datasets.statuses())
}

async fn post_tool_call(
    State(state): State<AppState>,
    Json(body): Json<ToolCallInput>,
) -> Result<Json<ToolResult>, ToolCallError> {
    let args_json = match body.args_json {
        Some(raw) => raw,
        None => match body.args {
            Some(value) if !value.is_null() => serde_json::to_string(&value).map_err(|e| {
                ToolCallError(ToolError::InvalidArgument(format!(
                    "Argumentos JSON inválidos: {e}"
                )))
            })?,
            _ => "{}".to_string(),
        },
    };
    let result = execute_tool(&state.db, &state.datasets, body.name.trim(), &args_json)
        .map_err(ToolCallError)?;
    Ok(Json(result))
}

async fn delete_capture(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Vec<CaptureDto>>, ApiError> {
    {
        let conn = state.db.lock().unwrap();
        conn.execute("DELETE FROM captures WHERE id = ?1", [id])
            .map_err(|e| ApiError(e.to_string()))?;
    }
    Ok(Json(list_captures(&state.db)?))
}

fn open_db(path: &str) -> rusqlite::Connection {
    let conn = rusqlite::Connection::open(path).expect("cannot open the ATLAS database");
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS state (id INTEGER PRIMARY KEY, json TEXT NOT NULL);
         CREATE TABLE IF NOT EXISTS captures (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             kind TEXT NOT NULL,
             text TEXT NOT NULL,
             amount REAL,
             created_at INTEGER NOT NULL,
             due_date TEXT
         );
         CREATE TABLE IF NOT EXISTS days (
             date TEXT PRIMARY KEY,
             json TEXT NOT NULL
         );
         CREATE VIRTUAL TABLE IF NOT EXISTS captures_fts USING fts5(
             text,
             content='captures',
             content_rowid='id',
             tokenize='unicode61 remove_diacritics 2'
         );
         CREATE TABLE IF NOT EXISTS embeddings (
             kind TEXT NOT NULL,
             source TEXT NOT NULL,
             text TEXT NOT NULL,
             vector BLOB NOT NULL,
             PRIMARY KEY (kind, source, text)
         );
         CREATE TRIGGER IF NOT EXISTS captures_ai AFTER INSERT ON captures BEGIN
             INSERT INTO captures_fts(rowid, text) VALUES (new.id, new.text);
         END;
         CREATE TRIGGER IF NOT EXISTS captures_ad AFTER DELETE ON captures BEGIN
             INSERT INTO captures_fts(captures_fts, rowid, text)
             VALUES ('delete', old.id, old.text);
         END;
         CREATE TRIGGER IF NOT EXISTS captures_au AFTER UPDATE ON captures BEGIN
             INSERT INTO captures_fts(captures_fts, rowid, text)
             VALUES ('delete', old.id, old.text);
             INSERT INTO captures_fts(rowid, text) VALUES (new.id, new.text);
         END;
         INSERT INTO captures_fts(captures_fts) VALUES ('rebuild');",
    )
    .expect("cannot create the ATLAS tables");
    let has_due_date = {
        let mut stmt = conn
            .prepare("PRAGMA table_info(captures)")
            .expect("cannot inspect the captures table");
        let columns: Vec<String> = stmt
            .query_map([], |row| row.get::<_, String>(1))
            .expect("cannot read the captures columns")
            .filter_map(|column| column.ok())
            .collect();
        columns.iter().any(|name| name == "due_date")
    };
    if !has_due_date {
        conn.execute("ALTER TABLE captures ADD COLUMN due_date TEXT", [])
            .expect("cannot add the due_date column");
    }
    conn
}

fn today_date(conn: &rusqlite::Connection) -> String {
    conn.query_row("SELECT date('now', 'localtime')", [], |row| row.get(0))
        .expect("cannot read the local date")
}

fn load_day(conn: &rusqlite::Connection, date: &str) -> Result<Option<DayEntry>, ApiError> {
    let stored: Option<String> = conn
        .query_row("SELECT json FROM days WHERE date = ?1", [date], |row| {
            row.get(0)
        })
        .ok();
    match stored {
        Some(json) => serde_json::from_str::<DayEntry>(&json)
            .map(Some)
            .map_err(|e| ApiError(e.to_string())),
        None => Ok(None),
    }
}

fn list_days(conn: &rusqlite::Connection) -> Result<Vec<DayEntry>, ApiError> {
    let mut stmt = conn
        .prepare("SELECT json FROM days")
        .map_err(|e| ApiError(e.to_string()))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|e| ApiError(e.to_string()))?;
    let mut days = Vec::new();
    for row in rows {
        let json = row.map_err(|e| ApiError(e.to_string()))?;
        if let Ok(day) = serde_json::from_str::<DayEntry>(&json) {
            days.push(day);
        }
    }
    Ok(days)
}

fn save_day(db: &Db, day: &DayEntry) -> Result<(), ApiError> {
    let conn = db.lock().unwrap();
    let json = serde_json::to_string(day).map_err(|e| ApiError(e.to_string()))?;
    conn.execute(
        "INSERT INTO days (date, json) VALUES (?1, ?2) \
         ON CONFLICT(date) DO UPDATE SET json = excluded.json",
        rusqlite::params![day.date, json],
    )
    .map_err(|e| ApiError(e.to_string()))?;
    Ok(())
}

/// The current day, seeded from the current plan the first time it is requested.
fn get_or_create_today(db: &Db) -> Result<DayEntry, ApiError> {
    let date = {
        let conn = db.lock().unwrap();
        today_date(&conn)
    };
    {
        let conn = db.lock().unwrap();
        if let Some(day) = load_day(&conn, &date)? {
            return Ok(day);
        }
    }
    let iv = load(db);
    let items = iv.plan().map(|plan| plan.today).unwrap_or_default();
    let day = DayEntry::new(&date, items);
    save_day(db, &day)?;
    Ok(day)
}

fn day_response(db: &Db, day: DayEntry) -> Result<Json<DayDto>, ApiError> {
    let days = {
        let conn = db.lock().unwrap();
        list_days(&conn)?
    };
    let streak = streak(&days);
    Ok(Json(DayDto::from(day, streak)))
}

async fn get_today(State(state): State<AppState>) -> Result<Json<DayDto>, ApiError> {
    let day = get_or_create_today(&state.db)?;
    day_response(&state.db, day)
}

async fn post_toggle(
    State(state): State<AppState>,
    Json(input): Json<ToggleInput>,
) -> Result<Json<DayDto>, ApiError> {
    let mut day = get_or_create_today(&state.db)?;
    day.toggle(input.index)?;
    save_day(&state.db, &day)?;
    day_response(&state.db, day)
}

async fn post_mood(
    State(state): State<AppState>,
    Json(input): Json<MoodInput>,
) -> Result<Json<DayDto>, ApiError> {
    let mut day = get_or_create_today(&state.db)?;
    day.set_mood(input.mood)?;
    save_day(&state.db, &day)?;
    day_response(&state.db, day)
}

async fn post_note(
    State(state): State<AppState>,
    Json(input): Json<NoteInput>,
) -> Result<Json<DayDto>, ApiError> {
    let mut day = get_or_create_today(&state.db)?;
    day.set_note(input.note.as_deref().unwrap_or(""));
    save_day(&state.db, &day)?;
    day_response(&state.db, day)
}

fn valid_month(month: &str) -> bool {
    let bytes = month.as_bytes();
    if bytes.len() != 7 || bytes[4] != b'-' {
        return false;
    }
    let year = &month[0..4];
    let month_num = &month[5..7];
    if !year.bytes().all(|b| b.is_ascii_digit())
        || !month_num.bytes().all(|b| b.is_ascii_digit())
    {
        return false;
    }
    match year.parse::<u32>() {
        Ok(y) if y >= 1 => {}
        _ => return false,
    }
    matches!(month_num.parse::<u32>(), Ok(1..=12))
}

fn calendar_for(db: &Db, month: &str) -> Result<CalendarDto, ApiError> {
    if !valid_month(month) {
        return Err(ApiError("El mes debe tener formato YYYY-MM.".into()));
    }
    let prefix = format!("{month}-");
    let (days, due_captures) = {
        let conn = db.lock().unwrap();
        let days = list_days(&conn)?;
        let mut stmt = conn
            .prepare(
                "SELECT id, kind, text, amount, created_at, due_date FROM captures \
                 WHERE due_date LIKE ?1 ORDER BY id ASC",
            )
            .map_err(|e| ApiError(e.to_string()))?;
        let rows = stmt
            .query_map([format!("{prefix}%")], |row| capture_from_row(row))
            .map_err(|e| ApiError(e.to_string()))?;
        let mut due = Vec::new();
        for row in rows {
            due.push(row.map_err(|e| ApiError(e.to_string()))?);
        }
        (days, due)
    };

    let mut by_date: BTreeMap<String, CalendarDayDto> = BTreeMap::new();
    for day in days.into_iter().filter(|day| day.date.starts_with(&prefix)) {
        let done_count = day.done_count();
        let closed = day.is_closed();
        let total = day.items.len();
        by_date.insert(
            day.date.clone(),
            CalendarDayDto {
                date: day.date,
                items: day.items,
                mood: day.mood,
                note: day.note,
                done_count,
                total,
                closed,
                due: Vec::new(),
            },
        );
    }

    for capture in due_captures {
        let Some(date) = capture.due_date.clone() else {
            continue;
        };
        let entry = by_date.entry(date.clone()).or_insert_with(|| CalendarDayDto {
            date,
            items: Vec::new(),
            mood: None,
            note: None,
            done_count: 0,
            total: 0,
            closed: false,
            due: Vec::new(),
        });
        entry.due.push(capture);
    }

    Ok(CalendarDto {
        month: month.to_string(),
        days: by_date.into_values().collect(),
    })
}

async fn get_calendar(
    State(state): State<AppState>,
    Query(params): Query<CalendarParams>,
) -> Result<Json<CalendarDto>, ApiError> {
    Ok(Json(calendar_for(&state.db, &params.month)?))
}

/// Captures due on `date` or before it, oldest due date first (S1).
fn due_captures(db: &Db, date: &str) -> Result<Vec<CaptureDto>, ApiError> {
    if !due::is_valid_date(date) {
        return Err(ApiError("La fecha debe tener formato YYYY-MM-DD.".into()));
    }
    let mut items: Vec<CaptureDto> = list_captures(db)?
        .into_iter()
        .filter(|capture| due::is_due_today(capture.due_date.as_deref(), date))
        .collect();
    items.sort_by(|a, b| {
        a.due_date
            .cmp(&b.due_date)
            .then_with(|| a.id.cmp(&b.id))
    });
    Ok(items)
}

async fn get_due(
    State(state): State<AppState>,
    Query(params): Query<DueParams>,
) -> Result<Json<Vec<CaptureDto>>, ApiError> {
    let date = match params.date {
        Some(date) => date,
        None => {
            let conn = state.db.lock().unwrap();
            today_date(&conn)
        }
    };
    Ok(Json(due_captures(&state.db, &date)?))
}

fn search_all(db: &Db, raw_query: &str) -> Result<Vec<SearchHitDto>, ApiError> {
    let query = sanitize_query(raw_query);
    if query.is_empty() {
        return Ok(Vec::new());
    }

    let (mut hits, days) = {
        let conn = db.lock().unwrap();
        let mut stmt = conn
            .prepare(
                "SELECT c.kind, c.text, c.created_at \
                 FROM captures_fts f JOIN captures c ON c.id = f.rowid \
                 WHERE captures_fts MATCH ?1 \
                 ORDER BY c.created_at DESC, c.id DESC LIMIT 100",
            )
            .map_err(|e| ApiError(e.to_string()))?;
        let rows = stmt
            .query_map([&query], |row| {
                Ok(SearchHitDto {
                    kind: "captura",
                    text: row.get(1)?,
                    source: row.get(0)?,
                    created_at: Some(row.get(2)?),
                    mode: "keyword",
                score: None,
                })
            })
            .map_err(|e| ApiError(e.to_string()))?;
        let mut hits = Vec::new();
        for row in rows {
            hits.push(row.map_err(|e| ApiError(e.to_string()))?);
        }
        let days = list_days(&conn)?;
        (hits, days)
    };

    let mut notes: Vec<DayEntry> = days
        .into_iter()
        .filter(|day| {
            day.note
                .as_deref()
                .map(|note| text_matches(note, &query))
                .unwrap_or(false)
        })
        .collect();
    notes.sort_by(|a, b| b.date.cmp(&a.date));
    for day in notes {
        if let Some(note) = day.note {
            hits.push(SearchHitDto {
                kind: "nota",
                text: note,
                source: day.date,
                created_at: None,
                mode: "keyword",
                score: None,
            });
        }
    }

    let iv = load(db);
    if let Some(plan) = iv.plan() {
        for goal in plan.goals {
            if text_matches(&goal.text, &query) {
                hits.push(SearchHitDto {
                    kind: "meta",
                    text: goal.text,
                    source: goal.area.label().to_string(),
                    created_at: None,
                    mode: "keyword",
                score: None,
                });
            }
        }
    }

    Ok(hits)
}

struct IndexDoc {
    kind: &'static str,
    source: String,
    text: String,
}

fn indexable_docs(db: &Db) -> Result<Vec<IndexDoc>, ApiError> {
    let mut docs = Vec::new();
    for capture in list_captures(db)? {
        docs.push(IndexDoc {
            kind: "captura",
            source: capture.kind.label().to_string(),
            text: capture.text,
        });
    }
    let days = {
        let conn = db.lock().unwrap();
        list_days(&conn)?
    };
    for day in days {
        if let Some(note) = day.note {
            let note = note.trim();
            if !note.is_empty() {
                docs.push(IndexDoc {
                    kind: "nota",
                    source: day.date,
                    text: note.to_string(),
                });
            }
        }
    }
    let iv = load(db);
    if let Some(plan) = iv.plan() {
        for goal in plan.goals {
            docs.push(IndexDoc {
                kind: "meta",
                source: goal.area.label().to_string(),
                text: goal.text,
            });
        }
    }
    Ok(docs)
}

fn vector_to_blob(vector: &[f32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(vector.len() * 4);
    for value in vector {
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

fn blob_to_vector(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|chunk| f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]))
        .collect()
}

fn rebuild_embeddings(db: &Db, embedder: &dyn Embedder) -> Result<usize, ApiError> {
    let docs = indexable_docs(db)?;
    if docs.is_empty() {
        let conn = db.lock().unwrap();
        conn.execute("DELETE FROM embeddings", [])
            .map_err(|e| ApiError(e.to_string()))?;
        return Ok(0);
    }
    let texts: Vec<String> = docs.iter().map(|doc| doc.text.clone()).collect();
    let vectors = embedder
        .embed_documents(&texts)
        .map_err(ApiError)?;
    if vectors.len() != docs.len() {
        return Err(ApiError(
            "el modelo devolvió una cantidad de vectores inesperada".into(),
        ));
    }
    let mut conn = db.lock().unwrap();
    let tx = conn
        .transaction()
        .map_err(|e| ApiError(e.to_string()))?;
    tx.execute("DELETE FROM embeddings", [])
        .map_err(|e| ApiError(e.to_string()))?;
    for (doc, vector) in docs.iter().zip(vectors.iter()) {
        tx.execute(
            "INSERT INTO embeddings (kind, source, text, vector) VALUES (?1, ?2, ?3, ?4)",
            rusqlite::params![doc.kind, doc.source, doc.text, vector_to_blob(vector)],
        )
        .map_err(|e| ApiError(e.to_string()))?;
    }
    tx.commit().map_err(|e| ApiError(e.to_string()))?;
    Ok(docs.len())
}

fn kind_from_str(kind: &str) -> &'static str {
    match kind {
        "nota" => "nota",
        "meta" => "meta",
        _ => "captura",
    }
}

fn search_semantic(
    db: &Db,
    embedder: &dyn Embedder,
    raw_query: &str,
) -> Result<SearchResponseDto, ApiError> {
    let keyword_hits = search_all(db, raw_query)?;
    if raw_query.trim().is_empty() {
        return Ok(SearchResponseDto {
            hits: Vec::new(),
            semantic_ok: true,
            semantic_message: None,
        });
    }

    let stored = {
        let conn = db.lock().unwrap();
        let mut stmt = conn
            .prepare("SELECT kind, source, text, vector FROM embeddings")
            .map_err(|e| ApiError(e.to_string()))?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, Vec<u8>>(3)?,
                ))
            })
            .map_err(|e| ApiError(e.to_string()))?;
        let mut out = Vec::new();
        for row in rows {
            out.push(row.map_err(|e| ApiError(e.to_string()))?);
        }
        out
    };

    if stored.is_empty() {
        return Ok(SearchResponseDto {
            hits: keyword_hits,
            semantic_ok: false,
            semantic_message: Some(
                "El índice semántico está vacío. Reconstruilo para buscar por significado."
                    .into(),
            ),
        });
    }

    let query_vector = match embedder.embed_query(raw_query.trim()) {
        Ok(vector) => vector,
        Err(error) => {
            return Ok(SearchResponseDto {
                hits: keyword_hits,
                semantic_ok: false,
                semantic_message: Some(format!(
                    "Búsqueda semántica no disponible: {error}. Mostrando solo resultados por palabras clave."
                )),
            });
        }
    };

    let docs: Vec<Doc> = stored
        .iter()
        .map(|(_, _, text, blob)| Doc {
            text: text.clone(),
            vector: blob_to_vector(blob),
        })
        .collect();
    let ranked = top_k(&query_vector, &docs, 5);

    let mut hits = keyword_hits;
    let mut seen: HashSet<(String, String, String)> = hits
        .iter()
        .map(|hit| (hit.kind.to_string(), hit.source.clone(), hit.text.clone()))
        .collect();
    for (index, score) in ranked {
        if score <= 0.0 {
            continue;
        }
        let (kind, source, text, _) = &stored[index];
        let key = (kind.clone(), source.clone(), text.clone());
        if !seen.insert(key) {
            continue;
        }
        hits.push(SearchHitDto {
            kind: kind_from_str(kind),
            text: text.clone(),
            source: source.clone(),
            created_at: None,
            mode: "semantic",
            score: Some(score),
        });
    }

    Ok(SearchResponseDto {
        hits,
        semantic_ok: true,
        semantic_message: None,
    })
}

async fn get_search(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> Result<Json<SearchPayload>, ApiError> {
    if params.mode.as_deref() == Some("semantic") {
        Ok(Json(SearchPayload::Semantic(search_semantic(
            &state.db,
            state.embedder.as_ref(),
            &params.q,
        )?)))
    } else {
        Ok(Json(SearchPayload::Keyword(search_all(
            &state.db,
            &params.q,
        )?)))
    }
}

async fn post_rebuild_embeddings(
    State(state): State<AppState>,
) -> Result<Json<serde_json::Value>, ApiError> {
    let indexed = rebuild_embeddings(&state.db, state.embedder.as_ref())?;
    Ok(Json(serde_json::json!({ "indexed": indexed })))
}

fn write_vault_file(vault: &FsPath, relative: &str, content: &str) -> Result<String, ApiError> {
    let target = vault.join(relative);
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent).map_err(|e| ApiError(e.to_string()))?;
    }
    fs::write(&target, content).map_err(|e| ApiError(e.to_string()))?;
    Ok(target.to_string_lossy().into_owned())
}

async fn post_export(State(state): State<AppState>) -> Result<Json<ExportDto>, ApiError> {
    let iv = load(&state.db);
    let profile = iv.profile();
    let plan = iv.plan();
    let mut days = {
        let conn = state.db.lock().unwrap();
        list_days(&conn)?
    };
    days.sort_by(|a, b| a.date.cmp(&b.date));
    let captures: Vec<Capture> = list_captures(&state.db)?
        .into_iter()
        .map(|c| Capture {
            kind: c.kind,
            text: c.text,
            amount: c.amount,
        })
        .collect();
    let chosen_areas = profile
        .as_ref()
        .map(|p| p.areas.clone())
        .unwrap_or_default();
    let vault_env = std::env::var("ATLAS_VAULT").unwrap_or_else(|_| "data/vault".to_string());
    let vault = PathBuf::from(vault_env);

    let mut paths = Vec::new();
    let mut day_count = 0;
    for day in days.iter().filter(|d| !d.date.is_empty()) {
        let content = render_day(day, &chosen_areas);
        paths.push(write_vault_file(
            &vault,
            &format!("diario/{}.md", day.date),
            &content,
        )?);
        day_count += 1;
    }

    let mut area_count = 0;
    for area in &chosen_areas {
        let goal = plan
            .as_ref()
            .and_then(|p| p.goals.iter().find(|g| g.area == *area))
            .map(|g| g.text.as_str());
        let content = render_area(*area, goal, &days);
        paths.push(write_vault_file(
            &vault,
            &format!("areas/{}.md", area.label()),
            &content,
        )?);
        area_count += 1;
    }

    paths.push(write_vault_file(
        &vault,
        "capturas.md",
        &render_captures(&captures),
    )?);

    Ok(Json(ExportDto {
        paths,
        days: day_count,
        areas: area_count,
        captures: captures.len(),
    }))
}

fn router(state: AppState, web_dir: &str) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/interview", get(get_interview))
        .route("/interview/answer", post(post_answer))
        .route("/interview/reset", post(post_reset))
        .route("/profile/goal", post(post_goal))
        .route("/profile/minutes", post(post_minutes))
        .route("/captures", get(get_captures).post(post_capture))
        .route("/captures/{id}", delete(delete_capture))
        .route("/assistant", post(post_assistant))
        .route("/tools", get(get_tools))
        .route("/tools/call", post(post_tool_call))
        .route("/datasets", get(get_datasets))
        .route("/today", get(get_today))
        .route("/today/toggle", post(post_toggle))
        .route("/today/mood", post(post_mood))
        .route("/today/note", post(post_note))
        .route("/calendar", get(get_calendar))
        .route("/due", get(get_due))
        .route("/search", get(get_search))
        .route("/search/rebuild", post(post_rebuild_embeddings))
        .route("/export", post(post_export));

    let index = ServeFile::new(format!("{web_dir}/index.html"));
    let static_files = ServeDir::new(web_dir).fallback(index);

    Router::new()
        .nest("/api", api)
        .fallback_service(static_files)
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let port: u16 = std::env::var("ATLAS_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(8787);
    let db_path = std::env::var("ATLAS_DB").unwrap_or_else(|_| "data/atlas.db".to_string());
    let web_dir = std::env::var("ATLAS_WEB").unwrap_or_else(|_| "apps/web/dist".to_string());
    let datasets_dir =
        std::env::var("ATLAS_DATASETS").unwrap_or_else(|_| "data/datasets".to_string());

    if let Some(parent) = std::path::Path::new(&db_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if std::env::var_os("FASTEMBED_CACHE_DIR").is_none() {
        std::env::set_var("FASTEMBED_CACHE_DIR", "data/fastembed_cache");
    }

    let state = AppState {
        db: Arc::new(Mutex::new(open_db(&db_path))),
        embedder: Arc::new(LocalEmbedder::new()),
        datasets: Arc::new(load_datasets(FsPath::new(&datasets_dir))),
    };
    let app = router(state, &web_dir);
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .expect("cannot bind the ATLAS port");
    println!("ATLAS listening on http://localhost:{port}");
    axum::serve(listener, app)
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .expect("server error");
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeEmbedder {
        fail: bool,
    }

    impl Embedder for FakeEmbedder {
        fn embed_query(&self, text: &str) -> Result<Vec<f32>, String> {
            if self.fail {
                return Err("modelo no disponible".into());
            }
            Ok(match text {
                "cansado" | "sin energia" => vec![1.0, 0.0],
                _ => vec![0.0, 1.0],
            })
        }

        fn embed_documents(&self, texts: &[String]) -> Result<Vec<Vec<f32>>, String> {
            if self.fail {
                return Err("modelo no disponible".into());
            }
            Ok(texts
                .iter()
                .map(|text| match text.as_str() {
                    "sin energía" => vec![1.0, 0.0],
                    "comprar pan" => vec![0.1, 1.0],
                    _ => vec![0.5, 0.5],
                })
                .collect())
        }
    }

    #[test]
    fn semantic_search_ranks_by_meaning_and_labels_results() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at) \
                 VALUES ('Idea', 'sin energía', NULL, 10), \
                        ('Tarea', 'comprar pan', NULL, 20)",
                [],
            )
            .unwrap();
        }
        let embedder = FakeEmbedder { fail: false };
        assert_eq!(rebuild_embeddings(&db, &embedder).unwrap(), 2);

        let out = search_semantic(&db, &embedder, "cansado").unwrap();
        assert!(out.semantic_ok);
        assert!(out.semantic_message.is_none());
        assert_eq!(out.hits.len(), 2);
        assert_eq!(out.hits[0].text, "sin energía");
        assert_eq!(out.hits[0].mode, "semantic");
        assert_eq!(out.hits[1].text, "comprar pan");

        let combined = search_semantic(&db, &embedder, "sin energia").unwrap();
        let matching: Vec<_> = combined
            .hits
            .iter()
            .filter(|hit| hit.text == "sin energía")
            .collect();
        assert_eq!(matching.len(), 1);
        assert_eq!(matching[0].mode, "keyword");
    }

    #[test]
    fn rebuild_indexes_captures_notes_and_goals() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at) \
                 VALUES ('Idea', 'sin energía', NULL, 10)",
                [],
            )
            .unwrap();
            let day = DayEntry {
                date: "2026-01-05".into(),
                items: vec![],
                mood: None,
                note: Some("dormir poco".into()),
            };
            let json = serde_json::to_string(&day).unwrap();
            conn.execute(
                "INSERT INTO days (date, json) VALUES (?1, ?2)",
                rusqlite::params![day.date, json],
            )
            .unwrap();
        }
        let mut iv = Interview::new();
        iv.answer(Answer::Score(6)).unwrap();
        iv.answer(Answer::Areas(vec![Area::Mente])).unwrap();
        iv.answer(Answer::Text("bajar el estrés".into()))
            .unwrap();
        iv.answer(Answer::Minutes(20)).unwrap();
        iv.answer(Answer::Text("Día normal".into())).unwrap();
        iv.answer(Answer::Area(Area::Mente)).unwrap();
        save(&db, &iv).unwrap();

        let embedder = FakeEmbedder { fail: false };
        assert_eq!(rebuild_embeddings(&db, &embedder).unwrap(), 3);
    }

    #[test]
    fn semantic_search_degrades_to_keyword_when_model_unavailable() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at) \
                 VALUES ('Recordatorio', 'Turno con el médico', NULL, 10)",
                [],
            )
            .unwrap();
        }
        rebuild_embeddings(&db, &FakeEmbedder { fail: false }).unwrap();
        let embedder = FakeEmbedder { fail: true };
        let out = search_semantic(&db, &embedder, "medico").unwrap();
        assert!(!out.semantic_ok);
        assert!(out
            .semantic_message
            .unwrap_or_default()
            .contains("modelo no disponible"));
        assert_eq!(out.hits.len(), 1);
        assert_eq!(out.hits[0].kind, "captura");
        assert_eq!(out.hits[0].mode, "keyword");
    }

    #[test]
    fn semantic_search_reports_empty_index_without_pretending() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at) \
                 VALUES ('Recordatorio', 'Turno con el médico', NULL, 10)",
                [],
            )
            .unwrap();
        }
        let embedder = FakeEmbedder { fail: false };
        let out = search_semantic(&db, &embedder, "medico").unwrap();
        assert!(!out.semantic_ok);
        assert!(out
            .semantic_message
            .unwrap_or_default()
            .to_lowercase()
            .contains("índice"));
        assert_eq!(out.hits.len(), 1);
        assert_eq!(out.hits[0].mode, "keyword");
    }

    #[test]
    #[ignore = "probe requires downloading the local embedding model"]
    fn probe_local_embedding_runs_on_cpu() {
        use fastembed::{EmbeddingModel, TextEmbedding, TextInitOptions};

        let model = TextEmbedding::try_new(TextInitOptions::new(EmbeddingModel::ParaphraseMLMiniLML12V2))
            .expect("load local embedding model");
        let vectors = model
            .embed(["Hoy gasté mucha plata en el supermercado"], None)
            .expect("embed Spanish text");
        assert_eq!(vectors.len(), 1);
        assert_eq!(vectors[0].len(), 384);
        assert!(vectors[0].iter().all(|v| v.is_finite()));
    }

    #[test]
    fn bundled_sqlite_has_fts5() {
        let conn = rusqlite::Connection::open_in_memory().expect("open in-memory db");
        conn.execute_batch(
            "CREATE VIRTUAL TABLE docs USING fts5(
                 text, tokenize = 'unicode61 remove_diacritics 2'
             );
             INSERT INTO docs (text) VALUES ('médico café');",
        )
        .expect("FTS5 should be available in the bundled SQLite");
        let hits: i64 = conn
            .query_row(
                "SELECT count(*) FROM docs WHERE docs MATCH 'cafe'",
                [],
                |row| row.get(0),
            )
            .expect("FTS5 MATCH should work");
        assert_eq!(hits, 1);
    }

    #[test]
    fn captures_fts_stays_in_sync_with_captures() {
        let conn = open_db(":memory:");
        conn.execute(
            "INSERT INTO captures (kind, text, amount, created_at) \
             VALUES ('Idea', 'Turno con el médico', NULL, 1)",
            [],
        )
        .unwrap();
        let hits: i64 = conn
            .query_row(
                "SELECT count(*) FROM captures_fts WHERE captures_fts MATCH 'medico'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(hits, 1);

        conn.execute("DELETE FROM captures", []).unwrap();
        let hits: i64 = conn
            .query_row(
                "SELECT count(*) FROM captures_fts WHERE captures_fts MATCH 'medico'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(hits, 0);
    }

    #[test]
    fn search_finds_captures_notes_and_goals_accent_insensitively() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at) \
                 VALUES ('Recordatorio', 'Turno con el médico', NULL, 10)",
                [],
            )
            .unwrap();
            let day = DayEntry {
                date: "2026-01-05".into(),
                items: vec![],
                mood: None,
                note: Some("Tomar café después".into()),
            };
            let json = serde_json::to_string(&day).unwrap();
            conn.execute(
                "INSERT INTO days (date, json) VALUES (?1, ?2)",
                rusqlite::params![day.date, json],
            )
            .unwrap();
        }
        let mut iv = Interview::new();
        iv.answer(Answer::Score(7)).unwrap();
        iv.answer(Answer::Areas(vec![Area::Salud])).unwrap();
        iv.answer(Answer::Text("Turno con el médico".into()))
            .unwrap();
        iv.answer(Answer::Minutes(20)).unwrap();
        iv.answer(Answer::Text("Día normal".into())).unwrap();
        iv.answer(Answer::Area(Area::Salud)).unwrap();
        save(&db, &iv).unwrap();

        let hits = search_all(&db, "MEDICO").unwrap();
        assert_eq!(hits.len(), 2);
        assert!(hits
            .iter()
            .any(|h| h.kind == "captura" && h.source == "Recordatorio"));
        assert!(hits
            .iter()
            .any(|h| h.kind == "meta" && h.source == "Salud"));

        let cafe = search_all(&db, "\"CafÉ\"").unwrap();
        assert_eq!(cafe.len(), 1);
        assert_eq!(cafe[0].kind, "nota");
        assert_eq!(cafe[0].source, "2026-01-05");

        assert!(search_all(&db, "***()--").unwrap().is_empty());
        assert!(search_all(&db, "AND OR NOT").unwrap().is_empty());
    }

    fn save_done_interview(db: &Db) {
        let mut iv = Interview::new();
        iv.answer(Answer::Score(7)).unwrap();
        iv.answer(Answer::Areas(vec![Area::Salud, Area::Dinero]))
            .unwrap();
        iv.answer(Answer::Text("Correr tres veces por semana".into()))
            .unwrap();
        iv.answer(Answer::Text("Anotar cada gasto".into()))
            .unwrap();
        iv.answer(Answer::Minutes(30)).unwrap();
        iv.answer(Answer::Text("Trabajo y un rato de lectura".into()))
            .unwrap();
        iv.answer(Answer::Area(Area::Salud)).unwrap();
        save(db, &iv).unwrap();
    }

    #[test]
    fn assistant_today_uses_stored_day_profile_and_streak() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        save_done_interview(&db);

        let mut today = get_or_create_today(&db).unwrap();
        today.toggle(0).unwrap();
        today.set_mood(8).unwrap();
        today.set_note("Me trabé con lo segundo");
        save_day(&db, &today).unwrap();

        let yesterday: String = {
            let conn = db.lock().unwrap();
            conn.query_row("SELECT date('now', 'localtime', '-1 day')", [], |row| {
                row.get(0)
            })
            .unwrap()
        };
        let mut prev = DayEntry::new(&yesterday, vec!["Algo".into()]);
        prev.toggle(0).unwrap();
        save_day(&db, &prev).unwrap();

        let reply = assistant_reply(&db, "¿Qué tengo que hacer hoy?").unwrap();
        assert!(reply.answer.contains("1/3"), "{}", reply.answer);
        assert!(reply.answer.contains("8/10"), "{}", reply.answer);
        assert!(reply.answer.contains("racha de 2"), "{}", reply.answer);
        assert!(reply.answer.contains("30"), "{}", reply.answer);
        assert!(reply.answer.contains("Salud"), "{}", reply.answer);
    }

    #[test]
    fn assistant_money_and_past_text_are_grounded_with_sources() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        save_done_interview(&db);
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at) \
                 VALUES ('Gasto', 'Gasté 1500 en comida', 1500, 10), \
                        ('Recordatorio', 'Turno con el médico', NULL, 20)",
                [],
            )
            .unwrap();
        }
        let mut cafe = DayEntry::new("2026-01-05", vec![]);
        cafe.set_note("Tomar café después de almorzar");
        save_day(&db, &cafe).unwrap();

        let money = assistant_reply(&db, "¿Cuánto gasté?").unwrap();
        assert!(money.answer.contains("1500"), "{}", money.answer);

        let notes = assistant_reply(&db, "¿Qué anoté sobre el café?").unwrap();
        assert!(
            notes.answer.contains("Tomar café después de almorzar"),
            "{}",
            notes.answer
        );
        assert!(
            notes
                .sources
                .iter()
                .any(|s| s.kind == "nota" && s.source == "2026-01-05"),
            "expected the note as a named source"
        );

        let capture = assistant_reply(&db, "¿Qué anoté sobre el médico?").unwrap();
        assert!(
            capture.answer.contains("Turno con el médico"),
            "{}",
            capture.answer
        );
        assert!(
            capture
                .sources
                .iter()
                .any(|s| s.kind == "captura" && s.source == "Recordatorio"),
            "expected the capture as a named source"
        );

        let unknown = assistant_reply(&db, "Me gustaría pintar el techo de azul").unwrap();
        assert!(unknown.answer.to_lowercase().contains("captura"));
        assert!(unknown.sources.is_empty());
    }

    #[test]
    fn capture_resolves_due_date_from_text_or_keeps_none_when_unclear() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        create_capture(&db, "viaje el 15/3/2027").unwrap();
        create_capture(&db, "tengo dentista").unwrap();

        let captures = list_captures(&db).unwrap();
        assert_eq!(captures.len(), 2);
        let trip = captures
            .iter()
            .find(|c| c.text == "viaje el 15/3/2027")
            .unwrap();
        assert_eq!(trip.due_date.as_deref(), Some("2027-03-15"));
        assert_eq!(trip.kind, CaptureKind::Recordatorio, "a dated thing is a reminder");
        let unclear = captures
            .iter()
            .find(|c| c.text == "tengo dentista")
            .unwrap();
        assert_eq!(unclear.due_date, None);
    }

    #[test]
    fn due_returns_today_and_overdue_captures_and_rejects_bad_dates() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at, due_date) \
                 VALUES ('Recordatorio', 'Ayer', NULL, 1, '2027-03-09'), \
                        ('Recordatorio', 'Hoy', NULL, 2, '2027-03-10'), \
                        ('Recordatorio', 'Manana', NULL, 3, '2027-03-11'), \
                        ('Idea', 'Sin fecha', NULL, 4, NULL), \
                        ('Recordatorio', 'Atrasado', NULL, 5, '2027-02-01')",
                [],
            )
            .unwrap();
        }

        let due = due_captures(&db, "2027-03-10").unwrap();
        let texts: Vec<&str> = due.iter().map(|capture| capture.text.as_str()).collect();
        assert_eq!(texts, vec!["Atrasado", "Ayer", "Hoy"]);

        let none = due_captures(&db, "2027-01-01").unwrap();
        assert!(none.is_empty());

        assert!(due_captures(&db, "2027-03-32").is_err());
        assert!(due_captures(&db, "no-es-fecha").is_err());
    }

    #[test]
    fn calendar_rollup_merges_days_and_due_captures_per_month() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        let mut day = DayEntry::new("2027-03-10", vec!["Uno".into(), "Dos".into()]);
        day.toggle(0).unwrap();
        day.set_mood(8).unwrap();
        day.set_note("Bien");
        save_day(&db, &day).unwrap();

        let other = DayEntry::new("2027-04-10", vec!["Fuera".into()]);
        save_day(&db, &other).unwrap();

        {
            let conn = db.lock().unwrap();
            conn.execute(
                "INSERT INTO captures (kind, text, amount, created_at, due_date) \
                 VALUES ('Recordatorio', 'Dentista', NULL, 1, '2027-03-10'), \
                        ('Tarea', 'Pagar', NULL, 2, '2027-03-20'), \
                        ('Idea', 'Sin fecha', NULL, 3, NULL), \
                        ('Tarea', 'Otro mes', NULL, 4, '2027-04-01')",
                [],
            )
            .unwrap();
        }

        let calendar = calendar_for(&db, "2027-03").unwrap();
        assert_eq!(calendar.month, "2027-03");
        let dates: Vec<&str> = calendar.days.iter().map(|d| d.date.as_str()).collect();
        assert_eq!(dates, vec!["2027-03-10", "2027-03-20"]);

        let tenth = &calendar.days[0];
        assert_eq!(tenth.done_count, 1);
        assert_eq!(tenth.total, 2);
        assert!(tenth.closed);
        assert_eq!(tenth.mood, Some(8));
        assert_eq!(tenth.note.as_deref(), Some("Bien"));
        assert_eq!(tenth.due.len(), 1);
        assert_eq!(tenth.due[0].text, "Dentista");

        let twentieth = &calendar.days[1];
        assert_eq!(twentieth.done_count, 0);
        assert_eq!(twentieth.total, 0);
        assert!(!twentieth.closed);
        assert_eq!(twentieth.due.len(), 1);
        assert_eq!(twentieth.due[0].text, "Pagar");

        let empty = calendar_for(&db, "2020-01").unwrap();
        assert!(empty.days.is_empty());
        assert!(calendar_for(&db, "2027-13").is_err());
        assert!(calendar_for(&db, "2027-3").is_err());
    }

    #[test]
    fn tools_menu_serializes_with_json_schema_like_args() {
        let menu = serde_json::to_value(tool_specs()).unwrap();
        let items = menu.as_array().unwrap();
        assert_eq!(items.len(), 8);
        assert_eq!(items[0]["name"], "estado_del_dia");
        assert_eq!(items[0]["args"]["type"], "object");
        let buscar = items
            .iter()
            .find(|item| item["name"] == "buscar")
            .unwrap();
        assert_eq!(buscar["args"]["required"][0], "consulta");
        assert_eq!(buscar["args"]["properties"]["consulta"]["type"], "string");
        let nutricion = items
            .iter()
            .find(|item| item["name"] == "nutricion")
            .unwrap();
        assert!(nutricion["description"]
            .as_str()
            .unwrap()
            .to_lowercase()
            .contains("dataset"));
    }

    #[test]
    fn tool_call_reads_stored_data_and_rejects_bad_input_without_changes() {
        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        save_done_interview(&db);
        create_capture(&db, "Gasté 1500 en comida").unwrap();

        let no_datasets = Datasets::default();
        let day = execute_tool(&db, &no_datasets, "estado_del_dia", "{}").unwrap();
        assert!(day.answer.contains("0/3"), "{}", day.answer);
        assert!(day.answer.contains("30"), "{}", day.answer);
        assert!(day.answer.contains("Salud"), "{}", day.answer);

        let money = execute_tool(&db, &no_datasets, "gastos", "{}").unwrap();
        assert!(money.answer.contains("1500"), "{}", money.answer);

        let food = execute_tool(&db, &no_datasets, "nutricion", r#"{"alimento":"manzana"}"#).unwrap();
        assert!(food.answer.to_lowercase().contains("todavía no está instalado"));

        let before = list_captures(&db).unwrap().len();
        let bad = execute_tool(&db, &no_datasets, "capturas", r#"{"limite":0}"#).unwrap_err();
        assert_eq!(bad.code(), "out_of_range");
        assert_eq!(list_captures(&db).unwrap().len(), before);

        let bad_reg = execute_tool(&db, &no_datasets, "registrar_dia", r#"{"animo":11}"#).unwrap_err();
        assert_eq!(bad_reg.code(), "out_of_range");
        {
            let conn = db.lock().unwrap();
            let date = today_date(&conn);
            assert!(load_day(&conn, &date).unwrap().is_none());
        }

        let saved = execute_tool(&db, &no_datasets, "registrar_dia", r#"{"animo":8,"nota":"Bien"}"#).unwrap();
        assert!(saved.answer.contains("8/10"), "{}", saved.answer);
        assert!(saved.answer.contains("Bien"), "{}", saved.answer);
        {
            let conn = db.lock().unwrap();
            let date = today_date(&conn);
            let day = load_day(&conn, &date).unwrap().unwrap();
            assert_eq!(day.mood, Some(8));
            assert_eq!(day.note.as_deref(), Some("Bien"));
        }
    }

    fn temp_datasets_dir(label: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "atlas-server-{label}-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write_fixture_datasets(dir: &FsPath) {
        let nutrition = rusqlite::Connection::open(dir.join("nutrition.sqlite")).unwrap();
        nutrition
            .execute_batch(
                "CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE foods (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     fdc_id TEXT NOT NULL,
                     name TEXT NOT NULL,
                     kcal REAL NOT NULL,
                     protein REAL NOT NULL,
                     carbs REAL NOT NULL,
                     fat REAL NOT NULL
                 );
                 CREATE TABLE synonyms (
                     term TEXT NOT NULL,
                     target TEXT NOT NULL,
                     PRIMARY KEY (term, target)
                 );
                 INSERT INTO metadata VALUES ('dataset', 'nutrition');
                 INSERT INTO metadata VALUES ('source', 'USDA FoodData Central Foundation Foods');
                 INSERT INTO metadata VALUES ('license', 'Public domain (CC0 1.0)');
                 INSERT INTO foods (fdc_id, name, kcal, protein, carbs, fat) VALUES
                     ('100', 'Rice, white, long grain, unenriched, raw', 365.0, 7.1, 80.0, 0.66);
                 INSERT INTO synonyms (term, target) VALUES
                     ('arroz', 'rice white long grain');",
            )
            .unwrap();
        let exercise = rusqlite::Connection::open(dir.join("exercise.sqlite")).unwrap();
        exercise
            .execute_batch(
                "CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE exercises (
                     id INTEGER PRIMARY KEY AUTOINCREMENT,
                     source_id TEXT NOT NULL,
                     name TEXT NOT NULL,
                     category TEXT NOT NULL,
                     level TEXT NOT NULL,
                     equipment TEXT NOT NULL,
                     primary_muscles TEXT NOT NULL,
                     met REAL NOT NULL
                 );
                 CREATE TABLE synonyms (
                     term TEXT NOT NULL,
                     target TEXT NOT NULL,
                     PRIMARY KEY (term, target)
                 );
                 INSERT INTO metadata VALUES ('dataset', 'exercise');
                 INSERT INTO metadata VALUES ('source', 'free-exercise-db (yuhonas/free-exercise-db)');
                 INSERT INTO metadata VALUES ('license', 'Public domain (Unlicense)');
                 INSERT INTO exercises (source_id, name, category, level, equipment, primary_muscles, met) VALUES
                     ('Bodyweight_Squat', 'Bodyweight Squat', 'strength', 'beginner', 'body only', 'quadriceps', 5.0);
                 INSERT INTO synonyms (term, target) VALUES
                     ('sentadillas', 'bodyweight squat');",
            )
            .unwrap();
    }

    #[test]
    fn tools_use_packaged_datasets_and_report_status() {
        let dir = temp_datasets_dir("installed");
        write_fixture_datasets(&dir);
        let datasets = load_datasets(&dir);
        let statuses = datasets.statuses();
        assert_eq!(statuses.len(), 2);
        assert!(statuses[0].installed);
        assert_eq!(
            statuses[0].source.as_deref(),
            Some("USDA FoodData Central Foundation Foods")
        );
        assert!(statuses[1].installed);
        assert!(statuses[1]
            .source
            .as_deref()
            .unwrap()
            .contains("free-exercise-db"));

        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        let food = execute_tool(
            &db,
            &datasets,
            "nutricion",
            r#"{"alimento":"arroz","gramos":200}"#,
        )
        .unwrap();
        assert!(food.answer.contains("Rice, white, long grain"), "{}", food.answer);
        assert!(food.answer.contains("730"), "{}", food.answer);
        assert!(food.answer.contains("USDA FoodData Central"), "{}", food.answer);
        assert!(food.sources.iter().any(|s| s.kind == "dataset"));

        let exercise = execute_tool(
            &db,
            &datasets,
            "ejercicio",
            r#"{"actividad":"sentadillas","minutos":20}"#,
        )
        .unwrap();
        assert!(exercise.answer.contains("Bodyweight Squat"), "{}", exercise.answer);
        assert!(exercise.answer.contains("122.5"), "{}", exercise.answer);
        assert!(exercise.answer.contains("free-exercise-db"), "{}", exercise.answer);
        assert!(exercise.sources.iter().any(|s| s.kind == "dataset"));

        drop(datasets);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tools_fall_back_to_minimal_table_when_dataset_absent() {
        let dir = temp_datasets_dir("absent");
        let datasets = load_datasets(&dir);
        let statuses = datasets.statuses();
        assert_eq!(statuses.len(), 2);
        assert!(statuses.iter().all(|status| !status.installed));
        assert!(statuses.iter().all(|status| status.source.is_none()));

        let db: Db = Arc::new(Mutex::new(open_db(":memory:")));
        let food = execute_tool(
            &db,
            &datasets,
            "nutricion",
            r#"{"alimento":"manzana"}"#,
        )
        .unwrap();
        assert!(food.answer.contains("52"), "{}", food.answer);
        assert!(
            food.answer.to_lowercase().contains("todavía no está instalado")
                || food.answer.to_lowercase().contains("todavia no esta instalado"),
            "{}",
            food.answer
        );
        let exercise = execute_tool(
            &db,
            &datasets,
            "ejercicio",
            r#"{"actividad":"caminar","minutos":30}"#,
        )
        .unwrap();
        assert!(exercise.answer.contains("120"), "{}", exercise.answer);
        assert!(
            exercise.answer.to_lowercase().contains("todavía no está instalado")
                || exercise.answer.to_lowercase().contains("todavia no esta instalado"),
            "{}",
            exercise.answer
        );

        drop(datasets);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
