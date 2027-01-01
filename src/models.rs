use chrono::{Datelike, Duration, NaiveDate};
use serde::{Deserialize, Serialize};

pub const SECTIONS: [&str; 3] = ["warmup", "main", "finisher"];

pub fn is_valid_section(s: &str) -> bool {
    SECTIONS.contains(&s)
}

pub fn is_valid_exercise_type(s: &str) -> bool {
    matches!(s, "reps" | "time")
}

/// Returns the Monday (ISO week start) for any date.
pub fn week_start_for(date: NaiveDate) -> NaiveDate {
    let offset = date.weekday().num_days_from_monday() as i64;
    date - Duration::days(offset)
}

/// Returns 0=Monday .. 6=Sunday.
pub fn weekday_index(date: NaiveDate) -> i32 {
    date.weekday().num_days_from_monday() as i32
}

pub fn parse_date(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

pub fn section_order_sql(column: &str) -> String {
    format!(
        "CASE {column} WHEN 'warmup' THEN 0 WHEN 'main' THEN 1 WHEN 'finisher' THEN 2 ELSE 3 END"
    )
}

// -------------------------
// Core entities
// -------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Exercise {
    pub id: i64,
    pub name: String,
    pub exercise_type: String,
    pub muscle_group: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ExerciseInput {
    pub name: String,
    pub exercise_type: String,
    pub muscle_group: Option<String>,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TemplateItem {
    pub id: i64,
    pub template_id: i64,
    pub exercise_id: i64,
    pub exercise_name: String,
    pub exercise_type: String,
    pub muscle_group: Option<String>,
    pub section: String,
    pub target_sets: i32,
    pub target_value: i32,
    pub added_weight: f64,
    pub rest_seconds: i32,
    pub order_index: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkoutTemplate {
    pub id: i64,
    pub name: String,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
    pub items: Vec<TemplateItem>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct PlanItemInput {
    pub exercise_id: i64,
    pub section: String,
    pub target_sets: i32,
    pub target_value: i32,
    #[serde(default)]
    pub added_weight: f64,
    #[serde(default = "default_rest")]
    pub rest_seconds: i32,
    #[serde(default)]
    pub order_index: i32,
}

fn default_rest() -> i32 {
    60
}

#[derive(Debug, Clone, Deserialize)]
pub struct TemplateInput {
    pub name: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub items: Vec<PlanItemInput>,
}

// -------------------------
// Week plans (dated)
// -------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActualSetSummary {
    pub set_number: i32,
    pub value_done: i32,
    pub added_weight: f64,
    pub difficulty_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActualPerformance {
    pub session_id: i64,
    pub session_date: String,
    pub completed: bool,
    pub best_value: i32,
    pub total_value: i32,
    pub max_added_weight: f64,
    pub sets: Vec<ActualSetSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekPlanItem {
    pub id: i64,
    pub week_plan_day_id: i64,
    pub exercise_id: i64,
    pub exercise_name: String,
    pub exercise_type: String,
    pub muscle_group: Option<String>,
    pub exercise_notes: String,
    pub section: String,
    pub target_sets: i32,
    pub target_value: i32,
    pub added_weight: f64,
    pub rest_seconds: i32,
    pub order_index: i32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_actual: Option<ActualPerformance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekPlanDay {
    pub id: i64,
    pub week_plan_id: i64,
    pub day_of_week: i32,
    pub date: String,
    pub label: String,
    pub source_template_id: Option<i64>,
    pub items: Vec<WeekPlanItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WeekPlan {
    pub id: Option<i64>,
    pub week_start: String,
    pub notes: String,
    pub days: Vec<WeekPlanDay>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WeekPlanDayInput {
    pub day_of_week: i32,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub source_template_id: Option<i64>,
    #[serde(default)]
    pub items: Vec<PlanItemInput>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WeekPlanSaveInput {
    #[serde(default)]
    pub notes: String,
    pub days: Vec<WeekPlanDayInput>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct CopyWeekInput {
    #[serde(default)]
    pub source_week_start: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct ApplyTemplateInput {
    pub template_id: i64,
}

// -------------------------
// Sessions & sets
// -------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSet {
    pub id: i64,
    pub session_id: i64,
    pub session_exercise_id: Option<i64>,
    pub exercise_id: i64,
    pub exercise_name: String,
    pub exercise_type: String,
    pub section: String,
    pub set_number: i32,
    pub target_value: i32,
    pub target_added_weight: f64,
    pub target_rest_seconds: i32,
    pub value_done: i32,
    pub added_weight: f64,
    pub difficulty_note: String,
    pub rest_seconds: i32,
    pub completed: bool,
    pub logged_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionExercise {
    pub id: i64,
    pub session_id: i64,
    pub exercise_id: i64,
    pub exercise_name: String,
    pub exercise_type: String,
    pub section: String,
    pub target_sets: i32,
    pub target_value: i32,
    pub target_added_weight: f64,
    pub target_rest_seconds: i32,
    pub order_index: i32,
    #[serde(default)]
    pub sets: Vec<SessionSet>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_performance: Option<ActualPerformance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkoutSessionDetail {
    pub id: i64,
    pub session_date: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub completed: bool,
    pub title: String,
    pub week_plan_day_id: Option<i64>,
    pub source_template_id: Option<i64>,
    pub notes: String,
    pub exercises: Vec<SessionExercise>,
    pub extra_sets: Vec<SessionSet>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkoutSessionSummary {
    pub id: i64,
    pub session_date: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub duration_minutes: Option<i64>,
    pub completed: bool,
    pub title: String,
    pub notes: String,
    pub set_count: i64,
    pub exercise_names: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct StartSessionInput {
    #[serde(default)]
    pub session_date: Option<String>,
    #[serde(default)]
    pub template_id: Option<i64>,
    #[serde(default)]
    pub freestyle: bool,
    #[serde(default)]
    pub title: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct AddSessionExerciseInput {
    pub exercise_id: i64,
    pub section: String,
    #[serde(default = "default_target_sets")]
    pub target_sets: i32,
    #[serde(default = "default_target_value")]
    pub target_value: i32,
    #[serde(default)]
    pub target_added_weight: f64,
    #[serde(default = "default_rest")]
    pub target_rest_seconds: i32,
}

fn default_target_sets() -> i32 {
    3
}

fn default_target_value() -> i32 {
    10
}

#[derive(Debug, Clone, Deserialize)]
pub struct CreateSetInput {
    #[serde(default)]
    pub session_exercise_id: Option<i64>,
    pub exercise_id: i64,
    pub section: String,
    #[serde(default)]
    pub set_number: Option<i32>,
    #[serde(default)]
    pub target_value: Option<i32>,
    #[serde(default)]
    pub target_added_weight: Option<f64>,
    #[serde(default)]
    pub target_rest_seconds: Option<i32>,
    pub value_done: i32,
    #[serde(default)]
    pub added_weight: f64,
    #[serde(default)]
    pub difficulty_note: String,
    #[serde(default = "default_rest")]
    pub rest_seconds: i32,
    #[serde(default = "default_true")]
    pub completed: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateSetInput {
    #[serde(default)]
    pub value_done: Option<i32>,
    #[serde(default)]
    pub added_weight: Option<f64>,
    #[serde(default)]
    pub difficulty_note: Option<String>,
    #[serde(default)]
    pub rest_seconds: Option<i32>,
    #[serde(default)]
    pub completed: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct UpdateSessionInput {
    #[serde(default)]
    pub session_date: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub completed: Option<bool>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct FinishSessionInput {
    #[serde(default)]
    pub notes: String,
}

// -------------------------
// Bodyweight & Dashboard
// -------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BodyweightLog {
    pub id: i64,
    pub log_date: String,
    pub weight_kg: f64,
    pub notes: String,
    pub logged_at: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct BodyweightInput {
    pub log_date: String,
    pub weight_kg: f64,
    #[serde(default)]
    pub notes: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct TodayResponse {
    pub today: String,
    pub week_start: String,
    pub day_of_week: i32,
    pub streak: i32,
    pub total_completed_workouts: i64,
    pub completed_today: bool,
    pub active_session: Option<WorkoutSessionDetail>,
    pub planned_day: Option<WeekPlanDay>,
    pub week_days: Vec<WeekStripDay>,
    pub latest_bodyweight: Option<BodyweightLog>,
    pub bodyweight_diff: Option<f64>,
    pub recent_bodyweights: Vec<BodyweightLog>,
    pub unfinished_sessions: Vec<WorkoutSessionSummary>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeekStripDay {
    pub day_of_week: i32,
    pub date: String,
    pub label: String,
    pub is_today: bool,
    pub has_items: bool,
    pub completed: bool,
}

// -------------------------
// Progress
// -------------------------

#[derive(Debug, Clone, Serialize)]
pub struct ExerciseProgressPoint {
    pub session_id: i64,
    pub session_date: String,
    pub best_value: i32,
    pub total_value: i32,
    pub avg_value: f64,
    pub max_added_weight: f64,
    pub set_count: usize,
    pub sets_summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExerciseProgressResponse {
    pub exercise: Exercise,
    pub section: String,
    pub unit: String,
    pub all_time_pr: Option<i32>,
    pub max_added_weight_pr: Option<f64>,
    pub points: Vec<ExerciseProgressPoint>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WeeklySessionCount {
    pub week_start: String,
    pub completed_sessions: i64,
    pub total_sets: i64,
}

// -------------------------
// Export / Import JSON
// -------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportBundle {
    pub version: u32,
    pub exported_at: String,
    pub exercises: Vec<ExportExercise>,
    pub templates: Vec<ExportTemplate>,
    pub week_plans: Vec<ExportWeekPlan>,
    pub sessions: Vec<ExportSession>,
    pub bodyweight_logs: Vec<ExportBodyweight>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportExercise {
    pub name: String,
    pub exercise_type: String,
    pub muscle_group: Option<String>,
    pub notes: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportTemplateItem {
    pub exercise_name: String,
    pub section: String,
    pub target_sets: i32,
    pub target_value: i32,
    pub added_weight: f64,
    pub rest_seconds: i32,
    pub order_index: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportTemplate {
    pub name: String,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
    pub items: Vec<ExportTemplateItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportWeekPlanDay {
    pub day_of_week: i32,
    pub label: String,
    pub source_template_name: Option<String>,
    pub items: Vec<ExportTemplateItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportWeekPlan {
    pub week_start: String,
    pub notes: String,
    pub created_at: String,
    pub updated_at: String,
    pub days: Vec<ExportWeekPlanDay>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSessionExercise {
    pub exercise_name: String,
    pub exercise_type: String,
    pub section: String,
    pub target_sets: i32,
    pub target_value: i32,
    pub target_added_weight: f64,
    pub target_rest_seconds: i32,
    pub order_index: i32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSessionSet {
    pub exercise_name: String,
    pub exercise_type: String,
    pub section: String,
    pub set_number: i32,
    pub target_value: i32,
    pub target_added_weight: f64,
    pub target_rest_seconds: i32,
    pub value_done: i32,
    pub added_weight: f64,
    pub difficulty_note: String,
    pub rest_seconds: i32,
    pub completed: bool,
    pub logged_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportSession {
    pub session_date: String,
    pub started_at: String,
    pub ended_at: Option<String>,
    pub completed: bool,
    pub title: String,
    pub source_template_name: Option<String>,
    pub notes: String,
    pub exercises: Vec<ExportSessionExercise>,
    pub sets: Vec<ExportSessionSet>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportBodyweight {
    pub log_date: String,
    pub weight_kg: f64,
    pub notes: String,
    pub logged_at: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ImportCounts {
    pub exercises: usize,
    pub templates: usize,
    pub template_items: usize,
    pub week_plans: usize,
    pub week_plan_days: usize,
    pub week_plan_items: usize,
    pub sessions: usize,
    pub session_exercises: usize,
    pub session_sets: usize,
    pub bodyweight_logs: usize,
}
