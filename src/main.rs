use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use workout_rs::api::{AppState, build_router};
use workout_rs::config::{APP_ID, AppConfig};
use workout_rs::db;
use workout_rs::importer;
use workout_rs::queries::today_date;

#[derive(Parser, Debug)]
#[command(name = "workout-rs", about = "Single-user bodyweight workout tracker")]
struct Cli {
    /// Create a new database file (and default config if missing).
    #[arg(long)]
    init: bool,

    /// Do not open the default browser on startup.
    #[arg(long)]
    no_browser: bool,

    /// Override server port from config.
    #[arg(long)]
    port: Option<u16>,

    /// Override database file path from config.
    #[arg(long)]
    db: Option<PathBuf>,

    /// Override config file path.
    #[arg(long)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand, Debug)]
enum Commands {
    /// Import data from the existing Flask SQLite database (read-only).
    ImportFlask {
        /// Path to Flask database.db (never modified).
        flask_db: PathBuf,
    },
}

#[tokio::main]
async fn main() {
    if let Err(err) = run().await {
        eprintln!("Error: {err:#}");
        std::process::exit(1);
    }
}

async fn run() -> Result<()> {
    let cli = Cli::parse();
    let config_path = cli.config.unwrap_or_else(AppConfig::default_config_path);

    if cli.init {
        if AppConfig::write_default_if_missing(&config_path)? {
            println!("Created default config at {}", config_path.display());
        } else {
            println!("Using existing config at {}", config_path.display());
        }
    }

    let cfg = AppConfig::load_or_default(&config_path)?;
    let db_path = cli.db.unwrap_or_else(|| cfg.db_path());
    let port = cli.port.unwrap_or(cfg.server.port);

    if let Some(Commands::ImportFlask { flask_db }) = cli.command {
        let conn = if cli.init {
            let (c, created) = db::init_database(&db_path)?;
            if created {
                println!("Initialized database at {}", db_path.display());
            }
            c
        } else {
            db::open_existing(&db_path)?
        };
        let report = importer::import_flask_db(&flask_db, &conn, today_date())?;
        report.print();
        return Ok(());
    }

    if cli.init {
        let (_conn, created) = db::init_database(&db_path)?;
        if created {
            println!("Initialized database at {}", db_path.display());
        } else {
            println!(
                "Database already exists at {} (migrations checked, no data overwritten).",
                db_path.display()
            );
        }
        return Ok(());
    }

    let url = format!("http://127.0.0.1:{port}");

    // If our server is already running on this port, just open the browser and exit.
    if is_already_running(port) {
        println!("Workout tracker is already running at {url}");
        if !cli.no_browser {
            let _ = open::that(&url);
        }
        return Ok(());
    }

    let conn = db::open_existing(&db_path)?;

    // Daily backup on first start of each day (keep last N backups).
    let backup_dir = cfg.backup_dir(&db_path);
    match db::backup_daily_if_needed(&conn, &backup_dir, today_date(), cfg.database.backup_keep) {
        Ok(Some(path)) => println!("Daily backup created: {}", path.display()),
        Ok(None) => {}
        Err(e) => eprintln!("Warning: failed to create daily backup: {e:#}"),
    }

    let state = AppState {
        db: Arc::new(Mutex::new(conn)),
        db_path: db_path.display().to_string(),
        port,
    };
    let router = build_router(state);

    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(addr).await.with_context(|| {
        format!("Failed to bind to {addr} (is another process using port {port}?)")
    })?;

    println!("Workout Tracker running at {url}");
    println!("Database: {}", db_path.display());
    println!("Press Ctrl+C to stop.");

    if !cli.no_browser {
        let open_url = url.clone();
        std::thread::spawn(move || {
            let _ = open::that(open_url);
        });
    }

    axum::serve(listener, router)
        .with_graceful_shutdown(shutdown_signal())
        .await
        .context("HTTP server error")?;

    Ok(())
}

fn is_already_running(port: u16) -> bool {
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let Ok(mut stream) = TcpStream::connect_timeout(&addr, Duration::from_millis(250)) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(400)));
    let req =
        format!("GET /api/health HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = String::new();
    if stream.read_to_string(&mut buf).is_err() {
        return false;
    }
    buf.contains(&format!("\"app\":\"{APP_ID}\""))
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    println!("\nShutting down...");
}
