use crate::models::week_start_for;
use crate::queries::now_iso;
use anyhow::{Context, Result, bail};
use chrono::NaiveDate;
use rusqlite::{Connection, OpenFlags, params};
use std::collections::HashMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct TableCounts {
    pub exercises: i64,
    pub templates: i64,
    pub template_items: i64,
    pub week_plans: i64,
    pub week_plan_days: i64,
    pub week_plan_items: i64,
    pub sessions: i64,
    pub session_exercises: i64,
    pub session_sets: i64,
    pub bodyweight_logs: i64,
}

#[derive(Debug, Clone)]
pub struct ImportReport {
    pub old: TableCounts,
    pub new: TableCounts,
    pub weighted_mapped_to_reps: usize,
    pub target_week_start: String,
}

impl ImportReport {
    pub fn print(&self) {
        println!("\nFlask -> workout-rs import complete (original DB untouched)");
        println!(
            "Target week populated from standing split: {}",
            self.target_week_start
        );
        println!("----------------------------------------------------------");
        println!(
            "{:<22} {:>10} {:>10}",
            "Table / Entity", "Old (Flask)", "New (Rust)"
        );
        println!("----------------------------------------------------------");
        println!(
            "{:<22} {:>10} {:>10}",
            "exercises", self.old.exercises, self.new.exercises
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "templates", self.old.templates, self.new.templates
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "template_items", self.old.template_items, self.new.template_items
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "week_plans (rows/wks)", self.old.week_plans, self.new.week_plans
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "week_plan_days", self.old.week_plans, self.new.week_plan_days
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "week_plan_items", "-", self.new.week_plan_items
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "workout_sessions", self.old.sessions, self.new.sessions
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "session_exercises", "-", self.new.session_exercises
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "session_sets", self.old.session_sets, self.new.session_sets
        );
        println!(
            "{:<22} {:>10} {:>10}",
            "bodyweight_logs", self.old.bodyweight_logs, self.new.bodyweight_logs
        );
        println!("----------------------------------------------------------");
        if self.weighted_mapped_to_reps > 0 {
            println!(
                "Note: Mapped {} 'weighted' exercise(s) to 'reps' (added_weight & difficulty_note remain available).",
                self.weighted_mapped_to_reps
            );
        }
    }
}

/// Import data from the Flask SQLite database (`database.db`) into the new database.
/// Opens the Flask DB strictly READ-ONLY so the original file is never modified.
pub fn import_flask_db(
    flask_db_path: &Path,
    target_conn: &Connection,
    week_anchor_date: NaiveDate,
) -> Result<ImportReport> {
    if !flask_db_path.exists() {
        bail!("Flask database not found at {}", flask_db_path.display());
    }

    // Refuse to import into a non-empty database to avoid accidental duplicates/clobbering.
    let existing_exercises: i64 =
        target_conn.query_row("SELECT COUNT(*) FROM exercises", [], |r| r.get(0))?;
    let existing_sessions: i64 =
        target_conn.query_row("SELECT COUNT(*) FROM workout_sessions", [], |r| r.get(0))?;
    if existing_exercises > 0 || existing_sessions > 0 {
        bail!(
            "Target database is not empty ({existing_exercises} exercises, {existing_sessions} sessions). \
             Run against a freshly initialized database (`--init`)."
        );
    }

    let src = Connection::open_with_flags(
        flask_db_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .with_context(|| {
        format!(
            "Failed to open Flask database read-only at {}",
            flask_db_path.display()
        )
    })?;

    let old = read_flask_counts(&src)?;
    let now = now_iso();
    let target_ws = week_start_for(week_anchor_date);
    let target_ws_str = target_ws.format("%Y-%m-%d").to_string();

    let mut ex_id_map: HashMap<i64, (i64, String, String)> = HashMap::new();
    let mut tpl_id_map: HashMap<i64, (i64, String)> = HashMap::new();
    let mut weighted_mapped_to_reps = 0usize;

    let tx = target_conn.unchecked_transaction()?;

    // 1. Exercises
    {
        let mut stmt = src.prepare(
            "SELECT id, name, type, muscle_group, COALESCE(notes, '') FROM exercises ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, String>(4)?,
            ))
        })?;
        for row in rows {
            let (old_id, name, old_type, muscle_group, notes) = row?;
            let new_type = match old_type.as_str() {
                "time" => "time".to_string(),
                "weighted" => {
                    weighted_mapped_to_reps += 1;
                    "reps".to_string()
                }
                _ => "reps".to_string(),
            };
            let mg = muscle_group
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            tx.execute(
                "INSERT INTO exercises (name, exercise_type, muscle_group, notes, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![name.trim(), new_type, mg, notes.trim(), now],
            )?;
            let new_id = tx.last_insert_rowid();
            ex_id_map.insert(old_id, (new_id, name.trim().to_string(), new_type));
        }
    }

    // 2. Templates
    {
        let mut stmt =
            src.prepare("SELECT id, name, COALESCE(notes, '') FROM workout_templates ORDER BY id")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (old_id, name, notes) = row?;
            tx.execute(
                "INSERT INTO workout_templates (name, notes, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4)",
                params![name.trim(), notes.trim(), now, now],
            )?;
            let new_id = tx.last_insert_rowid();
            tpl_id_map.insert(old_id, (new_id, name.trim().to_string()));
        }
    }

    // 3. Template items
    // Store per template so we can also populate the current week plan and snapshot sessions.
    let mut tpl_items_cache: HashMap<i64, Vec<CachedTemplateItem>> = HashMap::new();
    {
        let mut stmt = src.prepare(
            "SELECT template_id, exercise_id, section, target_sets, target_reps_or_seconds, order_index
             FROM template_exercises ORDER BY template_id, section, order_index, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i32>(3)?,
                r.get::<_, i32>(4)?,
                r.get::<_, i32>(5)?,
            ))
        })?;
        for row in rows {
            let (old_tpl_id, old_ex_id, raw_sec, sets, target_val, order_idx) = row?;
            let Some((new_tpl_id, _)) = tpl_id_map.get(&old_tpl_id) else {
                continue;
            };
            let Some((new_ex_id, ex_name, ex_type)) = ex_id_map.get(&old_ex_id) else {
                continue;
            };
            let section = normalize_section(&raw_sec);
            let rest_seconds = default_rest_for_section(&section);
            tx.execute(
                "INSERT INTO template_items
                    (template_id, exercise_id, section, target_sets, target_value, added_weight, rest_seconds, order_index)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0.0, ?6, ?7)",
                params![
                    new_tpl_id,
                    new_ex_id,
                    section,
                    sets.max(1),
                    target_val.max(1),
                    rest_seconds,
                    order_idx,
                ],
            )?;
            tpl_items_cache
                .entry(*new_tpl_id)
                .or_default()
                .push(CachedTemplateItem {
                    exercise_id: *new_ex_id,
                    exercise_name: ex_name.clone(),
                    exercise_type: ex_type.clone(),
                    section,
                    target_sets: sets.max(1),
                    target_value: target_val.max(1),
                    rest_seconds,
                    order_index: order_idx,
                });
        }
    }

    // 4. Standing week_plans -> populate current ISO week's dated week_plan
    if old.week_plans > 0 {
        tx.execute(
            "INSERT INTO week_plans (week_start, notes, created_at, updated_at)
             VALUES (?1, 'Imported from Flask standing week plan', ?2, ?3)",
            params![target_ws_str, now, now],
        )?;
        let wp_id = tx.last_insert_rowid();

        let mut stmt =
            src.prepare("SELECT day_of_week, template_id FROM week_plans ORDER BY day_of_week")?;
        let rows = stmt.query_map([], |r| {
            Ok((r.get::<_, i32>(0)?, r.get::<_, Option<i64>>(1)?))
        })?;
        for row in rows {
            let (dow, old_tpl_opt) = row?;
            if !(0..=6).contains(&dow) {
                continue;
            }
            let mapped = old_tpl_opt.and_then(|oid| tpl_id_map.get(&oid));
            let (label, new_tpl_id) = match mapped {
                Some((ntid, name)) => (name.clone(), Some(*ntid)),
                None => (String::new(), None),
            };
            tx.execute(
                "INSERT INTO week_plan_days (week_plan_id, day_of_week, label, source_template_id)
                 VALUES (?1, ?2, ?3, ?4)",
                params![wp_id, dow, label, new_tpl_id],
            )?;
            let day_id = tx.last_insert_rowid();
            if let Some(ntid) = new_tpl_id
                && let Some(items) = tpl_items_cache.get(&ntid)
            {
                for it in items {
                    tx.execute(
                        "INSERT INTO week_plan_items
                            (week_plan_day_id, exercise_id, section, target_sets, target_value, added_weight, rest_seconds, order_index)
                         VALUES (?1, ?2, ?3, ?4, ?5, 0.0, ?6, ?7)",
                        params![
                            day_id,
                            it.exercise_id,
                            it.section,
                            it.target_sets,
                            it.target_value,
                            it.rest_seconds,
                            it.order_index,
                        ],
                    )?;
                }
            }
        }
    }

    // 5. Workout sessions (+ snapshot session_exercises from the template)
    let mut sess_id_map: HashMap<i64, i64> = HashMap::new();
    let mut se_lookup: HashMap<(i64, i64, String), (i64, i32, i32)> = HashMap::new();
    {
        let mut stmt = src.prepare(
            "SELECT id, template_id, date, end_time, completed, COALESCE(notes, '')
             FROM workout_sessions ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Option<i64>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, i64>(4)? != 0,
                r.get::<_, String>(5)?,
            ))
        })?;
        for row in rows {
            let (old_sid, old_tpl_opt, raw_date, raw_end, completed, notes) = row?;
            let (session_date, started_at) = split_flask_datetime(&raw_date);
            let ended_at = raw_end.map(|e| split_flask_datetime(&e).1);
            let mapped_tpl = old_tpl_opt.and_then(|oid| tpl_id_map.get(&oid));
            let (title, new_tpl_id) = match mapped_tpl {
                Some((ntid, name)) => (name.clone(), Some(*ntid)),
                None => ("Freestyle Session".to_string(), None),
            };
            tx.execute(
                "INSERT INTO workout_sessions
                    (session_date, started_at, ended_at, completed, title, week_plan_day_id, source_template_id, notes)
                 VALUES (?1, ?2, ?3, ?4, ?5, NULL, ?6, ?7)",
                params![
                    session_date,
                    started_at,
                    ended_at,
                    if completed { 1 } else { 0 },
                    title,
                    new_tpl_id,
                    notes.trim(),
                ],
            )?;
            let new_sid = tx.last_insert_rowid();
            sess_id_map.insert(old_sid, new_sid);

            if let Some(ntid) = new_tpl_id
                && let Some(items) = tpl_items_cache.get(&ntid)
            {
                for it in items {
                    tx.execute(
                        "INSERT INTO session_exercises
                            (session_id, exercise_id, exercise_name, exercise_type, section,
                             target_sets, target_value, target_added_weight, target_rest_seconds, order_index)
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 0.0, ?8, ?9)",
                        params![
                            new_sid,
                            it.exercise_id,
                            it.exercise_name,
                            it.exercise_type,
                            it.section,
                            it.target_sets,
                            it.target_value,
                            it.rest_seconds,
                            it.order_index,
                        ],
                    )?;
                    se_lookup.insert(
                        (new_sid, it.exercise_id, it.section.clone()),
                        (tx.last_insert_rowid(), it.target_value, it.rest_seconds),
                    );
                }
            }
        }
    }

    // 6. Session sets
    {
        let mut stmt = src.prepare(
            "SELECT session_id, exercise_id, section, set_number, reps_or_seconds_done,
                    COALESCE(difficulty_note, ''), COALESCE(rest_seconds, 60), logged_at
             FROM session_sets ORDER BY id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, i64>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, i32>(3)?,
                r.get::<_, i32>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i32>(6)?,
                r.get::<_, String>(7)?,
            ))
        })?;
        for row in rows {
            let (old_sid, old_ex_id, raw_sec, set_no, val_done, diff_note, rest_secs, logged_at) =
                row?;
            let Some(&new_sid) = sess_id_map.get(&old_sid) else {
                continue;
            };
            let Some((new_ex_id, ex_name, ex_type)) = ex_id_map.get(&old_ex_id) else {
                continue;
            };
            let section = normalize_section(&raw_sec);
            let (se_id, target_val, target_rest) = se_lookup
                .get(&(new_sid, *new_ex_id, section.clone()))
                .map(|&(id, tv, tr)| (Some(id), tv, tr))
                .unwrap_or((None, val_done, rest_secs));
            let (_, logged_iso) = split_flask_datetime(&logged_at);
            tx.execute(
                "INSERT INTO session_sets
                    (session_id, session_exercise_id, exercise_id, exercise_name, exercise_type,
                     section, set_number, target_value, target_added_weight, target_rest_seconds,
                     value_done, added_weight, difficulty_note, rest_seconds, completed, logged_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 0.0, ?9, ?10, 0.0, ?11, ?12, 1, ?13)",
                params![
                    new_sid,
                    se_id,
                    new_ex_id,
                    ex_name,
                    ex_type,
                    section,
                    set_no.max(1),
                    target_val.max(0),
                    target_rest.max(0),
                    val_done.max(0),
                    diff_note.trim(),
                    rest_secs.max(0),
                    logged_iso,
                ],
            )?;
        }
    }

    // 7. Bodyweight logs (Flask allowed duplicate dates? Deduplicate keeping latest id)
    {
        let mut stmt = src.prepare(
            "SELECT date, weight_kg, COALESCE(notes, '') FROM bodyweight_logs ORDER BY date, id",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, f64>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (date_raw, weight_kg, notes) = row?;
            let log_date = date_raw.chars().take(10).collect::<String>();
            tx.execute(
                "INSERT INTO bodyweight_logs (log_date, weight_kg, notes, logged_at)
                 VALUES (?1, ?2, ?3, ?4)
                 ON CONFLICT(log_date) DO UPDATE SET
                    weight_kg = excluded.weight_kg,
                    notes = excluded.notes,
                    logged_at = excluded.logged_at",
                params![log_date, weight_kg, notes.trim(), now],
            )?;
        }
    }

    tx.commit()?;
    let new = read_target_counts(target_conn)?;

    Ok(ImportReport {
        old,
        new,
        weighted_mapped_to_reps,
        target_week_start: target_ws_str,
    })
}

struct CachedTemplateItem {
    exercise_id: i64,
    exercise_name: String,
    exercise_type: String,
    section: String,
    target_sets: i32,
    target_value: i32,
    rest_seconds: i32,
    order_index: i32,
}

fn normalize_section(raw: &str) -> String {
    match raw.trim().to_lowercase().as_str() {
        "warmup" => "warmup".to_string(),
        "finisher" => "finisher".to_string(),
        _ => "main".to_string(),
    }
}

fn default_rest_for_section(section: &str) -> i32 {
    if section == "main" { 90 } else { 60 }
}

fn split_flask_datetime(raw: &str) -> (String, String) {
    let trimmed = raw.trim();
    let date_part = trimmed.chars().take(10).collect::<String>();
    let normalized = trimmed
        .replace(' ', "T")
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .to_string();
    (date_part, normalized)
}

fn read_flask_counts(conn: &Connection) -> Result<TableCounts> {
    Ok(TableCounts {
        exercises: count_table(conn, "exercises")?,
        templates: count_table(conn, "workout_templates")?,
        template_items: count_table(conn, "template_exercises")?,
        week_plans: count_table(conn, "week_plans")?,
        week_plan_days: count_table(conn, "week_plans")?,
        week_plan_items: 0,
        sessions: count_table(conn, "workout_sessions")?,
        session_exercises: 0,
        session_sets: count_table(conn, "session_sets")?,
        bodyweight_logs: count_table(conn, "bodyweight_logs")?,
    })
}

fn read_target_counts(conn: &Connection) -> Result<TableCounts> {
    Ok(TableCounts {
        exercises: count_table(conn, "exercises")?,
        templates: count_table(conn, "workout_templates")?,
        template_items: count_table(conn, "template_items")?,
        week_plans: count_table(conn, "week_plans")?,
        week_plan_days: count_table(conn, "week_plan_days")?,
        week_plan_items: count_table(conn, "week_plan_items")?,
        sessions: count_table(conn, "workout_sessions")?,
        session_exercises: count_table(conn, "session_exercises")?,
        session_sets: count_table(conn, "session_sets")?,
        bodyweight_logs: count_table(conn, "bodyweight_logs")?,
    })
}

fn count_table(conn: &Connection, table: &str) -> Result<i64> {
    let sql = format!("SELECT COUNT(*) FROM {table}");
    Ok(conn.query_row(&sql, [], |r| r.get(0))?)
}
