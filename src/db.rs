use crate::config::ensure_parent_volume_exists;
use anyhow::{Context, Result, bail};
use chrono::{Local, NaiveDate};
use rusqlite::backup::Backup;
use rusqlite::{Connection, OpenFlags};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

struct Migration {
    version: i64,
    name: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[Migration {
    version: 1,
    name: "001_initial_schema",
    sql: r#"
CREATE TABLE exercises (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE,
    exercise_type TEXT NOT NULL CHECK (exercise_type IN ('reps', 'time')),
    muscle_group TEXT,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL
);

CREATE TABLE workout_templates (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    name TEXT NOT NULL,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE template_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    template_id INTEGER NOT NULL REFERENCES workout_templates(id) ON DELETE CASCADE,
    exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE RESTRICT,
    section TEXT NOT NULL CHECK (section IN ('warmup', 'main', 'finisher')),
    target_sets INTEGER NOT NULL CHECK (target_sets >= 1),
    target_value INTEGER NOT NULL CHECK (target_value >= 1),
    added_weight REAL NOT NULL DEFAULT 0,
    rest_seconds INTEGER NOT NULL DEFAULT 60 CHECK (rest_seconds >= 0),
    order_index INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE week_plans (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    week_start TEXT NOT NULL UNIQUE,
    notes TEXT NOT NULL DEFAULT '',
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE week_plan_days (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    week_plan_id INTEGER NOT NULL REFERENCES week_plans(id) ON DELETE CASCADE,
    day_of_week INTEGER NOT NULL CHECK (day_of_week BETWEEN 0 AND 6),
    label TEXT NOT NULL DEFAULT '',
    source_template_id INTEGER REFERENCES workout_templates(id) ON DELETE SET NULL,
    UNIQUE (week_plan_id, day_of_week)
);

CREATE TABLE week_plan_items (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    week_plan_day_id INTEGER NOT NULL REFERENCES week_plan_days(id) ON DELETE CASCADE,
    exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE RESTRICT,
    section TEXT NOT NULL CHECK (section IN ('warmup', 'main', 'finisher')),
    target_sets INTEGER NOT NULL CHECK (target_sets >= 1),
    target_value INTEGER NOT NULL CHECK (target_value >= 1),
    added_weight REAL NOT NULL DEFAULT 0,
    rest_seconds INTEGER NOT NULL DEFAULT 60 CHECK (rest_seconds >= 0),
    order_index INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE workout_sessions (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_date TEXT NOT NULL,
    started_at TEXT NOT NULL,
    ended_at TEXT,
    completed INTEGER NOT NULL DEFAULT 0 CHECK (completed IN (0, 1)),
    title TEXT NOT NULL DEFAULT '',
    week_plan_day_id INTEGER REFERENCES week_plan_days(id) ON DELETE SET NULL,
    source_template_id INTEGER REFERENCES workout_templates(id) ON DELETE SET NULL,
    notes TEXT NOT NULL DEFAULT ''
);

CREATE TABLE session_exercises (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES workout_sessions(id) ON DELETE CASCADE,
    exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE RESTRICT,
    exercise_name TEXT NOT NULL,
    exercise_type TEXT NOT NULL CHECK (exercise_type IN ('reps', 'time')),
    section TEXT NOT NULL CHECK (section IN ('warmup', 'main', 'finisher')),
    target_sets INTEGER NOT NULL CHECK (target_sets >= 1),
    target_value INTEGER NOT NULL CHECK (target_value >= 1),
    target_added_weight REAL NOT NULL DEFAULT 0,
    target_rest_seconds INTEGER NOT NULL DEFAULT 60 CHECK (target_rest_seconds >= 0),
    order_index INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE session_sets (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    session_id INTEGER NOT NULL REFERENCES workout_sessions(id) ON DELETE CASCADE,
    session_exercise_id INTEGER REFERENCES session_exercises(id) ON DELETE SET NULL,
    exercise_id INTEGER NOT NULL REFERENCES exercises(id) ON DELETE RESTRICT,
    exercise_name TEXT NOT NULL,
    exercise_type TEXT NOT NULL CHECK (exercise_type IN ('reps', 'time')),
    section TEXT NOT NULL CHECK (section IN ('warmup', 'main', 'finisher')),
    set_number INTEGER NOT NULL CHECK (set_number >= 1),
    target_value INTEGER NOT NULL DEFAULT 0,
    target_added_weight REAL NOT NULL DEFAULT 0,
    target_rest_seconds INTEGER NOT NULL DEFAULT 60,
    value_done INTEGER NOT NULL CHECK (value_done >= 0),
    added_weight REAL NOT NULL DEFAULT 0,
    difficulty_note TEXT NOT NULL DEFAULT '',
    rest_seconds INTEGER NOT NULL DEFAULT 60,
    completed INTEGER NOT NULL DEFAULT 1 CHECK (completed IN (0, 1)),
    logged_at TEXT NOT NULL
);

CREATE TABLE bodyweight_logs (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    log_date TEXT NOT NULL UNIQUE,
    weight_kg REAL NOT NULL CHECK (weight_kg > 0),
    notes TEXT NOT NULL DEFAULT '',
    logged_at TEXT NOT NULL
);

CREATE INDEX idx_template_items_template ON template_items(template_id, section, order_index);
CREATE INDEX idx_week_plan_items_day ON week_plan_items(week_plan_day_id, section, order_index);
CREATE INDEX idx_sessions_date ON workout_sessions(session_date DESC);
CREATE INDEX idx_session_exercises_session ON session_exercises(session_id, section, order_index);
CREATE INDEX idx_session_sets_session ON session_sets(session_id, exercise_id, set_number);
CREATE INDEX idx_session_sets_exercise ON session_sets(exercise_id, section);
"#,
}];

/// Open an existing database (fails if missing), enforce default journal mode + FKs, run migrations.
pub fn open_existing(db_path: &Path) -> Result<Connection> {
    if !db_path.exists() {
        bail!(
            "Database file not found at {}.\n\
             If your shared partition is not mounted, mount it and try again.\n\
             To create a brand-new database, run with `--init`.",
            db_path.display()
        );
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags)
        .with_context(|| format!("Failed to open database at {}", db_path.display()))?;
    configure_connection(&conn)?;
    run_migrations(&conn)?;
    Ok(conn)
}

/// Create a brand-new database file (only called via `--init` or tests), run migrations.
pub fn init_database(db_path: &Path) -> Result<(Connection, bool)> {
    let created = !db_path.exists();
    if created
        && let Some(parent) = db_path.parent()
        && !parent.as_os_str().is_empty()
        && !parent.exists()
    {
        ensure_parent_volume_exists(parent)?;
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create database directory {}", parent.display()))?;
    }
    let flags = OpenFlags::SQLITE_OPEN_READ_WRITE
        | OpenFlags::SQLITE_OPEN_CREATE
        | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = Connection::open_with_flags(db_path, flags)
        .with_context(|| format!("Failed to initialize database at {}", db_path.display()))?;
    configure_connection(&conn)?;
    run_migrations(&conn)?;
    Ok((conn, created))
}

/// Open an in-memory database for unit/integration tests.
pub fn open_in_memory() -> Result<Connection> {
    let conn = Connection::open_in_memory()?;
    configure_connection(&conn)?;
    run_migrations(&conn)?;
    Ok(conn)
}

pub fn configure_connection(conn: &Connection) -> Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    // Explicitly ensure default DELETE journal mode (never WAL) and foreign keys ON.
    conn.execute_batch(
        "PRAGMA journal_mode = DELETE;
         PRAGMA foreign_keys = ON;
         PRAGMA synchronous = NORMAL;",
    )?;
    Ok(())
}

pub fn run_migrations(conn: &Connection) -> Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (
            version INTEGER PRIMARY KEY,
            name TEXT NOT NULL,
            applied_at TEXT NOT NULL
        );",
    )?;

    let current_version: i64 = conn.query_row(
        "SELECT COALESCE(MAX(version), 0) FROM schema_migrations",
        [],
        |r| r.get(0),
    )?;

    for m in MIGRATIONS {
        if m.version > current_version {
            let tx = conn.unchecked_transaction()?;
            tx.execute_batch(m.sql)
                .with_context(|| format!("Failed applying migration {} ({})", m.version, m.name))?;
            let now = Local::now().format("%Y-%m-%dT%H:%M:%S").to_string();
            tx.execute(
                "INSERT INTO schema_migrations (version, name, applied_at) VALUES (?1, ?2, ?3)",
                rusqlite::params![m.version, m.name, now],
            )?;
            tx.commit()?;
        }
    }
    Ok(())
}

/// Create a daily backup (`workout-YYYY-MM-DD.db`) on the first start of each day.
/// Keeps the last `keep` backups. Returns `Some(path)` if a new backup was written today.
pub fn backup_daily_if_needed(
    conn: &Connection,
    backup_dir: &Path,
    today: NaiveDate,
    keep: usize,
) -> Result<Option<PathBuf>> {
    ensure_parent_volume_exists(backup_dir)?;
    fs::create_dir_all(backup_dir)
        .with_context(|| format!("Failed to create backup directory {}", backup_dir.display()))?;

    let backup_name = format!("workout-{}.db", today.format("%Y-%m-%d"));
    let backup_path = backup_dir.join(&backup_name);
    if backup_path.exists() {
        return Ok(None);
    }

    let tmp_path = backup_dir.join(format!("{backup_name}.tmp"));
    if tmp_path.exists() {
        let _ = fs::remove_file(&tmp_path);
    }

    {
        let mut dst = Connection::open(&tmp_path)
            .with_context(|| format!("Failed to create temp backup {}", tmp_path.display()))?;
        let backup = Backup::new(conn, &mut dst)?;
        backup.run_to_completion(100, Duration::from_millis(5), None)?;
    }

    fs::rename(&tmp_path, &backup_path)
        .with_context(|| format!("Failed to finalize backup {}", backup_path.display()))?;

    prune_old_backups(backup_dir, keep)?;
    Ok(Some(backup_path))
}

fn prune_old_backups(backup_dir: &Path, keep: usize) -> Result<()> {
    let mut files: Vec<(String, PathBuf)> = Vec::new();
    for entry in fs::read_dir(backup_dir)? {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str())
            && name.starts_with("workout-")
            && name.ends_with(".db")
            && name.len() == "workout-YYYY-MM-DD.db".len()
        {
            files.push((name.to_string(), path));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    if files.len() > keep {
        let to_remove = files.len() - keep;
        for (_, path) in files.into_iter().take(to_remove) {
            let _ = fs::remove_file(path);
        }
    }
    Ok(())
}
