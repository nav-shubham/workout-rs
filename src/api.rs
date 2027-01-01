use crate::config::APP_ID;
use crate::models::*;
use crate::queries::{self, AppError, today_date};
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, patch, post};
use axum::{Json, Router};
use rusqlite::Connection;
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::json;
use std::sync::{Arc, Mutex};

#[derive(RustEmbed)]
#[folder = "web/dist"]
struct FrontendAssets;

#[derive(Clone)]
pub struct AppState {
    pub db: Arc<Mutex<Connection>>,
    pub db_path: String,
    pub port: u16,
}

impl AppState {
    pub fn with_conn<T, F>(&self, f: F) -> Result<T, ApiError>
    where
        F: FnOnce(&Connection) -> Result<T, AppError>,
    {
        let conn = self.db.lock().map_err(|_| {
            ApiError(AppError::Internal(anyhow::anyhow!(
                "Database lock poisoned"
            )))
        })?;
        f(&conn).map_err(ApiError)
    }
}

pub struct ApiError(pub AppError);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, msg) = match self.0 {
            AppError::BadRequest(m) => (StatusCode::BAD_REQUEST, m),
            AppError::NotFound(m) => (StatusCode::NOT_FOUND, m),
            AppError::Conflict(m) => (StatusCode::CONFLICT, m),
            AppError::Internal(e) => (StatusCode::INTERNAL_SERVER_ERROR, format!("{e:#}")),
        };
        (status, Json(json!({ "error": msg }))).into_response()
    }
}

pub fn build_router(state: AppState) -> Router {
    let api = Router::new()
        .route("/health", get(health))
        .route("/today", get(get_today))
        // Exercises
        .route("/exercises", get(list_exercises).post(create_exercise))
        .route("/exercises/muscle-groups", get(list_muscle_groups))
        .route(
            "/exercises/{id}",
            get(get_exercise)
                .put(update_exercise)
                .delete(delete_exercise),
        )
        // Templates
        .route("/templates", get(list_templates).post(create_template))
        .route(
            "/templates/{id}",
            get(get_template)
                .put(update_template)
                .delete(delete_template),
        )
        // Dated Week Plans
        .route(
            "/week-plans/{week_start}",
            get(get_week_plan).put(save_week_plan),
        )
        .route(
            "/week-plans/{week_start}/copy-previous",
            post(copy_previous_week),
        )
        .route(
            "/week-plans/{week_start}/days/{day_of_week}/apply-template",
            post(apply_template_to_day),
        )
        // Sessions & sets
        .route("/sessions", get(list_sessions).post(start_session))
        .route(
            "/sessions/{id}",
            get(get_session)
                .patch(update_session)
                .delete(delete_session),
        )
        .route("/sessions/{id}/finish", post(finish_session))
        .route("/sessions/{id}/exercises", post(add_session_exercise))
        .route("/sessions/{id}/sets", post(create_set))
        .route(
            "/sessions/{id}/sets/{set_id}",
            patch(update_set).delete(delete_set),
        )
        // Bodyweight
        .route("/bodyweight", get(list_bodyweight).post(upsert_bodyweight))
        .route("/bodyweight/{id}", delete(delete_bodyweight))
        // Progress
        .route("/progress/exercise/{id}", get(get_exercise_progress))
        .route("/progress/weekly", get(get_weekly_progress))
        // Export / Import
        .route("/export", get(export_json))
        .route("/import", post(import_json));

    Router::new()
        .nest("/api", api)
        .fallback(static_or_spa)
        .with_state(state)
}

async fn health(State(state): State<AppState>) -> impl IntoResponse {
    Json(json!({
        "status": "ok",
        "app": APP_ID,
        "port": state.port,
        "db_path": state.db_path,
    }))
}

#[derive(Deserialize)]
struct TodayQuery {
    date: Option<String>,
}

async fn get_today(
    State(state): State<AppState>,
    Query(q): Query<TodayQuery>,
) -> Result<Json<TodayResponse>, ApiError> {
    let date = match q.date.as_deref() {
        Some(s) => parse_date(s)
            .ok_or_else(|| ApiError(AppError::BadRequest(format!("Invalid date '{s}'"))))?,
        None => today_date(),
    };
    let res = state.with_conn(|c| queries::get_today_overview(c, date))?;
    Ok(Json(res))
}

// --- Exercises ---

#[derive(Deserialize)]
struct ExerciseQuery {
    q: Option<String>,
    #[serde(rename = "type")]
    exercise_type: Option<String>,
    muscle_group: Option<String>,
}

async fn list_exercises(
    State(state): State<AppState>,
    Query(q): Query<ExerciseQuery>,
) -> Result<Json<Vec<Exercise>>, ApiError> {
    let res = state.with_conn(|c| {
        queries::list_exercises(
            c,
            q.q.as_deref(),
            q.exercise_type.as_deref(),
            q.muscle_group.as_deref(),
        )
    })?;
    Ok(Json(res))
}

async fn list_muscle_groups(State(state): State<AppState>) -> Result<Json<Vec<String>>, ApiError> {
    Ok(Json(state.with_conn(queries::list_muscle_groups)?))
}

async fn get_exercise(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Exercise>, ApiError> {
    Ok(Json(state.with_conn(|c| queries::get_exercise(c, id))?))
}

async fn create_exercise(
    State(state): State<AppState>,
    Json(input): Json<ExerciseInput>,
) -> Result<(StatusCode, Json<Exercise>), ApiError> {
    let ex = state.with_conn(|c| queries::create_exercise(c, &input))?;
    Ok((StatusCode::CREATED, Json(ex)))
}

async fn update_exercise(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<ExerciseInput>,
) -> Result<Json<Exercise>, ApiError> {
    let ex = state.with_conn(|c| queries::update_exercise(c, id, &input))?;
    Ok(Json(ex))
}

async fn delete_exercise(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    state.with_conn(|c| queries::delete_exercise(c, id))?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Templates ---

async fn list_templates(
    State(state): State<AppState>,
) -> Result<Json<Vec<WorkoutTemplate>>, ApiError> {
    Ok(Json(state.with_conn(queries::list_templates)?))
}

async fn get_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<WorkoutTemplate>, ApiError> {
    Ok(Json(state.with_conn(|c| queries::get_template(c, id))?))
}

async fn create_template(
    State(state): State<AppState>,
    Json(input): Json<TemplateInput>,
) -> Result<(StatusCode, Json<WorkoutTemplate>), ApiError> {
    let tpl = state.with_conn(|c| queries::create_template(c, &input))?;
    Ok((StatusCode::CREATED, Json(tpl)))
}

async fn update_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<TemplateInput>,
) -> Result<Json<WorkoutTemplate>, ApiError> {
    let tpl = state.with_conn(|c| queries::update_template(c, id, &input))?;
    Ok(Json(tpl))
}

async fn delete_template(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    state.with_conn(|c| queries::delete_template(c, id))?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Week plans ---

#[derive(Deserialize)]
struct WeekPlanQuery {
    #[serde(default = "default_true")]
    include_actuals: bool,
}

fn default_true() -> bool {
    true
}

async fn get_week_plan(
    State(state): State<AppState>,
    Path(week_start): Path<String>,
    Query(q): Query<WeekPlanQuery>,
) -> Result<Json<WeekPlan>, ApiError> {
    let date = parse_date(&week_start).ok_or_else(|| {
        ApiError(AppError::BadRequest(format!(
            "Invalid week_start '{week_start}'. Expected YYYY-MM-DD."
        )))
    })?;
    let wp = state.with_conn(|c| queries::get_week_plan(c, date, q.include_actuals))?;
    Ok(Json(wp))
}

async fn save_week_plan(
    State(state): State<AppState>,
    Path(week_start): Path<String>,
    Json(input): Json<WeekPlanSaveInput>,
) -> Result<Json<WeekPlan>, ApiError> {
    let date = parse_date(&week_start).ok_or_else(|| {
        ApiError(AppError::BadRequest(format!(
            "Invalid week_start '{week_start}'. Expected YYYY-MM-DD."
        )))
    })?;
    let wp = state.with_conn(|c| queries::save_week_plan(c, date, &input))?;
    Ok(Json(wp))
}

async fn copy_previous_week(
    State(state): State<AppState>,
    Path(week_start): Path<String>,
    Json(input): Json<CopyWeekInput>,
) -> Result<Json<WeekPlan>, ApiError> {
    let date = parse_date(&week_start).ok_or_else(|| {
        ApiError(AppError::BadRequest(format!(
            "Invalid week_start '{week_start}'. Expected YYYY-MM-DD."
        )))
    })?;
    let wp = state.with_conn(|c| queries::copy_previous_week(c, date, &input))?;
    Ok(Json(wp))
}

async fn apply_template_to_day(
    State(state): State<AppState>,
    Path((week_start, day_of_week)): Path<(String, i32)>,
    Json(input): Json<ApplyTemplateInput>,
) -> Result<Json<WeekPlan>, ApiError> {
    let date = parse_date(&week_start).ok_or_else(|| {
        ApiError(AppError::BadRequest(format!(
            "Invalid week_start '{week_start}'. Expected YYYY-MM-DD."
        )))
    })?;
    let wp = state
        .with_conn(|c| queries::apply_template_to_day(c, date, day_of_week, input.template_id))?;
    Ok(Json(wp))
}

// --- Sessions & Sets ---

#[derive(Deserialize)]
struct SessionsQuery {
    completed: Option<bool>,
}

async fn list_sessions(
    State(state): State<AppState>,
    Query(q): Query<SessionsQuery>,
) -> Result<Json<Vec<WorkoutSessionSummary>>, ApiError> {
    Ok(Json(
        state.with_conn(|c| queries::list_sessions(c, q.completed))?,
    ))
}

async fn start_session(
    State(state): State<AppState>,
    Json(input): Json<StartSessionInput>,
) -> Result<(StatusCode, Json<WorkoutSessionDetail>), ApiError> {
    let sess = state.with_conn(|c| queries::start_session(c, &input))?;
    Ok((StatusCode::CREATED, Json(sess)))
}

async fn get_session(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<WorkoutSessionDetail>, ApiError> {
    Ok(Json(
        state.with_conn(|c| queries::get_session_detail(c, id))?,
    ))
}

async fn update_session(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<UpdateSessionInput>,
) -> Result<Json<WorkoutSessionDetail>, ApiError> {
    let sess = state.with_conn(|c| queries::update_session(c, id, &input))?;
    Ok(Json(sess))
}

async fn finish_session(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<FinishSessionInput>,
) -> Result<Json<WorkoutSessionDetail>, ApiError> {
    let sess = state.with_conn(|c| queries::finish_session(c, id, &input))?;
    Ok(Json(sess))
}

async fn delete_session(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    state.with_conn(|c| queries::delete_session(c, id))?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_session_exercise(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<AddSessionExerciseInput>,
) -> Result<Json<WorkoutSessionDetail>, ApiError> {
    let sess = state.with_conn(|c| queries::add_exercise_to_session(c, id, &input))?;
    Ok(Json(sess))
}

async fn create_set(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(input): Json<CreateSetInput>,
) -> Result<(StatusCode, Json<SessionSet>), ApiError> {
    let st = state.with_conn(|c| queries::create_set(c, id, &input))?;
    Ok((StatusCode::CREATED, Json(st)))
}

async fn update_set(
    State(state): State<AppState>,
    Path((id, set_id)): Path<(i64, i64)>,
    Json(input): Json<UpdateSetInput>,
) -> Result<Json<SessionSet>, ApiError> {
    let st = state.with_conn(|c| queries::update_set(c, id, set_id, &input))?;
    Ok(Json(st))
}

async fn delete_set(
    State(state): State<AppState>,
    Path((id, set_id)): Path<(i64, i64)>,
) -> Result<StatusCode, ApiError> {
    state.with_conn(|c| queries::delete_set(c, id, set_id))?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Bodyweight ---

async fn list_bodyweight(
    State(state): State<AppState>,
) -> Result<Json<Vec<BodyweightLog>>, ApiError> {
    Ok(Json(state.with_conn(queries::list_bodyweight_logs)?))
}

async fn upsert_bodyweight(
    State(state): State<AppState>,
    Json(input): Json<BodyweightInput>,
) -> Result<Json<BodyweightLog>, ApiError> {
    Ok(Json(
        state.with_conn(|c| queries::upsert_bodyweight(c, &input))?,
    ))
}

async fn delete_bodyweight(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<StatusCode, ApiError> {
    state.with_conn(|c| queries::delete_bodyweight(c, id))?;
    Ok(StatusCode::NO_CONTENT)
}

// --- Progress ---

#[derive(Deserialize)]
struct ProgressQuery {
    #[serde(default = "default_section_main")]
    section: String,
}

fn default_section_main() -> String {
    "main".to_string()
}

async fn get_exercise_progress(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Query(q): Query<ProgressQuery>,
) -> Result<Json<ExerciseProgressResponse>, ApiError> {
    let res = state.with_conn(|c| queries::get_exercise_progress(c, id, &q.section))?;
    Ok(Json(res))
}

async fn get_weekly_progress(
    State(state): State<AppState>,
) -> Result<Json<Vec<WeeklySessionCount>>, ApiError> {
    Ok(Json(state.with_conn(queries::get_weekly_session_counts)?))
}

// --- Export / Import ---

async fn export_json(State(state): State<AppState>) -> Result<Response, ApiError> {
    let bundle = state.with_conn(queries::export_all_json)?;
    let filename = format!("workout-export-{}.json", today_date().format("%Y-%m-%d"));
    let body =
        serde_json::to_vec_pretty(&bundle).map_err(|e| ApiError(AppError::Internal(e.into())))?;
    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "application/json".to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        body,
    )
        .into_response())
}

async fn import_json(
    State(state): State<AppState>,
    Json(bundle): Json<ExportBundle>,
) -> Result<Json<ImportCounts>, ApiError> {
    let counts = state.with_conn(|c| queries::import_all_json(c, &bundle))?;
    Ok(Json(counts))
}

// --- Static files + SPA fallback ---

async fn static_or_spa(uri: Uri) -> Response {
    let raw_path = uri.path().trim_start_matches('/');
    if raw_path.starts_with("api/") || raw_path == "api" {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "API endpoint not found" })),
        )
            .into_response();
    }

    let path = if raw_path.is_empty() {
        "index.html"
    } else {
        raw_path
    };

    if let Some(asset) = FrontendAssets::get(path) {
        let mime = mime_guess::from_path(path).first_or_octet_stream();
        return (
            StatusCode::OK,
            [(header::CONTENT_TYPE, mime.as_ref().to_string())],
            asset.data.into_owned(),
        )
            .into_response();
    }

    // SPA fallback to index.html for client-side routes
    match FrontendAssets::get("index.html") {
        Some(index) => (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8".to_string())],
            index.data.into_owned(),
        )
            .into_response(),
        None => (
            StatusCode::NOT_FOUND,
            "Frontend build missing (expected web/dist/index.html)",
        )
            .into_response(),
    }
}
