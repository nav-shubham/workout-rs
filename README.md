# workout-rs

Single-user bodyweight workout tracker rewritten in **Rust + Axum + SQLite (`bundled`) + Svelte 5 + Vite + Tailwind CSS + uPlot**, embedded into a single offline binary per OS with `rust-embed`.

## Features

- **Today:** Today's workout grouped by Warmup / Main / Finisher with pre-filled targets, last performance beside each exercise, streak, completed workouts, bodyweight sparkline, and unfinished session resume.
- **Live Logger:** Click or press `Enter` to mark a set done; `ArrowUp`/`ArrowDown` adjusts reps or seconds (`Shift` for ±5); saves every set immediately to SQLite; resumes seamlessly after reload.
- **Rest Timer:** Timestamp-accurate (`Date.now()`) countdown that stays accurate in background tabs and reloads, with Web Audio chime, tab-title countdown, `-15s` / `+15s` / `+30s` / `Skip`, and mute toggle.
- **Planner:** Dated weekly plans (Mon–Sun) with edit & reorder, template stamping, and **Copy Previous Week** showing actuals beside targets; plus reusable **Templates** and searchable **Exercise Library** (`reps` / `time`).
- **Progress:** Per-exercise uPlot charts (best set, total reps/hold time, added weight, section filter), weekly sessions bar chart, and bodyweight trend.
- **History & Data:** View, edit, and delete past sessions (snapshots keep history immutable even when plans/exercises are edited) and full JSON export/import.

## Data & Config

Default shared-drive layout (override with `WORKOUT_DATA_DIR`, `WORKOUT_CONFIG`, or `WORKOUT_DB_PATH`):

- **Linux:** `/mnt/d/ToolData/workout/config.toml` & `/mnt/d/ToolData/workout/workout.db`
- **Windows:** `D:\ToolData\workout\config.toml` & `D:\ToolData\workout\workout.db`
- **Backups:** `<db_parent>/backups/workout-YYYY-MM-DD.db` on first start of each day (last 14 kept)
- SQLite uses default `DELETE` journal mode (not WAL), `PRAGMA foreign_keys = ON`, and versioned migrations.
- A new database is created **only** with `--init`. If the file is missing (e.g., partition unmounted), the app prints an error and exits.

## Usage

```bash
# 1. Create default config and new SQLite DB
workout-rs --init

# 2. (Optional) One-time read-only import from the old Flask database.db
workout-rs import-flask /mnt/d/PythonTools/workout_app/database.db

# 3. Start the server (listens on 127.0.0.1:<port>, opens browser; if already running, just opens browser)
workout-rs
```

CLI flags: `--init`, `--no-browser`, `--port <PORT>`, `--db <PATH>`, `--config <PATH>`.

## Development

```bash
# Frontend (Svelte 5 + Vite + Tailwind + uPlot)
cd web && npm install && npm run check && npm run build

# Backend (Rust + Axum + rusqlite)
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
cargo test
```

GitHub Actions builds the Svelte frontend, runs Rust checks/tests, and publishes Windows & Linux binaries (`workout-rs-windows-x86_64.exe`, `workout-rs-linux-x86_64`, `SHA256SUMS`) on `v*` tags.
