use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use chrono::{Duration, NaiveDate};
use http_body_util::BodyExt;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tempfile::TempDir;
use tower::ServiceExt;
use workout_rs::api::{AppState, build_router};
use workout_rs::db;
use workout_rs::importer;
use workout_rs::models::*;
use workout_rs::queries;

#[test]
fn db_init_requires_flag_and_enforces_delete_journal_and_fk() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("workout.db");

    // Normal open must fail if DB is missing
    assert!(db::open_existing(&db_path).is_err());

    // Init creates DB and applies migrations
    let (conn, created) = db::init_database(&db_path).unwrap();
    assert!(created);

    let journal: String = conn
        .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(journal.to_lowercase(), "delete");

    let fk: i64 = conn
        .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
        .unwrap();
    assert_eq!(fk, 1);

    let mig_count: i64 = conn
        .query_row("SELECT COUNT(*) FROM schema_migrations", [], |r| r.get(0))
        .unwrap();
    assert_eq!(mig_count, 1);

    // Second init does not report created=true
    let (_conn2, created2) = db::init_database(&db_path).unwrap();
    assert!(!created2);

    // Normal open now succeeds
    let _conn3 = db::open_existing(&db_path).unwrap();
}

#[test]
fn daily_backup_creates_once_and_prunes_to_keep_limit() {
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("workout.db");
    let backup_dir = dir.path().join("backups");
    let (conn, _) = db::init_database(&db_path).unwrap();

    // Create 16 consecutive daily backups with keep = 14
    let start = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    for i in 0..16 {
        let day = start + Duration::days(i);
        let res = db::backup_daily_if_needed(&conn, &backup_dir, day, 14).unwrap();
        assert!(res.is_some());
        // Calling again on the same day must be a no-op
        let dup = db::backup_daily_if_needed(&conn, &backup_dir, day, 14).unwrap();
        assert!(dup.is_none());
    }

    let mut names: Vec<String> = std::fs::read_dir(&backup_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    names.sort();
    assert_eq!(names.len(), 14);
    assert_eq!(names.first().unwrap(), "workout-2026-12-03.db");
    assert_eq!(names.last().unwrap(), "workout-2026-12-16.db");
}

#[test]
fn flask_importer_synthetic_full_migration_leaves_original_untouched() {
    let dir = TempDir::new().unwrap();
    let flask_path = dir.path().join("flask.db");
    let src = Connection::open(&flask_path).unwrap();
    src.execute_batch(
        r#"
        CREATE TABLE exercises (
            id INTEGER PRIMARY KEY,
            name VARCHAR(100) NOT NULL UNIQUE,
            type VARCHAR(20) NOT NULL,
            muscle_group VARCHAR(50),
            notes TEXT
        );
        CREATE TABLE workout_templates (
            id INTEGER PRIMARY KEY,
            name VARCHAR(100) NOT NULL,
            notes TEXT
        );
        CREATE TABLE template_exercises (
            id INTEGER PRIMARY KEY,
            template_id INTEGER NOT NULL,
            exercise_id INTEGER NOT NULL,
            section VARCHAR(20) NOT NULL,
            target_sets INTEGER NOT NULL,
            target_reps_or_seconds INTEGER NOT NULL,
            order_index INTEGER NOT NULL
        );
        CREATE TABLE week_plans (
            id INTEGER PRIMARY KEY,
            day_of_week INTEGER NOT NULL UNIQUE,
            template_id INTEGER
        );
        CREATE TABLE workout_sessions (
            id INTEGER PRIMARY KEY,
            template_id INTEGER,
            date DATETIME NOT NULL,
            end_time DATETIME,
            completed BOOLEAN NOT NULL,
            notes TEXT
        );
        CREATE TABLE session_sets (
            id INTEGER PRIMARY KEY,
            session_id INTEGER NOT NULL,
            exercise_id INTEGER NOT NULL,
            section VARCHAR(20) NOT NULL,
            set_number INTEGER NOT NULL,
            reps_or_seconds_done INTEGER NOT NULL,
            difficulty_note VARCHAR(100),
            rest_seconds INTEGER,
            logged_at DATETIME NOT NULL
        );
        CREATE TABLE bodyweight_logs (
            id INTEGER PRIMARY KEY,
            date DATE NOT NULL,
            weight_kg FLOAT NOT NULL,
            notes VARCHAR(200)
        );

        INSERT INTO exercises VALUES (1, 'Pull-ups', 'reps', 'Back', 'Chest to bar');
        INSERT INTO exercises VALUES (2, 'Plank', 'time', 'Core', 'Glutes tight');
        INSERT INTO exercises VALUES (3, 'Weighted Dips', 'weighted', 'Chest', 'Belt');
        INSERT INTO workout_templates VALUES (1, 'Full Body A', 'Focus');
        INSERT INTO template_exercises VALUES (1, 1, 1, 'main', 4, 8, 0);
        INSERT INTO template_exercises VALUES (2, 1, 2, 'finisher', 2, 60, 0);
        INSERT INTO week_plans VALUES (1, 0, 1);
        INSERT INTO week_plans VALUES (2, 1, NULL);
        INSERT INTO workout_sessions VALUES (1, 1, '2026-12-28 07:00:00', '2026-12-28 07:45:00', 1, 'Solid');
        INSERT INTO session_sets VALUES (1, 1, 1, 'main', 1, 9, 'Strict', 90, '2026-12-28 07:10:00');
        INSERT INTO session_sets VALUES (2, 1, 2, 'finisher', 1, 65, '', 60, '2026-12-28 07:40:00');
        INSERT INTO bodyweight_logs VALUES (1, '2026-12-28', 72.4, 'Fasted');
        "#,
    )
    .unwrap();
    drop(src);

    let before_bytes = std::fs::read(&flask_path).unwrap();

    let target = db::open_in_memory().unwrap();
    let anchor = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();
    let report = importer::import_flask_db(&flask_path, &target, anchor).unwrap();

    let after_bytes = std::fs::read(&flask_path).unwrap();
    assert_eq!(
        before_bytes, after_bytes,
        "Original Flask DB must never be modified"
    );

    assert_eq!(report.old.exercises, 3);
    assert_eq!(report.new.exercises, 3);
    assert_eq!(report.weighted_mapped_to_reps, 1);
    assert_eq!(report.new.templates, 1);
    assert_eq!(report.new.template_items, 2);
    assert_eq!(report.new.week_plans, 1);
    assert_eq!(report.new.week_plan_days, 2);
    assert_eq!(report.new.week_plan_items, 2);
    assert_eq!(report.new.sessions, 1);
    assert_eq!(report.new.session_exercises, 2);
    assert_eq!(report.new.session_sets, 2);
    assert_eq!(report.new.bodyweight_logs, 1);
    assert_eq!(report.target_week_start, "2026-12-28");

    // Verify weighted exercise was mapped to reps
    let dips = queries::list_exercises(&target, Some("Weighted Dips"), None, None).unwrap();
    assert_eq!(dips[0].exercise_type, "reps");

    // Re-importing into non-empty target must fail safely
    assert!(importer::import_flask_db(&flask_path, &target, anchor).is_err());
}

#[test]
fn flask_importer_reads_real_workout_app_db_if_present() {
    let real_flask_db = Path::new("/mnt/d/PythonTools/workout_app/database.db");
    if !real_flask_db.exists() {
        return;
    }
    let before_mtime = std::fs::metadata(real_flask_db)
        .unwrap()
        .modified()
        .unwrap();
    let target = db::open_in_memory().unwrap();
    let anchor = NaiveDate::from_ymd_opt(2027, 1, 1).unwrap();
    let report = importer::import_flask_db(real_flask_db, &target, anchor).unwrap();
    let after_mtime = std::fs::metadata(real_flask_db)
        .unwrap()
        .modified()
        .unwrap();

    assert_eq!(before_mtime, after_mtime);
    assert_eq!(report.old.exercises, report.new.exercises);
    assert_eq!(report.old.templates, report.new.templates);
    assert_eq!(report.old.template_items, report.new.template_items);
    assert_eq!(report.old.week_plans, report.new.week_plan_days);
    assert_eq!(report.weighted_mapped_to_reps, 5);
    assert_eq!(report.new.exercises, 41);
    assert_eq!(report.new.templates, 2);
    assert_eq!(report.new.template_items, 16);
    assert_eq!(report.new.week_plan_items, 25); // Mon(A:9) + Wed(B:7) + Fri(A:9)
}

#[test]
fn editing_plan_and_exercise_never_mutates_session_history() {
    let conn = db::open_in_memory().unwrap();

    let ex = queries::create_exercise(
        &conn,
        &ExerciseInput {
            name: "Pull-ups".into(),
            exercise_type: "reps".into(),
            muscle_group: Some("Back".into()),
            notes: "Strict".into(),
        },
    )
    .unwrap();

    let monday = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();
    queries::save_week_plan(
        &conn,
        monday,
        &WeekPlanSaveInput {
            notes: "Week 1".into(),
            days: vec![WeekPlanDayInput {
                day_of_week: 0,
                label: "Pull Day".into(),
                source_template_id: None,
                items: vec![PlanItemInput {
                    exercise_id: ex.id,
                    section: "main".into(),
                    target_sets: 4,
                    target_value: 8,
                    added_weight: 0.0,
                    rest_seconds: 90,
                    order_index: 0,
                }],
            }],
        },
    )
    .unwrap();

    let session = queries::start_session(
        &conn,
        &StartSessionInput {
            session_date: Some("2026-12-28".into()),
            template_id: None,
            freestyle: false,
            title: None,
        },
    )
    .unwrap();

    let st = queries::create_set(
        &conn,
        session.id,
        &CreateSetInput {
            session_exercise_id: Some(session.exercises[0].id),
            exercise_id: ex.id,
            section: "main".into(),
            set_number: None,
            target_value: None,
            target_added_weight: None,
            target_rest_seconds: None,
            value_done: 9,
            added_weight: 2.5,
            difficulty_note: "Clean".into(),
            rest_seconds: 90,
            completed: true,
        },
    )
    .unwrap();
    assert_eq!(st.target_value, 8);
    assert_eq!(st.exercise_name, "Pull-ups");

    queries::finish_session(
        &conn,
        session.id,
        &FinishSessionInput {
            notes: "Done".into(),
        },
    )
    .unwrap();

    // Now edit both the week plan target and rename the exercise!
    queries::update_exercise(
        &conn,
        ex.id,
        &ExerciseInput {
            name: "Strict Pull-ups".into(),
            exercise_type: "reps".into(),
            muscle_group: Some("Back".into()),
            notes: "Updated".into(),
        },
    )
    .unwrap();

    queries::save_week_plan(
        &conn,
        monday,
        &WeekPlanSaveInput {
            notes: "Edited".into(),
            days: vec![WeekPlanDayInput {
                day_of_week: 0,
                label: "Renamed Day".into(),
                source_template_id: None,
                items: vec![PlanItemInput {
                    exercise_id: ex.id,
                    section: "main".into(),
                    target_sets: 5,
                    target_value: 12,
                    added_weight: 5.0,
                    rest_seconds: 120,
                    order_index: 0,
                }],
            }],
        },
    )
    .unwrap();

    // Session history must still show original targets and name
    let reloaded = queries::get_session_detail(&conn, session.id).unwrap();
    assert_eq!(reloaded.title, "Pull Day");
    assert_eq!(reloaded.exercises[0].exercise_name, "Pull-ups");
    assert_eq!(reloaded.exercises[0].target_sets, 4);
    assert_eq!(reloaded.exercises[0].target_value, 8);
    assert_eq!(reloaded.exercises[0].target_rest_seconds, 90);
    assert_eq!(reloaded.exercises[0].sets[0].exercise_name, "Pull-ups");
    assert_eq!(reloaded.exercises[0].sets[0].target_value, 8);
    assert_eq!(reloaded.exercises[0].sets[0].value_done, 9);

    // Deleting an exercise used in history must return Conflict
    assert!(matches!(
        queries::delete_exercise(&conn, ex.id),
        Err(queries::AppError::Conflict(_))
    ));
}

#[test]
fn copy_previous_week_shows_actuals_and_export_import_roundtrips() {
    let conn = db::open_in_memory().unwrap();
    let ex = queries::create_exercise(
        &conn,
        &ExerciseInput {
            name: "Push-ups".into(),
            exercise_type: "reps".into(),
            muscle_group: Some("Chest".into()),
            notes: "".into(),
        },
    )
    .unwrap();

    let prev_mon = NaiveDate::from_ymd_opt(2026, 12, 21).unwrap();
    let this_mon = NaiveDate::from_ymd_opt(2026, 12, 28).unwrap();

    queries::save_week_plan(
        &conn,
        prev_mon,
        &WeekPlanSaveInput {
            notes: "Base week".into(),
            days: vec![WeekPlanDayInput {
                day_of_week: 0,
                label: "Push".into(),
                source_template_id: None,
                items: vec![PlanItemInput {
                    exercise_id: ex.id,
                    section: "main".into(),
                    target_sets: 3,
                    target_value: 15,
                    added_weight: 0.0,
                    rest_seconds: 60,
                    order_index: 0,
                }],
            }],
        },
    )
    .unwrap();

    let s = queries::start_session(
        &conn,
        &StartSessionInput {
            session_date: Some("2026-12-21".into()),
            template_id: None,
            freestyle: false,
            title: None,
        },
    )
    .unwrap();
    queries::create_set(
        &conn,
        s.id,
        &CreateSetInput {
            session_exercise_id: Some(s.exercises[0].id),
            exercise_id: ex.id,
            section: "main".into(),
            set_number: None,
            target_value: None,
            target_added_weight: None,
            target_rest_seconds: None,
            value_done: 18,
            added_weight: 0.0,
            difficulty_note: "".into(),
            rest_seconds: 60,
            completed: true,
        },
    )
    .unwrap();
    queries::finish_session(&conn, s.id, &FinishSessionInput { notes: "".into() }).unwrap();

    // Copy previous week into this week
    let copied = queries::copy_previous_week(
        &conn,
        this_mon,
        &CopyWeekInput {
            source_week_start: None,
            overwrite: false,
        },
    )
    .unwrap();
    assert_eq!(copied.week_start, "2026-12-28");
    assert_eq!(copied.days[0].items.len(), 1);
    let actual = copied.days[0].items[0].last_actual.as_ref().unwrap();
    assert_eq!(actual.best_value, 18);
    assert_eq!(actual.session_date, "2026-12-21");

    // Progress & weekly counts
    let prog = queries::get_exercise_progress(&conn, ex.id, "main").unwrap();
    assert_eq!(prog.all_time_pr, Some(18));
    assert_eq!(prog.points[0].total_value, 18);
    let weekly = queries::get_weekly_session_counts(&conn).unwrap();
    assert_eq!(weekly.len(), 1);
    assert_eq!(weekly[0].completed_sessions, 1);

    // Bodyweight upsert
    queries::upsert_bodyweight(
        &conn,
        &BodyweightInput {
            log_date: "2026-12-21".into(),
            weight_kg: 72.5,
            notes: "am".into(),
        },
    )
    .unwrap();
    queries::upsert_bodyweight(
        &conn,
        &BodyweightInput {
            log_date: "2026-12-21".into(),
            weight_kg: 72.1,
            notes: "updated".into(),
        },
    )
    .unwrap();
    let bws = queries::list_bodyweight_logs(&conn).unwrap();
    assert_eq!(bws.len(), 1);
    assert!((bws[0].weight_kg - 72.1).abs() < 1e-6);

    // Export / Import round-trip
    let bundle = queries::export_all_json(&conn).unwrap();
    let json_text = serde_json::to_string(&bundle).unwrap();
    let parsed: ExportBundle = serde_json::from_str(&json_text).unwrap();

    let fresh = db::open_in_memory().unwrap();
    let counts = queries::import_all_json(&fresh, &parsed).unwrap();
    assert_eq!(counts.exercises, 1);
    assert_eq!(counts.week_plans, 2);
    assert_eq!(counts.sessions, 1);
    assert_eq!(counts.session_sets, 1);
    assert_eq!(counts.bodyweight_logs, 1);
}

#[tokio::test]
async fn http_api_smoke_test() {
    let conn = db::open_in_memory().unwrap();
    let state = AppState {
        db: Arc::new(Mutex::new(conn)),
        db_path: ":memory:".into(),
        port: 5050,
    };
    let app = build_router(state);

    // Health
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let v: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(v["app"], "workout-rs");

    // Create exercise
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/exercises")
                .header("content-type", "application/json")
                .body(Body::from(
                    json!({
                        "name": "Hollow Body Hold",
                        "exercise_type": "time",
                        "muscle_group": "Core",
                        "notes": "Lower back flat"
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::CREATED);

    // Unknown API path returns JSON 404 (not index.html)
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/does-not-exist")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);

    // SPA fallback returns 200 HTML
    let res = app
        .oneshot(
            Request::builder()
                .uri("/planner")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}
