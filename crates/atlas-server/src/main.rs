//! atlas-server — HTTP shell around atlas-core with local SQLite persistence.
//!
//! Single user, single machine, no accounts and no paid services (S1).

use atlas_core::{classify, Area, Answer, CaptureKind, Interview, Plan, Profile, PromptKind};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
    Json, Router,
};
use serde::{Deserialize, Serialize};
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
         );",
    )
    .expect("cannot create the ATLAS tables");
    conn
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
        .route("/captures/{id}", delete(delete_capture));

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
