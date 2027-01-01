use crate::models::*;
use chrono::{Duration, Local, NaiveDate, NaiveDateTime};
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::{BTreeMap, HashMap, HashSet};

#[derive(Debug)]
pub enum AppError {
    BadRequest(String),
    NotFound(String),
    Conflict(String),
    Internal(anyhow::Error),
}

impl std::fmt::Display for AppError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AppError::BadRequest(m) => write!(f, "{m}"),
            AppError::NotFound(m) => write!(f, "{m}"),
            AppError::Conflict(m) => write!(f, "{m}"),
            AppError::Internal(e) => write!(f, "{e:#}"),
        }
    }
}

impl From<rusqlite::Error> for AppError {
    fn from(e: rusqlite::Error) -> Self {
        match &e {
            rusqlite::Error::SqliteFailure(err, _)
                if err.code == rusqlite::ErrorCode::ConstraintViolation =>
            {
                let msg = e.to_string();
                if msg.contains("UNIQUE") {
                    AppError::Conflict("A record with that unique value already exists.".into())
                } else if msg.contains("FOREIGN KEY") {
                    AppError::Conflict(
                        "Cannot complete operation because this record is referenced elsewhere."
                            .into(),
                    )
                } else {
                    AppError::BadRequest(msg)
                }
            }
            _ => AppError::Internal(e.into()),
        }
    }
}

impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        AppError::Internal(e)
    }
}

pub type AppResult<T> = std::result::Result<T, AppError>;

pub fn now_iso() -> String {
    Local::now().format("%Y-%m-%dT%H:%M:%S").to_string()
}

pub fn today_date() -> NaiveDate {
    Local::now().date_naive()
}

fn validate_section(section: &str) -> AppResult<()> {
    if !is_valid_section(section) {
        return Err(AppError::BadRequest(format!(
            "Invalid section '{section}'. Expected one of: warmup, main, finisher."
        )));
    }
    Ok(())
}

fn validate_exercise_type(ex_type: &str) -> AppResult<()> {
    if !is_valid_exercise_type(ex_type) {
        return Err(AppError::BadRequest(format!(
            "Invalid exercise type '{ex_type}'. Expected 'reps' or 'time'."
        )));
    }
    Ok(())
}

// =========================================================================
// Exercises
// =========================================================================

pub fn list_exercises(
    conn: &Connection,
    search: Option<&str>,
    exercise_type: Option<&str>,
    muscle_group: Option<&str>,
) -> AppResult<Vec<Exercise>> {
    let mut sql = String::from(
        "SELECT id, name, exercise_type, muscle_group, notes, created_at FROM exercises WHERE 1=1",
    );
    let mut args: Vec<String> = Vec::new();

    if let Some(q) = search.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND name LIKE ? COLLATE NOCASE");
        args.push(format!("%{q}%"));
    }
    if let Some(t) = exercise_type.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND exercise_type = ?");
        args.push(t.to_string());
    }
    if let Some(mg) = muscle_group.map(str::trim).filter(|s| !s.is_empty()) {
        sql.push_str(" AND muscle_group = ?");
        args.push(mg.to_string());
    }
    sql.push_str(" ORDER BY COALESCE(muscle_group, 'zzz'), name COLLATE NOCASE");

    let mut stmt = conn.prepare(&sql)?;
    let params_iter = rusqlite::params_from_iter(args.iter());
    let rows = stmt.query_map(params_iter, |r| {
        Ok(Exercise {
            id: r.get(0)?,
            name: r.get(1)?,
            exercise_type: r.get(2)?,
            muscle_group: r.get(3)?,
            notes: r.get(4)?,
            created_at: r.get(5)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn list_muscle_groups(conn: &Connection) -> AppResult<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT muscle_group FROM exercises
         WHERE muscle_group IS NOT NULL AND TRIM(muscle_group) != ''
         ORDER BY muscle_group COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn get_exercise(conn: &Connection, id: i64) -> AppResult<Exercise> {
    conn.query_row(
        "SELECT id, name, exercise_type, muscle_group, notes, created_at
         FROM exercises WHERE id = ?1",
        params![id],
        |r| {
            Ok(Exercise {
                id: r.get(0)?,
                name: r.get(1)?,
                exercise_type: r.get(2)?,
                muscle_group: r.get(3)?,
                notes: r.get(4)?,
                created_at: r.get(5)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("Exercise {id} not found")))
}

pub fn create_exercise(conn: &Connection, input: &ExerciseInput) -> AppResult<Exercise> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Exercise name is required.".into()));
    }
    validate_exercise_type(&input.exercise_type)?;

    let mg = input
        .muscle_group
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let now = now_iso();

    conn.execute(
        "INSERT INTO exercises (name, exercise_type, muscle_group, notes, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![name, input.exercise_type, mg, input.notes.trim(), now],
    )
    .map_err(|e| {
        if matches!(
            &e,
            rusqlite::Error::SqliteFailure(err, _)
                if err.code == rusqlite::ErrorCode::ConstraintViolation
        ) {
            AppError::Conflict(format!("An exercise named '{name}' already exists."))
        } else {
            AppError::from(e)
        }
    })?;
    let id = conn.last_insert_rowid();
    get_exercise(conn, id)
}

pub fn update_exercise(conn: &Connection, id: i64, input: &ExerciseInput) -> AppResult<Exercise> {
    let _existing = get_exercise(conn, id)?;
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Exercise name is required.".into()));
    }
    validate_exercise_type(&input.exercise_type)?;
    let mg = input
        .muscle_group
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    conn.execute(
        "UPDATE exercises SET name = ?1, exercise_type = ?2, muscle_group = ?3, notes = ?4
         WHERE id = ?5",
        params![name, input.exercise_type, mg, input.notes.trim(), id],
    )
    .map_err(|e| {
        if matches!(
            &e,
            rusqlite::Error::SqliteFailure(err, _)
                if err.code == rusqlite::ErrorCode::ConstraintViolation
        ) {
            AppError::Conflict(format!("Another exercise named '{name}' already exists."))
        } else {
            AppError::from(e)
        }
    })?;
    get_exercise(conn, id)
}

pub fn delete_exercise(conn: &Connection, id: i64) -> AppResult<()> {
    let _existing = get_exercise(conn, id)?;
    let tpl_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM template_items WHERE exercise_id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    let plan_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM week_plan_items WHERE exercise_id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    let set_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM session_sets WHERE exercise_id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    let sess_ex_count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM session_exercises WHERE exercise_id = ?1",
        params![id],
        |r| r.get(0),
    )?;
    if tpl_count > 0 || plan_count > 0 || set_count > 0 || sess_ex_count > 0 {
        return Err(AppError::Conflict(format!(
            "Cannot delete exercise: it is referenced by {tpl_count} template item(s), \
             {plan_count} week plan item(s), and {set_count} logged set(s)."
        )));
    }
    conn.execute("DELETE FROM exercises WHERE id = ?1", params![id])?;
    Ok(())
}

// =========================================================================
// Templates
// =========================================================================

pub fn list_templates(conn: &Connection) -> AppResult<Vec<WorkoutTemplate>> {
    let mut stmt = conn.prepare(
        "SELECT id, name, notes, created_at, updated_at
         FROM workout_templates ORDER BY name COLLATE NOCASE",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, String>(3)?,
            r.get::<_, String>(4)?,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let (id, name, notes, created_at, updated_at) = row?;
        let items = load_template_items(conn, id)?;
        out.push(WorkoutTemplate {
            id,
            name,
            notes,
            created_at,
            updated_at,
            items,
        });
    }
    Ok(out)
}

pub fn get_template(conn: &Connection, id: i64) -> AppResult<WorkoutTemplate> {
    let row = conn
        .query_row(
            "SELECT id, name, notes, created_at, updated_at FROM workout_templates WHERE id = ?1",
            params![id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, String>(3)?,
                    r.get::<_, String>(4)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Template {id} not found")))?;
    let items = load_template_items(conn, row.0)?;
    Ok(WorkoutTemplate {
        id: row.0,
        name: row.1,
        notes: row.2,
        created_at: row.3,
        updated_at: row.4,
        items,
    })
}

fn load_template_items(conn: &Connection, template_id: i64) -> AppResult<Vec<TemplateItem>> {
    let sql = format!(
        "SELECT ti.id, ti.template_id, ti.exercise_id, e.name, e.exercise_type, e.muscle_group,
                ti.section, ti.target_sets, ti.target_value, ti.added_weight, ti.rest_seconds, ti.order_index
         FROM template_items ti
         JOIN exercises e ON e.id = ti.exercise_id
         WHERE ti.template_id = ?1
         ORDER BY {}, ti.order_index, ti.id",
        section_order_sql("ti.section")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![template_id], |r| {
        Ok(TemplateItem {
            id: r.get(0)?,
            template_id: r.get(1)?,
            exercise_id: r.get(2)?,
            exercise_name: r.get(3)?,
            exercise_type: r.get(4)?,
            muscle_group: r.get(5)?,
            section: r.get(6)?,
            target_sets: r.get(7)?,
            target_value: r.get(8)?,
            added_weight: r.get(9)?,
            rest_seconds: r.get(10)?,
            order_index: r.get(11)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

fn validate_plan_items(items: &[PlanItemInput]) -> AppResult<()> {
    for item in items {
        validate_section(&item.section)?;
        if item.target_sets < 1 {
            return Err(AppError::BadRequest("target_sets must be >= 1.".into()));
        }
        if item.target_value < 1 {
            return Err(AppError::BadRequest("target_value must be >= 1.".into()));
        }
        if item.rest_seconds < 0 {
            return Err(AppError::BadRequest("rest_seconds must be >= 0.".into()));
        }
    }
    Ok(())
}

pub fn create_template(conn: &Connection, input: &TemplateInput) -> AppResult<WorkoutTemplate> {
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Template name is required.".into()));
    }
    validate_plan_items(&input.items)?;
    let now = now_iso();

    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "INSERT INTO workout_templates (name, notes, created_at, updated_at)
         VALUES (?1, ?2, ?3, ?4)",
        params![name, input.notes.trim(), now, now],
    )?;
    let tpl_id = tx.last_insert_rowid();
    insert_template_items(&tx, tpl_id, &input.items)?;
    tx.commit()?;
    get_template(conn, tpl_id)
}

pub fn update_template(
    conn: &Connection,
    id: i64,
    input: &TemplateInput,
) -> AppResult<WorkoutTemplate> {
    let _existing = get_template(conn, id)?;
    let name = input.name.trim();
    if name.is_empty() {
        return Err(AppError::BadRequest("Template name is required.".into()));
    }
    validate_plan_items(&input.items)?;
    let now = now_iso();

    let tx = conn.unchecked_transaction()?;
    tx.execute(
        "UPDATE workout_templates SET name = ?1, notes = ?2, updated_at = ?3 WHERE id = ?4",
        params![name, input.notes.trim(), now, id],
    )?;
    tx.execute(
        "DELETE FROM template_items WHERE template_id = ?1",
        params![id],
    )?;
    insert_template_items(&tx, id, &input.items)?;
    tx.commit()?;
    get_template(conn, id)
}

fn insert_template_items(
    tx: &rusqlite::Transaction<'_>,
    template_id: i64,
    items: &[PlanItemInput],
) -> AppResult<()> {
    let mut section_counters: HashMap<&str, i32> = HashMap::new();
    for item in items {
        let order = section_counters.entry(item.section.as_str()).or_insert(0);
        tx.execute(
            "INSERT INTO template_items
                (template_id, exercise_id, section, target_sets, target_value, added_weight, rest_seconds, order_index)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                template_id,
                item.exercise_id,
                item.section,
                item.target_sets,
                item.target_value,
                item.added_weight,
                item.rest_seconds,
                *order,
            ],
        )?;
        *order += 1;
    }
    Ok(())
}

pub fn delete_template(conn: &Connection, id: i64) -> AppResult<()> {
    let rows = conn.execute("DELETE FROM workout_templates WHERE id = ?1", params![id])?;
    if rows == 0 {
        return Err(AppError::NotFound(format!("Template {id} not found")));
    }
    Ok(())
}

// =========================================================================
// Last performance / actuals lookup
// =========================================================================

pub fn get_last_performance(
    conn: &Connection,
    exercise_id: i64,
    section: Option<&str>,
    exclude_session_id: Option<i64>,
    before_date: Option<&str>,
    completed_only: bool,
) -> AppResult<Option<ActualPerformance>> {
    // First try matching the requested section; if none found, fall back to any section.
    if let Some(sec) = section
        && let Some(perf) = query_last_perf_inner(
            conn,
            exercise_id,
            Some(sec),
            exclude_session_id,
            before_date,
            completed_only,
        )?
    {
        return Ok(Some(perf));
    }
    query_last_perf_inner(
        conn,
        exercise_id,
        None,
        exclude_session_id,
        before_date,
        completed_only,
    )
}

fn query_last_perf_inner(
    conn: &Connection,
    exercise_id: i64,
    section: Option<&str>,
    exclude_session_id: Option<i64>,
    before_date: Option<&str>,
    completed_only: bool,
) -> AppResult<Option<ActualPerformance>> {
    let mut sql = String::from(
        "SELECT ws.id, ws.session_date, ws.completed
         FROM session_sets ss
         JOIN workout_sessions ws ON ws.id = ss.session_id
         WHERE ss.exercise_id = ?1 AND ss.completed = 1",
    );
    let mut bind_idx = 2;
    let mut owned_vals: Vec<rusqlite::types::Value> = vec![exercise_id.into()];

    if completed_only {
        sql.push_str(" AND ws.completed = 1");
    }
    if let Some(sec) = section {
        sql.push_str(&format!(" AND ss.section = ?{bind_idx}"));
        owned_vals.push(sec.to_string().into());
        bind_idx += 1;
    }
    if let Some(ex_sess) = exclude_session_id {
        sql.push_str(&format!(" AND ws.id != ?{bind_idx}"));
        owned_vals.push(ex_sess.into());
        bind_idx += 1;
    }
    if let Some(bdate) = before_date {
        sql.push_str(&format!(" AND ws.session_date < ?{bind_idx}"));
        owned_vals.push(bdate.to_string().into());
    }
    sql.push_str(" ORDER BY ws.session_date DESC, ws.id DESC LIMIT 1");

    let target: Option<(i64, String, i64)> = conn
        .query_row(&sql, rusqlite::params_from_iter(owned_vals), |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;

    let Some((session_id, session_date, completed_int)) = target else {
        return Ok(None);
    };

    let sets = if let Some(sec) = section {
        let mut stmt = conn.prepare(
            "SELECT set_number, value_done, added_weight, difficulty_note
             FROM session_sets
             WHERE session_id = ?1 AND exercise_id = ?2 AND section = ?3 AND completed = 1
             ORDER BY set_number, id",
        )?;
        let rows = stmt.query_map(params![session_id, exercise_id, sec], |r| {
            Ok(ActualSetSummary {
                set_number: r.get(0)?,
                value_done: r.get(1)?,
                added_weight: r.get(2)?,
                difficulty_note: r.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    } else {
        let mut stmt = conn.prepare(
            "SELECT set_number, value_done, added_weight, difficulty_note
             FROM session_sets
             WHERE session_id = ?1 AND exercise_id = ?2 AND completed = 1
             ORDER BY set_number, id",
        )?;
        let rows = stmt.query_map(params![session_id, exercise_id], |r| {
            Ok(ActualSetSummary {
                set_number: r.get(0)?,
                value_done: r.get(1)?,
                added_weight: r.get(2)?,
                difficulty_note: r.get(3)?,
            })
        })?;
        rows.collect::<Result<Vec<_>, _>>()?
    };

    if sets.is_empty() {
        return Ok(None);
    }

    let best_value = sets.iter().map(|s| s.value_done).max().unwrap_or(0);
    let total_value = sets.iter().map(|s| s.value_done).sum();
    let max_added_weight = sets
        .iter()
        .map(|s| s.added_weight)
        .fold(0.0_f64, |a, b| a.max(b));

    Ok(Some(ActualPerformance {
        session_id,
        session_date,
        completed: completed_int != 0,
        best_value,
        total_value,
        max_added_weight,
        sets,
    }))
}

/// Returns actual sets for an exercise performed inside a specific week `[week_start, week_start + 6]`.
fn get_week_actual_for_exercise(
    conn: &Connection,
    week_start: NaiveDate,
    exercise_id: i64,
    section: &str,
) -> AppResult<Option<ActualPerformance>> {
    let week_end = week_start + Duration::days(6);
    let start_s = week_start.format("%Y-%m-%d").to_string();
    let end_s = week_end.format("%Y-%m-%d").to_string();

    let target: Option<(i64, String, i64)> = conn
        .query_row(
            "SELECT ws.id, ws.session_date, ws.completed
             FROM session_sets ss
             JOIN workout_sessions ws ON ws.id = ss.session_id
             WHERE ss.exercise_id = ?1 AND ss.section = ?2 AND ss.completed = 1
               AND ws.session_date BETWEEN ?3 AND ?4
             ORDER BY ws.completed DESC, ws.session_date DESC, ws.id DESC LIMIT 1",
            params![exercise_id, section, start_s, end_s],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .optional()?;

    let Some((session_id, session_date, completed_int)) = target else {
        return Ok(None);
    };

    let mut stmt = conn.prepare(
        "SELECT set_number, value_done, added_weight, difficulty_note
         FROM session_sets
         WHERE session_id = ?1 AND exercise_id = ?2 AND section = ?3 AND completed = 1
         ORDER BY set_number, id",
    )?;
    let sets: Vec<ActualSetSummary> = stmt
        .query_map(params![session_id, exercise_id, section], |r| {
            Ok(ActualSetSummary {
                set_number: r.get(0)?,
                value_done: r.get(1)?,
                added_weight: r.get(2)?,
                difficulty_note: r.get(3)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    if sets.is_empty() {
        return Ok(None);
    }

    Ok(Some(ActualPerformance {
        session_id,
        session_date,
        completed: completed_int != 0,
        best_value: sets.iter().map(|s| s.value_done).max().unwrap_or(0),
        total_value: sets.iter().map(|s| s.value_done).sum(),
        max_added_weight: sets
            .iter()
            .map(|s| s.added_weight)
            .fold(0.0_f64, |a, b| a.max(b)),
        sets,
    }))
}

// =========================================================================
// Week Plans (dated)
// =========================================================================

pub fn get_week_plan(
    conn: &Connection,
    week_start: NaiveDate,
    include_actuals: bool,
) -> AppResult<WeekPlan> {
    let ws_monday = week_start_for(week_start);
    let ws_str = ws_monday.format("%Y-%m-%d").to_string();

    let plan_row: Option<(i64, String)> = conn
        .query_row(
            "SELECT id, notes FROM week_plans WHERE week_start = ?1",
            params![ws_str],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?;

    let mut days = Vec::with_capacity(7);
    if let Some((plan_id, notes)) = plan_row {
        let mut day_map: HashMap<i32, WeekPlanDay> = HashMap::new();
        {
            let mut stmt = conn.prepare(
                "SELECT id, day_of_week, label, source_template_id
                 FROM week_plan_days WHERE week_plan_id = ?1 ORDER BY day_of_week",
            )?;
            let rows = stmt.query_map(params![plan_id], |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, i32>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<i64>>(3)?,
                ))
            })?;
            for row in rows {
                let (day_id, dow, label, src_tpl) = row?;
                let date_str = (ws_monday + Duration::days(dow as i64))
                    .format("%Y-%m-%d")
                    .to_string();
                let items = load_week_plan_items(conn, day_id, include_actuals, ws_monday)?;
                day_map.insert(
                    dow,
                    WeekPlanDay {
                        id: day_id,
                        week_plan_id: plan_id,
                        day_of_week: dow,
                        date: date_str,
                        label,
                        source_template_id: src_tpl,
                        items,
                    },
                );
            }
        }
        for dow in 0..7 {
            if let Some(d) = day_map.remove(&dow) {
                days.push(d);
            } else {
                let date_str = (ws_monday + Duration::days(dow as i64))
                    .format("%Y-%m-%d")
                    .to_string();
                days.push(WeekPlanDay {
                    id: 0,
                    week_plan_id: plan_id,
                    day_of_week: dow,
                    date: date_str,
                    label: String::new(),
                    source_template_id: None,
                    items: Vec::new(),
                });
            }
        }
        Ok(WeekPlan {
            id: Some(plan_id),
            week_start: ws_str,
            notes,
            days,
        })
    } else {
        for dow in 0..7 {
            let date_str = (ws_monday + Duration::days(dow as i64))
                .format("%Y-%m-%d")
                .to_string();
            days.push(WeekPlanDay {
                id: 0,
                week_plan_id: 0,
                day_of_week: dow,
                date: date_str,
                label: String::new(),
                source_template_id: None,
                items: Vec::new(),
            });
        }
        Ok(WeekPlan {
            id: None,
            week_start: ws_str,
            notes: String::new(),
            days,
        })
    }
}

fn load_week_plan_items(
    conn: &Connection,
    day_id: i64,
    include_actuals: bool,
    week_start: NaiveDate,
) -> AppResult<Vec<WeekPlanItem>> {
    let sql = format!(
        "SELECT wpi.id, wpi.week_plan_day_id, wpi.exercise_id, e.name, e.exercise_type,
                e.muscle_group, e.notes, wpi.section, wpi.target_sets, wpi.target_value,
                wpi.added_weight, wpi.rest_seconds, wpi.order_index
         FROM week_plan_items wpi
         JOIN exercises e ON e.id = wpi.exercise_id
         WHERE wpi.week_plan_day_id = ?1
         ORDER BY {}, wpi.order_index, wpi.id",
        section_order_sql("wpi.section")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map(params![day_id], |r| {
        Ok(WeekPlanItem {
            id: r.get(0)?,
            week_plan_day_id: r.get(1)?,
            exercise_id: r.get(2)?,
            exercise_name: r.get(3)?,
            exercise_type: r.get(4)?,
            muscle_group: r.get(5)?,
            exercise_notes: r.get(6)?,
            section: r.get(7)?,
            target_sets: r.get(8)?,
            target_value: r.get(9)?,
            added_weight: r.get(10)?,
            rest_seconds: r.get(11)?,
            order_index: r.get(12)?,
            last_actual: None,
        })
    })?;

    let mut items = rows.collect::<Result<Vec<_>, _>>()?;
    if include_actuals {
        for item in &mut items {
            // Show actual logged sets from this week first, or most recent completed session before this week.
            let actual =
                get_week_actual_for_exercise(conn, week_start, item.exercise_id, &item.section)?;
            item.last_actual = match actual {
                Some(a) => Some(a),
                None => get_last_performance(
                    conn,
                    item.exercise_id,
                    Some(&item.section),
                    None,
                    None,
                    true,
                )?,
            };
        }
    }
    Ok(items)
}

pub fn save_week_plan(
    conn: &Connection,
    week_start: NaiveDate,
    input: &WeekPlanSaveInput,
) -> AppResult<WeekPlan> {
    let ws_monday = week_start_for(week_start);
    let ws_str = ws_monday.format("%Y-%m-%d").to_string();
    let now = now_iso();

    for day in &input.days {
        if !(0..=6).contains(&day.day_of_week) {
            return Err(AppError::BadRequest(format!(
                "Invalid day_of_week {}. Expected 0..=6.",
                day.day_of_week
            )));
        }
        validate_plan_items(&day.items)?;
    }

    let tx = conn.unchecked_transaction()?;
    let existing_id: Option<i64> = tx
        .query_row(
            "SELECT id FROM week_plans WHERE week_start = ?1",
            params![ws_str],
            |r| r.get(0),
        )
        .optional()?;

    let plan_id = if let Some(id) = existing_id {
        tx.execute(
            "UPDATE week_plans SET notes = ?1, updated_at = ?2 WHERE id = ?3",
            params![input.notes.trim(), now, id],
        )?;
        id
    } else {
        tx.execute(
            "INSERT INTO week_plans (week_start, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![ws_str, input.notes.trim(), now, now],
        )?;
        tx.last_insert_rowid()
    };

    for day in &input.days {
        let day_id = upsert_week_plan_day(
            &tx,
            plan_id,
            day.day_of_week,
            day.label.trim(),
            day.source_template_id,
        )?;
        tx.execute(
            "DELETE FROM week_plan_items WHERE week_plan_day_id = ?1",
            params![day_id],
        )?;
        insert_week_plan_items(&tx, day_id, &day.items)?;
    }
    tx.commit()?;
    get_week_plan(conn, ws_monday, true)
}

fn upsert_week_plan_day(
    tx: &rusqlite::Transaction<'_>,
    plan_id: i64,
    day_of_week: i32,
    label: &str,
    source_template_id: Option<i64>,
) -> AppResult<i64> {
    let existing: Option<i64> = tx
        .query_row(
            "SELECT id FROM week_plan_days WHERE week_plan_id = ?1 AND day_of_week = ?2",
            params![plan_id, day_of_week],
            |r| r.get(0),
        )
        .optional()?;
    if let Some(id) = existing {
        tx.execute(
            "UPDATE week_plan_days SET label = ?1, source_template_id = ?2 WHERE id = ?3",
            params![label, source_template_id, id],
        )?;
        Ok(id)
    } else {
        tx.execute(
            "INSERT INTO week_plan_days (week_plan_id, day_of_week, label, source_template_id)
             VALUES (?1, ?2, ?3, ?4)",
            params![plan_id, day_of_week, label, source_template_id],
        )?;
        Ok(tx.last_insert_rowid())
    }
}

fn insert_week_plan_items(
    tx: &rusqlite::Transaction<'_>,
    day_id: i64,
    items: &[PlanItemInput],
) -> AppResult<()> {
    let mut section_counters: HashMap<&str, i32> = HashMap::new();
    for item in items {
        let order = section_counters.entry(item.section.as_str()).or_insert(0);
        tx.execute(
            "INSERT INTO week_plan_items
                (week_plan_day_id, exercise_id, section, target_sets, target_value, added_weight, rest_seconds, order_index)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            params![
                day_id,
                item.exercise_id,
                item.section,
                item.target_sets,
                item.target_value,
                item.added_weight,
                item.rest_seconds,
                *order,
            ],
        )?;
        *order += 1;
    }
    Ok(())
}

/// Copy a source week (defaults to previous week `target - 7 days`, or most recent prior week
/// if that exact week is empty) into `target_week_start`.
pub fn copy_previous_week(
    conn: &Connection,
    target_week_start: NaiveDate,
    input: &CopyWeekInput,
) -> AppResult<WeekPlan> {
    let target_monday = week_start_for(target_week_start);
    let source_monday = if let Some(ref s) = input.source_week_start {
        week_start_for(
            parse_date(s)
                .ok_or_else(|| AppError::BadRequest(format!("Invalid source week date: {s}")))?,
        )
    } else {
        let prev = target_monday - Duration::days(7);
        let prev_str = prev.format("%Y-%m-%d").to_string();
        let has_prev: bool = conn.query_row(
            "SELECT EXISTS(SELECT 1 FROM week_plans WHERE week_start = ?1)",
            params![prev_str],
            |r| r.get(0),
        )?;
        if has_prev {
            prev
        } else {
            let target_str = target_monday.format("%Y-%m-%d").to_string();
            let fallback: Option<String> = conn
                .query_row(
                    "SELECT week_start FROM week_plans WHERE week_start < ?1 ORDER BY week_start DESC LIMIT 1",
                    params![target_str],
                    |r| r.get(0),
                )
                .optional()?;
            match fallback.and_then(|d| parse_date(&d)) {
                Some(d) => d,
                None => {
                    return Err(AppError::NotFound(
                        "No previous week plan found to copy from.".into(),
                    ));
                }
            }
        }
    };

    let target_existing = get_week_plan(conn, target_monday, false)?;
    if target_existing.id.is_some()
        && target_existing.days.iter().any(|d| !d.items.is_empty())
        && !input.overwrite
    {
        return Err(AppError::Conflict(format!(
            "Week {} already has planned items. Pass overwrite=true to replace it.",
            target_monday.format("%Y-%m-%d")
        )));
    }

    let source_plan = get_week_plan(conn, source_monday, false)?;
    if source_plan.id.is_none() {
        return Err(AppError::NotFound(format!(
            "No week plan found for {}.",
            source_monday.format("%Y-%m-%d")
        )));
    }

    let save_input = WeekPlanSaveInput {
        notes: source_plan.notes,
        days: source_plan
            .days
            .into_iter()
            .map(|d| WeekPlanDayInput {
                day_of_week: d.day_of_week,
                label: d.label,
                source_template_id: d.source_template_id,
                items: d
                    .items
                    .into_iter()
                    .map(|it| PlanItemInput {
                        exercise_id: it.exercise_id,
                        section: it.section,
                        target_sets: it.target_sets,
                        target_value: it.target_value,
                        added_weight: it.added_weight,
                        rest_seconds: it.rest_seconds,
                        order_index: it.order_index,
                    })
                    .collect(),
            })
            .collect(),
    };

    save_week_plan(conn, target_monday, &save_input)
}

pub fn apply_template_to_day(
    conn: &Connection,
    week_start: NaiveDate,
    day_of_week: i32,
    template_id: i64,
) -> AppResult<WeekPlan> {
    if !(0..=6).contains(&day_of_week) {
        return Err(AppError::BadRequest(
            "day_of_week must be between 0 and 6.".into(),
        ));
    }
    let template = get_template(conn, template_id)?;
    let ws_monday = week_start_for(week_start);
    let ws_str = ws_monday.format("%Y-%m-%d").to_string();
    let now = now_iso();

    let tx = conn.unchecked_transaction()?;
    let plan_id: i64 = match tx
        .query_row(
            "SELECT id FROM week_plans WHERE week_start = ?1",
            params![ws_str],
            |r| r.get(0),
        )
        .optional()?
    {
        Some(id) => {
            tx.execute(
                "UPDATE week_plans SET updated_at = ?1 WHERE id = ?2",
                params![now, id],
            )?;
            id
        }
        None => {
            tx.execute(
                "INSERT INTO week_plans (week_start, notes, created_at, updated_at)
                 VALUES (?1, '', ?2, ?3)",
                params![ws_str, now, now],
            )?;
            tx.last_insert_rowid()
        }
    };

    let day_id =
        upsert_week_plan_day(&tx, plan_id, day_of_week, &template.name, Some(template.id))?;
    tx.execute(
        "DELETE FROM week_plan_items WHERE week_plan_day_id = ?1",
        params![day_id],
    )?;
    let items: Vec<PlanItemInput> = template
        .items
        .into_iter()
        .map(|it| PlanItemInput {
            exercise_id: it.exercise_id,
            section: it.section,
            target_sets: it.target_sets,
            target_value: it.target_value,
            added_weight: it.added_weight,
            rest_seconds: it.rest_seconds,
            order_index: it.order_index,
        })
        .collect();
    insert_week_plan_items(&tx, day_id, &items)?;
    tx.commit()?;
    get_week_plan(conn, ws_monday, true)
}

// =========================================================================
// Sessions & sets (with frozen target snapshots)
// =========================================================================

pub fn start_session(
    conn: &Connection,
    input: &StartSessionInput,
) -> AppResult<WorkoutSessionDetail> {
    let sess_date = match input.session_date.as_deref() {
        Some(s) => parse_date(s)
            .ok_or_else(|| AppError::BadRequest(format!("Invalid session_date: {s}")))?,
        None => today_date(),
    };
    let date_str = sess_date.format("%Y-%m-%d").to_string();
    let started_at = now_iso();

    let tx = conn.unchecked_transaction()?;
    let (title, week_plan_day_id, source_template_id, snapshot_items) = if input.freestyle {
        (
            input
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("Freestyle Session")
                .to_string(),
            None,
            None,
            Vec::new(),
        )
    } else if let Some(tpl_id) = input.template_id {
        let tpl = get_template_in_tx(&tx, tpl_id)?;
        let items = tpl
            .items
            .into_iter()
            .map(|it| SnapshotItem {
                exercise_id: it.exercise_id,
                exercise_name: it.exercise_name,
                exercise_type: it.exercise_type,
                section: it.section,
                target_sets: it.target_sets,
                target_value: it.target_value,
                target_added_weight: it.added_weight,
                target_rest_seconds: it.rest_seconds,
                order_index: it.order_index,
            })
            .collect();
        (
            input
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(&tpl.name)
                .to_string(),
            None,
            Some(tpl_id),
            items,
        )
    } else {
        // Default: look up today's week plan day
        let ws_monday = week_start_for(sess_date).format("%Y-%m-%d").to_string();
        let dow = weekday_index(sess_date);
        let day_row: Option<(i64, String, Option<i64>)> = tx
            .query_row(
                "SELECT wpd.id, wpd.label, wpd.source_template_id
                 FROM week_plan_days wpd
                 JOIN week_plans wp ON wp.id = wpd.week_plan_id
                 WHERE wp.week_start = ?1 AND wpd.day_of_week = ?2",
                params![ws_monday, dow],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;

        if let Some((day_id, label, src_tpl)) = day_row {
            let sql = format!(
                "SELECT wpi.exercise_id, e.name, e.exercise_type, wpi.section,
                        wpi.target_sets, wpi.target_value, wpi.added_weight, wpi.rest_seconds, wpi.order_index
                 FROM week_plan_items wpi
                 JOIN exercises e ON e.id = wpi.exercise_id
                 WHERE wpi.week_plan_day_id = ?1
                 ORDER BY {}, wpi.order_index, wpi.id",
                section_order_sql("wpi.section")
            );
            let mut stmt = tx.prepare(&sql)?;
            let items: Vec<SnapshotItem> = stmt
                .query_map(params![day_id], |r| {
                    Ok(SnapshotItem {
                        exercise_id: r.get(0)?,
                        exercise_name: r.get(1)?,
                        exercise_type: r.get(2)?,
                        section: r.get(3)?,
                        target_sets: r.get(4)?,
                        target_value: r.get(5)?,
                        target_added_weight: r.get(6)?,
                        target_rest_seconds: r.get(7)?,
                        order_index: r.get(8)?,
                    })
                })?
                .collect::<Result<Vec<_>, _>>()?;
            let session_title = input
                .title
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(if label.is_empty() { "Workout" } else { &label })
                .to_string();
            (session_title, Some(day_id), src_tpl, items)
        } else {
            (
                input
                    .title
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .unwrap_or("Freestyle Session")
                    .to_string(),
                None,
                None,
                Vec::new(),
            )
        }
    };

    tx.execute(
        "INSERT INTO workout_sessions
            (session_date, started_at, ended_at, completed, title, week_plan_day_id, source_template_id, notes)
         VALUES (?1, ?2, NULL, 0, ?3, ?4, ?5, '')",
        params![date_str, started_at, title, week_plan_day_id, source_template_id],
    )?;
    let session_id = tx.last_insert_rowid();

    for it in snapshot_items {
        tx.execute(
            "INSERT INTO session_exercises
                (session_id, exercise_id, exercise_name, exercise_type, section,
                 target_sets, target_value, target_added_weight, target_rest_seconds, order_index)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                session_id,
                it.exercise_id,
                it.exercise_name,
                it.exercise_type,
                it.section,
                it.target_sets,
                it.target_value,
                it.target_added_weight,
                it.target_rest_seconds,
                it.order_index,
            ],
        )?;
    }

    tx.commit()?;
    get_session_detail(conn, session_id)
}

struct SnapshotItem {
    exercise_id: i64,
    exercise_name: String,
    exercise_type: String,
    section: String,
    target_sets: i32,
    target_value: i32,
    target_added_weight: f64,
    target_rest_seconds: i32,
    order_index: i32,
}

fn get_template_in_tx(tx: &rusqlite::Transaction<'_>, id: i64) -> AppResult<WorkoutTemplate> {
    get_template(tx, id)
}

pub fn get_session_detail(conn: &Connection, session_id: i64) -> AppResult<WorkoutSessionDetail> {
    let row = conn
        .query_row(
            "SELECT id, session_date, started_at, ended_at, completed, title,
                    week_plan_day_id, source_template_id, notes
             FROM workout_sessions WHERE id = ?1",
            params![session_id],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, i64>(4)? != 0,
                    r.get::<_, String>(5)?,
                    r.get::<_, Option<i64>>(6)?,
                    r.get::<_, Option<i64>>(7)?,
                    r.get::<_, String>(8)?,
                ))
            },
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Session {session_id} not found")))?;

    let ex_sql = format!(
        "SELECT id, session_id, exercise_id, exercise_name, exercise_type, section,
                target_sets, target_value, target_added_weight, target_rest_seconds, order_index
         FROM session_exercises
         WHERE session_id = ?1
         ORDER BY {}, order_index, id",
        section_order_sql("section")
    );
    let mut ex_stmt = conn.prepare(&ex_sql)?;
    let mut exercises: Vec<SessionExercise> = ex_stmt
        .query_map(params![session_id], |r| {
            Ok(SessionExercise {
                id: r.get(0)?,
                session_id: r.get(1)?,
                exercise_id: r.get(2)?,
                exercise_name: r.get(3)?,
                exercise_type: r.get(4)?,
                section: r.get(5)?,
                target_sets: r.get(6)?,
                target_value: r.get(7)?,
                target_added_weight: r.get(8)?,
                target_rest_seconds: r.get(9)?,
                order_index: r.get(10)?,
                sets: Vec::new(),
                last_performance: None,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut set_stmt = conn.prepare(
        "SELECT id, session_id, session_exercise_id, exercise_id, exercise_name, exercise_type,
                section, set_number, target_value, target_added_weight, target_rest_seconds,
                value_done, added_weight, difficulty_note, rest_seconds, completed, logged_at
         FROM session_sets
         WHERE session_id = ?1
         ORDER BY set_number, id",
    )?;
    let all_sets: Vec<SessionSet> = set_stmt
        .query_map(params![session_id], |r| {
            Ok(SessionSet {
                id: r.get(0)?,
                session_id: r.get(1)?,
                session_exercise_id: r.get(2)?,
                exercise_id: r.get(3)?,
                exercise_name: r.get(4)?,
                exercise_type: r.get(5)?,
                section: r.get(6)?,
                set_number: r.get(7)?,
                target_value: r.get(8)?,
                target_added_weight: r.get(9)?,
                target_rest_seconds: r.get(10)?,
                value_done: r.get(11)?,
                added_weight: r.get(12)?,
                difficulty_note: r.get(13)?,
                rest_seconds: r.get(14)?,
                completed: r.get::<_, i64>(15)? != 0,
                logged_at: r.get(16)?,
            })
        })?
        .collect::<Result<Vec<_>, _>>()?;

    let mut ex_index_by_id: HashMap<i64, usize> = HashMap::new();
    let mut ex_index_by_key: HashMap<(i64, String), usize> = HashMap::new();
    for (idx, ex) in exercises.iter().enumerate() {
        ex_index_by_id.insert(ex.id, idx);
        ex_index_by_key.insert((ex.exercise_id, ex.section.clone()), idx);
    }

    let mut extra_sets = Vec::new();
    for st in all_sets {
        if let Some(se_id) = st.session_exercise_id
            && let Some(&idx) = ex_index_by_id.get(&se_id)
        {
            exercises[idx].sets.push(st);
        } else if let Some(&idx) = ex_index_by_key.get(&(st.exercise_id, st.section.clone())) {
            exercises[idx].sets.push(st);
        } else {
            extra_sets.push(st);
        }
    }

    for ex in &mut exercises {
        ex.last_performance = get_last_performance(
            conn,
            ex.exercise_id,
            Some(&ex.section),
            Some(session_id),
            None,
            true,
        )?;
    }

    Ok(WorkoutSessionDetail {
        id: row.0,
        session_date: row.1,
        started_at: row.2,
        ended_at: row.3,
        completed: row.4,
        title: row.5,
        week_plan_day_id: row.6,
        source_template_id: row.7,
        notes: row.8,
        exercises,
        extra_sets,
    })
}

pub fn add_exercise_to_session(
    conn: &Connection,
    session_id: i64,
    input: &AddSessionExerciseInput,
) -> AppResult<WorkoutSessionDetail> {
    validate_section(&input.section)?;
    let _exists: i64 = conn
        .query_row(
            "SELECT id FROM workout_sessions WHERE id = ?1",
            params![session_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Session {session_id} not found")))?;

    let ex = get_exercise(conn, input.exercise_id)?;
    let next_order: i32 = conn.query_row(
        "SELECT COALESCE(MAX(order_index) + 1, 0) FROM session_exercises
         WHERE session_id = ?1 AND section = ?2",
        params![session_id, input.section],
        |r| r.get(0),
    )?;

    conn.execute(
        "INSERT INTO session_exercises
            (session_id, exercise_id, exercise_name, exercise_type, section,
             target_sets, target_value, target_added_weight, target_rest_seconds, order_index)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            session_id,
            ex.id,
            ex.name,
            ex.exercise_type,
            input.section,
            input.target_sets.max(1),
            input.target_value.max(1),
            input.target_added_weight,
            input.target_rest_seconds.max(0),
            next_order,
        ],
    )?;
    get_session_detail(conn, session_id)
}

pub fn create_set(
    conn: &Connection,
    session_id: i64,
    input: &CreateSetInput,
) -> AppResult<SessionSet> {
    validate_section(&input.section)?;
    if input.value_done < 0 {
        return Err(AppError::BadRequest("value_done must be >= 0.".into()));
    }
    let _exists: i64 = conn
        .query_row(
            "SELECT id FROM workout_sessions WHERE id = ?1",
            params![session_id],
            |r| r.get(0),
        )
        .optional()?
        .ok_or_else(|| AppError::NotFound(format!("Session {session_id} not found")))?;

    // Resolve snapshot targets from session_exercises if linked or matching
    let se_row: Option<(i64, String, String, i32, f64, i32)> = if let Some(se_id) =
        input.session_exercise_id
    {
        conn.query_row(
                "SELECT id, exercise_name, exercise_type, target_value, target_added_weight, target_rest_seconds
                 FROM session_exercises WHERE id = ?1 AND session_id = ?2",
                params![se_id, session_id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?
    } else {
        conn.query_row(
                "SELECT id, exercise_name, exercise_type, target_value, target_added_weight, target_rest_seconds
                 FROM session_exercises
                 WHERE session_id = ?1 AND exercise_id = ?2 AND section = ?3
                 LIMIT 1",
                params![session_id, input.exercise_id, input.section],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()?
    };

    let (se_id, ex_name, ex_type, target_val, target_wt, target_rest) = match se_row {
        Some((id, name, etype, tv, tw, tr)) => (
            Some(id),
            name,
            etype,
            input.target_value.unwrap_or(tv),
            input.target_added_weight.unwrap_or(tw),
            input.target_rest_seconds.unwrap_or(tr),
        ),
        None => {
            let ex = get_exercise(conn, input.exercise_id)?;
            (
                None,
                ex.name,
                ex.exercise_type,
                input.target_value.unwrap_or(0),
                input.target_added_weight.unwrap_or(0.0),
                input.target_rest_seconds.unwrap_or(input.rest_seconds),
            )
        }
    };

    let set_number = match input.set_number {
        Some(n) if n >= 1 => n,
        _ => conn.query_row(
            "SELECT COALESCE(MAX(set_number) + 1, 1) FROM session_sets
             WHERE session_id = ?1 AND exercise_id = ?2 AND section = ?3",
            params![session_id, input.exercise_id, input.section],
            |r| r.get(0),
        )?,
    };

    let now = now_iso();
    conn.execute(
        "INSERT INTO session_sets
            (session_id, session_exercise_id, exercise_id, exercise_name, exercise_type,
             section, set_number, target_value, target_added_weight, target_rest_seconds,
             value_done, added_weight, difficulty_note, rest_seconds, completed, logged_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
        params![
            session_id,
            se_id,
            input.exercise_id,
            ex_name,
            ex_type,
            input.section,
            set_number,
            target_val,
            target_wt,
            target_rest,
            input.value_done,
            input.added_weight,
            input.difficulty_note.trim(),
            input.rest_seconds.max(0),
            if input.completed { 1 } else { 0 },
            now,
        ],
    )?;
    let set_id = conn.last_insert_rowid();
    get_set(conn, session_id, set_id)
}

fn get_set(conn: &Connection, session_id: i64, set_id: i64) -> AppResult<SessionSet> {
    conn.query_row(
        "SELECT id, session_id, session_exercise_id, exercise_id, exercise_name, exercise_type,
                section, set_number, target_value, target_added_weight, target_rest_seconds,
                value_done, added_weight, difficulty_note, rest_seconds, completed, logged_at
         FROM session_sets WHERE id = ?1 AND session_id = ?2",
        params![set_id, session_id],
        |r| {
            Ok(SessionSet {
                id: r.get(0)?,
                session_id: r.get(1)?,
                session_exercise_id: r.get(2)?,
                exercise_id: r.get(3)?,
                exercise_name: r.get(4)?,
                exercise_type: r.get(5)?,
                section: r.get(6)?,
                set_number: r.get(7)?,
                target_value: r.get(8)?,
                target_added_weight: r.get(9)?,
                target_rest_seconds: r.get(10)?,
                value_done: r.get(11)?,
                added_weight: r.get(12)?,
                difficulty_note: r.get(13)?,
                rest_seconds: r.get(14)?,
                completed: r.get::<_, i64>(15)? != 0,
                logged_at: r.get(16)?,
            })
        },
    )
    .optional()?
    .ok_or_else(|| AppError::NotFound(format!("Set {set_id} not found in session {session_id}")))
}

pub fn update_set(
    conn: &Connection,
    session_id: i64,
    set_id: i64,
    input: &UpdateSetInput,
) -> AppResult<SessionSet> {
    let existing = get_set(conn, session_id, set_id)?;
    let value_done = input.value_done.unwrap_or(existing.value_done);
    if value_done < 0 {
        return Err(AppError::BadRequest("value_done must be >= 0.".into()));
    }
    let added_weight = input.added_weight.unwrap_or(existing.added_weight);
    let difficulty_note = input
        .difficulty_note
        .as_deref()
        .map(str::trim)
        .unwrap_or(&existing.difficulty_note)
        .to_string();
    let rest_seconds = input.rest_seconds.unwrap_or(existing.rest_seconds).max(0);
    let completed = input.completed.unwrap_or(existing.completed);

    conn.execute(
        "UPDATE session_sets
         SET value_done = ?1, added_weight = ?2, difficulty_note = ?3,
             rest_seconds = ?4, completed = ?5
         WHERE id = ?6 AND session_id = ?7",
        params![
            value_done,
            added_weight,
            difficulty_note,
            rest_seconds,
            if completed { 1 } else { 0 },
            set_id,
            session_id,
        ],
    )?;
    get_set(conn, session_id, set_id)
}

pub fn delete_set(conn: &Connection, session_id: i64, set_id: i64) -> AppResult<()> {
    let rows = conn.execute(
        "DELETE FROM session_sets WHERE id = ?1 AND session_id = ?2",
        params![set_id, session_id],
    )?;
    if rows == 0 {
        return Err(AppError::NotFound(format!(
            "Set {set_id} not found in session {session_id}"
        )));
    }
    Ok(())
}

pub fn finish_session(
    conn: &Connection,
    session_id: i64,
    input: &FinishSessionInput,
) -> AppResult<WorkoutSessionDetail> {
    let _existing = get_session_detail(conn, session_id)?;
    let now = now_iso();
    conn.execute(
        "UPDATE workout_sessions SET completed = 1, ended_at = COALESCE(ended_at, ?1), notes = ?2
         WHERE id = ?3",
        params![now, input.notes.trim(), session_id],
    )?;
    get_session_detail(conn, session_id)
}

pub fn update_session(
    conn: &Connection,
    session_id: i64,
    input: &UpdateSessionInput,
) -> AppResult<WorkoutSessionDetail> {
    let existing = get_session_detail(conn, session_id)?;
    let session_date = match input.session_date.as_deref() {
        Some(s) => {
            parse_date(s).ok_or_else(|| AppError::BadRequest(format!("Invalid date: {s}")))?;
            s.to_string()
        }
        None => existing.session_date,
    };
    let title = input
        .title
        .as_deref()
        .map(str::trim)
        .unwrap_or(&existing.title)
        .to_string();
    let notes = input
        .notes
        .as_deref()
        .map(str::trim)
        .unwrap_or(&existing.notes)
        .to_string();
    let completed = input.completed.unwrap_or(existing.completed);
    let ended_at = if completed && existing.ended_at.is_none() {
        Some(now_iso())
    } else if !completed {
        None
    } else {
        existing.ended_at
    };

    conn.execute(
        "UPDATE workout_sessions
         SET session_date = ?1, title = ?2, notes = ?3, completed = ?4, ended_at = ?5
         WHERE id = ?6",
        params![
            session_date,
            title,
            notes,
            if completed { 1 } else { 0 },
            ended_at,
            session_id,
        ],
    )?;
    get_session_detail(conn, session_id)
}

pub fn delete_session(conn: &Connection, session_id: i64) -> AppResult<()> {
    let rows = conn.execute(
        "DELETE FROM workout_sessions WHERE id = ?1",
        params![session_id],
    )?;
    if rows == 0 {
        return Err(AppError::NotFound(format!(
            "Session {session_id} not found"
        )));
    }
    Ok(())
}

pub fn list_sessions(
    conn: &Connection,
    completed_only: Option<bool>,
) -> AppResult<Vec<WorkoutSessionSummary>> {
    let mut sql = String::from(
        "SELECT id, session_date, started_at, ended_at, completed, title, notes
         FROM workout_sessions",
    );
    if let Some(c) = completed_only {
        sql.push_str(if c {
            " WHERE completed = 1"
        } else {
            " WHERE completed = 0"
        });
    }
    sql.push_str(" ORDER BY session_date DESC, started_at DESC, id DESC");

    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, String>(2)?,
            r.get::<_, Option<String>>(3)?,
            r.get::<_, i64>(4)? != 0,
            r.get::<_, String>(5)?,
            r.get::<_, String>(6)?,
        ))
    })?;

    let mut out = Vec::new();
    for row in rows {
        let (id, session_date, started_at, ended_at, completed, title, notes) = row?;
        let duration_minutes = ended_at.as_deref().and_then(|e| {
            let s_dt = parse_timestamp(&started_at)?;
            let e_dt = parse_timestamp(e)?;
            Some(((e_dt - s_dt).num_seconds() / 60).max(0))
        });

        let set_count: i64 = conn.query_row(
            "SELECT COUNT(*) FROM session_sets WHERE session_id = ?1",
            params![id],
            |r| r.get(0),
        )?;

        let mut name_stmt = conn.prepare(
            "SELECT exercise_name FROM (
                SELECT exercise_name, id FROM session_exercises WHERE session_id = ?1
                UNION ALL
                SELECT exercise_name, id + 1000000 FROM session_sets WHERE session_id = ?1
             ) GROUP BY exercise_name ORDER BY MIN(id)",
        )?;
        let exercise_names: Vec<String> = name_stmt
            .query_map(params![id], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;

        out.push(WorkoutSessionSummary {
            id,
            session_date,
            started_at,
            ended_at,
            duration_minutes,
            completed,
            title,
            notes,
            set_count,
            exercise_names,
        });
    }
    Ok(out)
}

fn parse_timestamp(s: &str) -> Option<NaiveDateTime> {
    NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S")
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S"))
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S%.f"))
        .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S%.f"))
        .ok()
}

// =========================================================================
// Bodyweight
// =========================================================================

pub fn list_bodyweight_logs(conn: &Connection) -> AppResult<Vec<BodyweightLog>> {
    let mut stmt = conn.prepare(
        "SELECT id, log_date, weight_kg, notes, logged_at
         FROM bodyweight_logs ORDER BY log_date DESC, id DESC",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok(BodyweightLog {
            id: r.get(0)?,
            log_date: r.get(1)?,
            weight_kg: r.get(2)?,
            notes: r.get(3)?,
            logged_at: r.get(4)?,
        })
    })?;
    Ok(rows.collect::<Result<Vec<_>, _>>()?)
}

pub fn upsert_bodyweight(conn: &Connection, input: &BodyweightInput) -> AppResult<BodyweightLog> {
    if parse_date(&input.log_date).is_none() {
        return Err(AppError::BadRequest(format!(
            "Invalid log_date '{}'. Expected YYYY-MM-DD.",
            input.log_date
        )));
    }
    if input.weight_kg <= 0.0 || !input.weight_kg.is_finite() {
        return Err(AppError::BadRequest("weight_kg must be positive.".into()));
    }
    let now = now_iso();
    conn.execute(
        "INSERT INTO bodyweight_logs (log_date, weight_kg, notes, logged_at)
         VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(log_date) DO UPDATE SET
            weight_kg = excluded.weight_kg,
            notes = excluded.notes,
            logged_at = excluded.logged_at",
        params![input.log_date, input.weight_kg, input.notes.trim(), now],
    )?;
    conn.query_row(
        "SELECT id, log_date, weight_kg, notes, logged_at
         FROM bodyweight_logs WHERE log_date = ?1",
        params![input.log_date],
        |r| {
            Ok(BodyweightLog {
                id: r.get(0)?,
                log_date: r.get(1)?,
                weight_kg: r.get(2)?,
                notes: r.get(3)?,
                logged_at: r.get(4)?,
            })
        },
    )
    .map_err(AppError::from)
}

pub fn delete_bodyweight(conn: &Connection, id: i64) -> AppResult<()> {
    let rows = conn.execute("DELETE FROM bodyweight_logs WHERE id = ?1", params![id])?;
    if rows == 0 {
        return Err(AppError::NotFound(format!("Bodyweight log {id} not found")));
    }
    Ok(())
}

// =========================================================================
// Dashboard / Today
// =========================================================================

pub fn calculate_streak(conn: &Connection, today: NaiveDate) -> AppResult<i32> {
    let mut stmt = conn.prepare(
        "SELECT DISTINCT session_date FROM workout_sessions
         WHERE completed = 1 ORDER BY session_date DESC",
    )?;
    let dates: HashSet<NaiveDate> = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .filter_map(|r| r.ok())
        .filter_map(|s| parse_date(&s))
        .collect();

    if dates.is_empty() {
        return Ok(0);
    }

    let mut check = today;
    if !dates.contains(&check) {
        check -= Duration::days(1);
        if !dates.contains(&check) {
            return Ok(0);
        }
    }

    let mut streak = 0;
    while dates.contains(&check) {
        streak += 1;
        check -= Duration::days(1);
    }
    Ok(streak)
}

pub fn get_today_overview(conn: &Connection, today: NaiveDate) -> AppResult<TodayResponse> {
    let today_str = today.format("%Y-%m-%d").to_string();
    let ws = week_start_for(today);
    let dow = weekday_index(today);

    let week_plan = get_week_plan(conn, ws, true)?;
    let planned_day = week_plan
        .days
        .iter()
        .find(|d| d.day_of_week == dow)
        .cloned();

    let completed_dates_in_week: HashSet<String> = {
        let end_str = (ws + Duration::days(6)).format("%Y-%m-%d").to_string();
        let ws_str = ws.format("%Y-%m-%d").to_string();
        let mut stmt = conn.prepare(
            "SELECT DISTINCT session_date FROM workout_sessions
             WHERE completed = 1 AND session_date BETWEEN ?1 AND ?2",
        )?;
        stmt.query_map(params![ws_str, end_str], |r| r.get::<_, String>(0))?
            .collect::<Result<HashSet<_>, _>>()?
    };

    let week_days: Vec<WeekStripDay> = week_plan
        .days
        .iter()
        .map(|d| WeekStripDay {
            day_of_week: d.day_of_week,
            date: d.date.clone(),
            label: d.label.clone(),
            is_today: d.day_of_week == dow,
            has_items: !d.items.is_empty(),
            completed: completed_dates_in_week.contains(&d.date),
        })
        .collect();

    let active_id: Option<i64> = conn
        .query_row(
            "SELECT id FROM workout_sessions
             WHERE completed = 0 AND session_date = ?1
             ORDER BY started_at DESC, id DESC LIMIT 1",
            params![today_str],
            |r| r.get(0),
        )
        .optional()?;
    let active_session = match active_id {
        Some(id) => Some(get_session_detail(conn, id)?),
        None => None,
    };

    let completed_today = completed_dates_in_week.contains(&today_str);
    let streak = calculate_streak(conn, today)?;
    let total_completed_workouts: i64 = conn.query_row(
        "SELECT COUNT(*) FROM workout_sessions WHERE completed = 1",
        [],
        |r| r.get(0),
    )?;

    let bw_desc = list_bodyweight_logs(conn)?;
    let latest_bodyweight = bw_desc.first().cloned();
    let bodyweight_diff = if bw_desc.len() >= 2 {
        Some(((bw_desc[0].weight_kg - bw_desc[1].weight_kg) * 10.0).round() / 10.0)
    } else {
        None
    };
    let mut recent_bodyweights: Vec<BodyweightLog> = bw_desc.into_iter().take(14).collect();
    recent_bodyweights.reverse();

    let unfinished_sessions = list_sessions(conn, Some(false))?;

    Ok(TodayResponse {
        today: today_str,
        week_start: ws.format("%Y-%m-%d").to_string(),
        day_of_week: dow,
        streak,
        total_completed_workouts,
        completed_today,
        active_session,
        planned_day,
        week_days,
        latest_bodyweight,
        bodyweight_diff,
        recent_bodyweights,
        unfinished_sessions,
    })
}

// =========================================================================
// Progress
// =========================================================================

pub fn get_exercise_progress(
    conn: &Connection,
    exercise_id: i64,
    section: &str,
) -> AppResult<ExerciseProgressResponse> {
    let exercise = get_exercise(conn, exercise_id)?;
    let sec_filter = match section {
        "warmup" | "main" | "finisher" => Some(section),
        "all" | "" => None,
        _ => {
            return Err(AppError::BadRequest(format!(
                "Invalid section filter '{section}'. Expected all, warmup, main, or finisher."
            )));
        }
    };

    let sql = if sec_filter.is_some() {
        "SELECT ws.id, ws.session_date, ss.set_number, ss.value_done, ss.added_weight, ss.difficulty_note
         FROM session_sets ss
         JOIN workout_sessions ws ON ws.id = ss.session_id
         WHERE ss.exercise_id = ?1 AND ws.completed = 1 AND ss.completed = 1 AND ss.section = ?2
         ORDER BY ws.session_date ASC, ws.id ASC, ss.set_number ASC, ss.id ASC"
    } else {
        "SELECT ws.id, ws.session_date, ss.set_number, ss.value_done, ss.added_weight, ss.difficulty_note
         FROM session_sets ss
         JOIN workout_sessions ws ON ws.id = ss.session_id
         WHERE ss.exercise_id = ?1 AND ws.completed = 1 AND ss.completed = 1
         ORDER BY ws.session_date ASC, ws.id ASC, ss.set_number ASC, ss.id ASC"
    };

    let mut stmt = conn.prepare(sql)?;
    type RowTuple = (i64, String, i32, i32, f64, String);
    let rows: Vec<RowTuple> = if let Some(sec) = sec_filter {
        stmt.query_map(params![exercise_id, sec], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
    } else {
        stmt.query_map(params![exercise_id], |r| {
            Ok((
                r.get(0)?,
                r.get(1)?,
                r.get(2)?,
                r.get(3)?,
                r.get(4)?,
                r.get(5)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
    };

    type ProgressSetTuple = (i32, i32, f64, String);
    let mut grouped: BTreeMap<(String, i64), Vec<ProgressSetTuple>> = BTreeMap::new();
    for (sess_id, sess_date, set_no, val, wt, note) in rows {
        grouped
            .entry((sess_date, sess_id))
            .or_default()
            .push((set_no, val, wt, note));
    }

    let mut points = Vec::new();
    let mut all_time_pr: Option<i32> = None;
    let mut max_added_weight_pr: Option<f64> = None;

    for ((session_date, session_id), sets) in grouped {
        let best_value = sets.iter().map(|s| s.1).max().unwrap_or(0);
        let total_value: i32 = sets.iter().map(|s| s.1).sum();
        let avg_value = ((total_value as f64 / sets.len() as f64) * 10.0).round() / 10.0;
        let max_added_weight = sets.iter().map(|s| s.2).fold(0.0_f64, |a, b| a.max(b));
        let sets_summary = sets
            .iter()
            .map(|(no, val, wt, note)| {
                let mut parts = Vec::new();
                if *wt > 0.0 {
                    parts.push(format!("+{wt}kg"));
                }
                if !note.is_empty() {
                    parts.push(note.clone());
                }
                if parts.is_empty() {
                    format!("#{no}: {val}")
                } else {
                    format!("#{no}: {val} ({})", parts.join(", "))
                }
            })
            .collect::<Vec<_>>()
            .join("; ");

        all_time_pr = Some(all_time_pr.map_or(best_value, |p| p.max(best_value)));
        max_added_weight_pr =
            Some(max_added_weight_pr.map_or(max_added_weight, |p| p.max(max_added_weight)));

        points.push(ExerciseProgressPoint {
            session_id,
            session_date,
            best_value,
            total_value,
            avg_value,
            max_added_weight,
            set_count: sets.len(),
            sets_summary,
        });
    }

    let unit = if exercise.exercise_type == "time" {
        "seconds".to_string()
    } else {
        "reps".to_string()
    };

    Ok(ExerciseProgressResponse {
        exercise,
        section: sec_filter.unwrap_or("all").to_string(),
        unit,
        all_time_pr,
        max_added_weight_pr,
        points,
    })
}

pub fn get_weekly_session_counts(conn: &Connection) -> AppResult<Vec<WeeklySessionCount>> {
    let mut stmt = conn.prepare(
        "SELECT ws.session_date,
                (SELECT COUNT(*) FROM session_sets ss WHERE ss.session_id = ws.id AND ss.completed = 1)
         FROM workout_sessions ws
         WHERE ws.completed = 1
         ORDER BY ws.session_date ASC",
    )?;
    let rows: Vec<(String, i64)> = stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<Result<Vec<_>, _>>()?;

    let mut by_week: BTreeMap<String, (i64, i64)> = BTreeMap::new();
    for (date_str, sets) in rows {
        if let Some(d) = parse_date(&date_str) {
            let ws = week_start_for(d).format("%Y-%m-%d").to_string();
            let entry = by_week.entry(ws).or_insert((0, 0));
            entry.0 += 1;
            entry.1 += sets;
        }
    }

    Ok(by_week
        .into_iter()
        .map(
            |(week_start, (completed_sessions, total_sets))| WeeklySessionCount {
                week_start,
                completed_sessions,
                total_sets,
            },
        )
        .collect())
}

// =========================================================================
// JSON Export / Import
// =========================================================================

pub fn export_all_json(conn: &Connection) -> AppResult<ExportBundle> {
    let exercises = list_exercises(conn, None, None, None)?
        .into_iter()
        .map(|e| ExportExercise {
            name: e.name,
            exercise_type: e.exercise_type,
            muscle_group: e.muscle_group,
            notes: e.notes,
            created_at: e.created_at,
        })
        .collect();

    let all_tpls = list_templates(conn)?;
    let tpl_name_by_id: HashMap<i64, String> =
        all_tpls.iter().map(|t| (t.id, t.name.clone())).collect();
    let templates = all_tpls
        .into_iter()
        .map(|t| ExportTemplate {
            name: t.name,
            notes: t.notes,
            created_at: t.created_at,
            updated_at: t.updated_at,
            items: t
                .items
                .into_iter()
                .map(|i| ExportTemplateItem {
                    exercise_name: i.exercise_name,
                    section: i.section,
                    target_sets: i.target_sets,
                    target_value: i.target_value,
                    added_weight: i.added_weight,
                    rest_seconds: i.rest_seconds,
                    order_index: i.order_index,
                })
                .collect(),
        })
        .collect();

    let mut week_plans = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT week_start, notes, created_at, updated_at FROM week_plans ORDER BY week_start",
        )?;
        let rows: Vec<(String, String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?
            .collect::<Result<Vec<_>, _>>()?;
        for (ws, notes, created_at, updated_at) in rows {
            if let Some(d) = parse_date(&ws) {
                let wp = get_week_plan(conn, d, false)?;
                let days = wp
                    .days
                    .into_iter()
                    .map(|day| ExportWeekPlanDay {
                        day_of_week: day.day_of_week,
                        label: day.label,
                        source_template_name: day
                            .source_template_id
                            .and_then(|id| tpl_name_by_id.get(&id).cloned()),
                        items: day
                            .items
                            .into_iter()
                            .map(|it| ExportTemplateItem {
                                exercise_name: it.exercise_name,
                                section: it.section,
                                target_sets: it.target_sets,
                                target_value: it.target_value,
                                added_weight: it.added_weight,
                                rest_seconds: it.rest_seconds,
                                order_index: it.order_index,
                            })
                            .collect(),
                    })
                    .collect();
                week_plans.push(ExportWeekPlan {
                    week_start: ws,
                    notes,
                    created_at,
                    updated_at,
                    days,
                });
            }
        }
    }

    let mut sessions = Vec::new();
    {
        let mut stmt = conn.prepare(
            "SELECT id FROM workout_sessions ORDER BY session_date ASC, started_at ASC, id ASC",
        )?;
        let ids: Vec<i64> = stmt
            .query_map([], |r| r.get(0))?
            .collect::<Result<Vec<_>, _>>()?;
        for sid in ids {
            let det = get_session_detail(conn, sid)?;
            let mut all_sets: Vec<ExportSessionSet> = Vec::new();
            let mut ex_list: Vec<ExportSessionExercise> = Vec::new();
            for se in det.exercises {
                for st in se.sets {
                    all_sets.push(ExportSessionSet {
                        exercise_name: st.exercise_name,
                        exercise_type: st.exercise_type,
                        section: st.section,
                        set_number: st.set_number,
                        target_value: st.target_value,
                        target_added_weight: st.target_added_weight,
                        target_rest_seconds: st.target_rest_seconds,
                        value_done: st.value_done,
                        added_weight: st.added_weight,
                        difficulty_note: st.difficulty_note,
                        rest_seconds: st.rest_seconds,
                        completed: st.completed,
                        logged_at: st.logged_at,
                    });
                }
                ex_list.push(ExportSessionExercise {
                    exercise_name: se.exercise_name,
                    exercise_type: se.exercise_type,
                    section: se.section,
                    target_sets: se.target_sets,
                    target_value: se.target_value,
                    target_added_weight: se.target_added_weight,
                    target_rest_seconds: se.target_rest_seconds,
                    order_index: se.order_index,
                });
            }
            for st in det.extra_sets {
                all_sets.push(ExportSessionSet {
                    exercise_name: st.exercise_name,
                    exercise_type: st.exercise_type,
                    section: st.section,
                    set_number: st.set_number,
                    target_value: st.target_value,
                    target_added_weight: st.target_added_weight,
                    target_rest_seconds: st.target_rest_seconds,
                    value_done: st.value_done,
                    added_weight: st.added_weight,
                    difficulty_note: st.difficulty_note,
                    rest_seconds: st.rest_seconds,
                    completed: st.completed,
                    logged_at: st.logged_at,
                });
            }
            sessions.push(ExportSession {
                session_date: det.session_date,
                started_at: det.started_at,
                ended_at: det.ended_at,
                completed: det.completed,
                title: det.title,
                source_template_name: det
                    .source_template_id
                    .and_then(|id| tpl_name_by_id.get(&id).cloned()),
                notes: det.notes,
                exercises: ex_list,
                sets: all_sets,
            });
        }
    }

    let bodyweight_logs = list_bodyweight_logs(conn)?
        .into_iter()
        .map(|b| ExportBodyweight {
            log_date: b.log_date,
            weight_kg: b.weight_kg,
            notes: b.notes,
            logged_at: b.logged_at,
        })
        .collect();

    Ok(ExportBundle {
        version: 1,
        exported_at: now_iso(),
        exercises,
        templates,
        week_plans,
        sessions,
        bodyweight_logs,
    })
}

/// Replace all data in the database with the provided JSON export bundle inside a single transaction.
pub fn import_all_json(conn: &Connection, bundle: &ExportBundle) -> AppResult<ImportCounts> {
    if bundle.version != 1 {
        return Err(AppError::BadRequest(format!(
            "Unsupported export bundle version: {}",
            bundle.version
        )));
    }

    let tx = conn.unchecked_transaction()?;
    // Clear existing tables in FK-safe order
    tx.execute_batch(
        "DELETE FROM session_sets;
         DELETE FROM session_exercises;
         DELETE FROM workout_sessions;
         DELETE FROM week_plan_items;
         DELETE FROM week_plan_days;
         DELETE FROM week_plans;
         DELETE FROM template_items;
         DELETE FROM workout_templates;
         DELETE FROM bodyweight_logs;
         DELETE FROM exercises;",
    )?;

    let mut ex_id_by_name: HashMap<String, i64> = HashMap::new();
    for e in &bundle.exercises {
        validate_exercise_type(&e.exercise_type)?;
        tx.execute(
            "INSERT INTO exercises (name, exercise_type, muscle_group, notes, created_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                e.name,
                e.exercise_type,
                e.muscle_group,
                e.notes,
                e.created_at
            ],
        )?;
        ex_id_by_name.insert(e.name.to_lowercase(), tx.last_insert_rowid());
    }

    let mut tpl_id_by_name: HashMap<String, i64> = HashMap::new();
    let mut template_items = 0;
    for t in &bundle.templates {
        tx.execute(
            "INSERT INTO workout_templates (name, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![t.name, t.notes, t.created_at, t.updated_at],
        )?;
        let tid = tx.last_insert_rowid();
        tpl_id_by_name.insert(t.name.to_lowercase(), tid);
        for it in &t.items {
            validate_section(&it.section)?;
            let ex_id = *ex_id_by_name
                .get(&it.exercise_name.to_lowercase())
                .ok_or_else(|| {
                    AppError::BadRequest(format!(
                        "Template '{}' references unknown exercise '{}'",
                        t.name, it.exercise_name
                    ))
                })?;
            tx.execute(
                "INSERT INTO template_items
                    (template_id, exercise_id, section, target_sets, target_value, added_weight, rest_seconds, order_index)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    tid,
                    ex_id,
                    it.section,
                    it.target_sets,
                    it.target_value,
                    it.added_weight,
                    it.rest_seconds,
                    it.order_index,
                ],
            )?;
            template_items += 1;
        }
    }

    let mut week_plan_days = 0;
    let mut week_plan_items = 0;
    for wp in &bundle.week_plans {
        tx.execute(
            "INSERT INTO week_plans (week_start, notes, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![wp.week_start, wp.notes, wp.created_at, wp.updated_at],
        )?;
        let wp_id = tx.last_insert_rowid();
        for d in &wp.days {
            let src_tpl = d
                .source_template_name
                .as_deref()
                .and_then(|n| tpl_id_by_name.get(&n.to_lowercase()).copied());
            tx.execute(
                "INSERT INTO week_plan_days (week_plan_id, day_of_week, label, source_template_id)
                 VALUES (?1, ?2, ?3, ?4)",
                params![wp_id, d.day_of_week, d.label, src_tpl],
            )?;
            let day_id = tx.last_insert_rowid();
            week_plan_days += 1;
            for it in &d.items {
                validate_section(&it.section)?;
                let ex_id = *ex_id_by_name
                    .get(&it.exercise_name.to_lowercase())
                    .ok_or_else(|| {
                        AppError::BadRequest(format!(
                            "Week plan '{}' references unknown exercise '{}'",
                            wp.week_start, it.exercise_name
                        ))
                    })?;
                tx.execute(
                    "INSERT INTO week_plan_items
                        (week_plan_day_id, exercise_id, section, target_sets, target_value, added_weight, rest_seconds, order_index)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                    params![
                        day_id,
                        ex_id,
                        it.section,
                        it.target_sets,
                        it.target_value,
                        it.added_weight,
                        it.rest_seconds,
                        it.order_index,
                    ],
                )?;
                week_plan_items += 1;
            }
        }
    }

    let mut session_exercises = 0;
    let mut session_sets = 0;
    for s in &bundle.sessions {
        let src_tpl = s
            .source_template_name
            .as_deref()
            .and_then(|n| tpl_id_by_name.get(&n.to_lowercase()).copied());
        tx.execute(
            "INSERT INTO workout_sessions
                (session_date, started_at, ended_at, completed, title, week_plan_day_id, source_template_id, notes)
             VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7)",
            params![
                s.session_date,
                s.started_at,
                s.ended_at,
                if s.completed { 1 } else { 0 },
                s.title,
                src_tpl,
                s.notes,
            ],
        )?;
        let sid = tx.last_insert_rowid();
        let mut se_id_by_key: HashMap<(String, String), i64> = HashMap::new();
        for se in &s.exercises {
            let ex_id = ensure_exercise_in_tx(
                &tx,
                &mut ex_id_by_name,
                &se.exercise_name,
                &se.exercise_type,
            )?;
            tx.execute(
                "INSERT INTO session_exercises
                    (session_id, exercise_id, exercise_name, exercise_type, section,
                     target_sets, target_value, target_added_weight, target_rest_seconds, order_index)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                params![
                    sid,
                    ex_id,
                    se.exercise_name,
                    se.exercise_type,
                    se.section,
                    se.target_sets,
                    se.target_value,
                    se.target_added_weight,
                    se.target_rest_seconds,
                    se.order_index,
                ],
            )?;
            se_id_by_key.insert(
                (se.exercise_name.to_lowercase(), se.section.clone()),
                tx.last_insert_rowid(),
            );
            session_exercises += 1;
        }
        for st in &s.sets {
            let ex_id = ensure_exercise_in_tx(
                &tx,
                &mut ex_id_by_name,
                &st.exercise_name,
                &st.exercise_type,
            )?;
            let se_id = se_id_by_key
                .get(&(st.exercise_name.to_lowercase(), st.section.clone()))
                .copied();
            tx.execute(
                "INSERT INTO session_sets
                    (session_id, session_exercise_id, exercise_id, exercise_name, exercise_type,
                     section, set_number, target_value, target_added_weight, target_rest_seconds,
                     value_done, added_weight, difficulty_note, rest_seconds, completed, logged_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16)",
                params![
                    sid,
                    se_id,
                    ex_id,
                    st.exercise_name,
                    st.exercise_type,
                    st.section,
                    st.set_number,
                    st.target_value,
                    st.target_added_weight,
                    st.target_rest_seconds,
                    st.value_done,
                    st.added_weight,
                    st.difficulty_note,
                    st.rest_seconds,
                    if st.completed { 1 } else { 0 },
                    st.logged_at,
                ],
            )?;
            session_sets += 1;
        }
    }

    for b in &bundle.bodyweight_logs {
        tx.execute(
            "INSERT INTO bodyweight_logs (log_date, weight_kg, notes, logged_at)
             VALUES (?1, ?2, ?3, ?4)",
            params![b.log_date, b.weight_kg, b.notes, b.logged_at],
        )?;
    }

    tx.commit()?;

    Ok(ImportCounts {
        exercises: bundle.exercises.len(),
        templates: bundle.templates.len(),
        template_items,
        week_plans: bundle.week_plans.len(),
        week_plan_days,
        week_plan_items,
        sessions: bundle.sessions.len(),
        session_exercises,
        session_sets,
        bodyweight_logs: bundle.bodyweight_logs.len(),
    })
}

fn ensure_exercise_in_tx(
    tx: &rusqlite::Transaction<'_>,
    map: &mut HashMap<String, i64>,
    name: &str,
    ex_type: &str,
) -> AppResult<i64> {
    let key = name.to_lowercase();
    if let Some(&id) = map.get(&key) {
        return Ok(id);
    }
    let normalized_type = if ex_type == "time" { "time" } else { "reps" };
    let now = now_iso();
    tx.execute(
        "INSERT INTO exercises (name, exercise_type, muscle_group, notes, created_at)
         VALUES (?1, ?2, NULL, '', ?3)",
        params![name, normalized_type, now],
    )?;
    let id = tx.last_insert_rowid();
    map.insert(key, id);
    Ok(id)
}
