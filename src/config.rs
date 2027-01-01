use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_PORT: u16 = 5050;
pub const APP_ID: &str = "workout-rs";

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub database: DatabaseConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    #[serde(default = "default_port")]
    pub port: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    #[serde(default = "default_linux_db_path")]
    pub linux_path: String,
    #[serde(default = "default_windows_db_path")]
    pub windows_path: String,
    /// Optional explicit backup directory; defaults to `<db_parent>/backups`.
    #[serde(default)]
    pub backup_dir: Option<String>,
    /// Number of daily backups to retain.
    #[serde(default = "default_backup_keep")]
    pub backup_keep: usize,
}

fn default_port() -> u16 {
    DEFAULT_PORT
}

fn default_linux_db_path() -> String {
    "/mnt/d/ToolData/workout/workout.db".to_string()
}

fn default_windows_db_path() -> String {
    r"D:\ToolData\workout\workout.db".to_string()
}

fn default_backup_keep() -> usize {
    14
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: default_port(),
        }
    }
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            linux_path: default_linux_db_path(),
            windows_path: default_windows_db_path(),
            backup_dir: None,
            backup_keep: default_backup_keep(),
        }
    }
}

impl AppConfig {
    pub fn default_data_dir() -> PathBuf {
        if let Ok(env_dir) = std::env::var("WORKOUT_DATA_DIR") {
            let trimmed = env_dir.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        if cfg!(windows) {
            PathBuf::from(r"D:\ToolData\workout")
        } else {
            PathBuf::from("/mnt/d/ToolData/workout")
        }
    }

    pub fn default_config_path() -> PathBuf {
        if let Ok(env_cfg) = std::env::var("WORKOUT_CONFIG") {
            let trimmed = env_cfg.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        Self::default_data_dir().join("config.toml")
    }

    pub fn load_or_default(config_path: &Path) -> Result<Self> {
        if !config_path.exists() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(config_path)
            .with_context(|| format!("Failed to read config file at {}", config_path.display()))?;
        let cfg: Self = toml::from_str(&raw)
            .with_context(|| format!("Failed to parse config file at {}", config_path.display()))?;
        Ok(cfg)
    }

    pub fn write_default_if_missing(config_path: &Path) -> Result<bool> {
        if config_path.exists() {
            return Ok(false);
        }
        let parent = config_path
            .parent()
            .context("Config path has no parent directory")?;
        if !parent.exists() {
            // Check that the mount/root exists before creating ToolData/workout
            ensure_parent_volume_exists(parent)?;
            fs::create_dir_all(parent).with_context(|| {
                format!("Failed to create config directory {}", parent.display())
            })?;
        }
        let toml_text = toml::to_string_pretty(&Self::default())
            .context("Failed to serialize default config")?;
        fs::write(config_path, toml_text)
            .with_context(|| format!("Failed to write config file at {}", config_path.display()))?;
        Ok(true)
    }

    pub fn db_path(&self) -> PathBuf {
        if let Ok(env_db) = std::env::var("WORKOUT_DB_PATH") {
            let trimmed = env_db.trim();
            if !trimmed.is_empty() {
                return PathBuf::from(trimmed);
            }
        }
        if cfg!(windows) {
            PathBuf::from(&self.database.windows_path)
        } else {
            PathBuf::from(&self.database.linux_path)
        }
    }

    pub fn backup_dir(&self, db_path: &Path) -> PathBuf {
        if let Some(ref custom) = self.database.backup_dir
            && !custom.trim().is_empty()
        {
            return PathBuf::from(custom.trim());
        }
        db_path
            .parent()
            .map(|p| p.join("backups"))
            .unwrap_or_else(|| PathBuf::from("backups"))
    }
}

/// Refuse to silently create `/mnt/d/ToolData/...` if `/mnt/d` is not mounted.
pub fn ensure_parent_volume_exists(dir: &Path) -> Result<()> {
    #[cfg(unix)]
    {
        let s = dir.to_string_lossy();
        if s.starts_with("/mnt/") {
            let parts: Vec<&str> = s.splitn(4, '/').collect();
            if parts.len() >= 3 {
                let mount_root = PathBuf::from(format!("/{}/{}", parts[1], parts[2]));
                if !mount_root.exists() {
                    bail!(
                        "Shared partition {} does not appear to be mounted.",
                        mount_root.display()
                    );
                }
            }
        }
    }
    #[cfg(windows)]
    {
        if let Some(prefix) = dir.components().next() {
            let root = PathBuf::from(prefix.as_os_str());
            if !root.exists() {
                bail!("Drive {} does not appear to be mounted.", root.display());
            }
        }
    }
    Ok(())
}
