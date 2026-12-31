//! atlas-server — HTTP shell around atlas-core with local SQLite persistence.
//!
//! Single user, single machine, no accounts and no paid services (S1).

use atlas_core::{
    classify, markdown::{render_area, render_captures, render_day},
    sanitize_query, streak, text_matches, Area, Answer, Capture, CaptureKind, DayEntry, DayError,
    DayItem, Interview, Plan, Profile, PromptKind,
};
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path as FsPath, PathBuf};
use std::sync::{Arc, Mutex};
use tower_http::services::{ServeDir, ServeFile};

type Db = Arc<Mutex<rusqlite::Connection>>;

#[derive(Clone)]
struct AppState {
    db: Db,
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

#[derive(Serialize)]
struct CaptureDto {
    id: i64,
    kind: CaptureKind,
    text: String,
    amount: Option<f64>,
    created_at: i64,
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
}

#[derive(Serialize)]
struct SearchHitDto {
    kind: &'static str,
    text: String,
    source: String,
    created_at: Option<i64>,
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

fn list_captures(db: &Db) -> Result<Vec<CaptureDto>, ApiError> {
    let conn = db.lock().unwrap();
    let mut stmt = conn
        .prepare(
            "SELECT id, kind, text, amount, created_at FROM captures \
             ORDER BY id DESC LIMIT 200",
        )
        .map_err(|e| ApiError(e.to_string()))?;
    let rows = stmt
        .query_map([], |row| {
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
            })
        })
        .map_err(|e| ApiError(e.to_string()))?;
    let mut out = Vec::new();
    for row in rows {
        out.push(row.map_err(|e| ApiError(e.to_string()))?);
    }
    Ok(out)
}

async fn get_captures(State(state): State<AppState>) -> Result<Json<Vec<CaptureDto>>, ApiError> {
    Ok(Json(list_captures(&state.db)?))
}

async fn post_capture(
    State(state): State<AppState>,
    Json(body): Json<NewCapture>,
) -> Result<Json<Vec<CaptureDto>>, ApiError> {
    let capture = classify(&body.text)?;
    {
        let conn = state.db.lock().unwrap();
        conn.execute(
            "INSERT INTO captures (kind, text, amount, created_at) \
             VALUES (?1, ?2, ?3, unixepoch())",
            rusqlite::params![
                capture.kind.label(),
                capture.text,
                capture.amount
            ],
        )
        .map_err(|e| ApiError(e.to_string()))?;
    }
    Ok(Json(list_captures(&state.db)?))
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
             created_at INTEGER NOT NULL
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
                });
            }
        }
    }

    Ok(hits)
}

async fn get_search(
    State(state): State<AppState>,
    Query(params): Query<SearchParams>,
) -> Result<Json<Vec<SearchHitDto>>, ApiError> {
    Ok(Json(search_all(&state.db, &params.q)?))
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
        .route("/today", get(get_today))
        .route("/today/toggle", post(post_toggle))
        .route("/today/mood", post(post_mood))
        .route("/today/note", post(post_note))
        .route("/search", get(get_search))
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

    if let Some(parent) = std::path::Path::new(&db_path).parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let state = AppState {
        db: Arc::new(Mutex::new(open_db(&db_path))),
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
}
