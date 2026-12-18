use crate::error::AppError;
use figment::providers::{Env, Format, Serialized, Toml};
use figment::Figment;
use music_protocol::AudioFormat;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub cors: CorsConfig,
    #[serde(default)]
    pub library: LibraryConfig,
    #[serde(default)]
    pub storage: StorageConfig,
    #[serde(default)]
    pub auth: AuthConfig,
    #[serde(default)]
    pub log: LogConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServerConfig {
    pub bind: String,
    pub port: u16,
    pub request_timeout_secs: u64,
    pub max_body_bytes: usize,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1".to_string(),
            port: 8081,
            request_timeout_secs: 30,
            max_body_bytes: 262_144,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CorsConfig {
    pub allowed_origins: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LibraryConfig {
    pub music_dir: PathBuf,
    pub lyrics_dir: Option<PathBuf>,
    pub covers_dir: Option<PathBuf>,
    /// Default false (matches legacy single-level scanning; opt-in recursive).
    pub recursive: bool,
    pub extensions: Vec<String>,
    pub scan_on_startup: bool,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            music_dir: PathBuf::new(),
            lyrics_dir: None,
            covers_dir: None,
            recursive: false,
            extensions: vec![
                "mp3".into(),
                "flac".into(),
                "m4a".into(),
                "ogg".into(),
                "opus".into(),
                "wav".into(),
            ],
            scan_on_startup: true,
        }
    }
}

impl LibraryConfig {
    pub fn allowed_formats(&self) -> HashSet<AudioFormat> {
        self.extensions
            .iter()
            .filter_map(|e| AudioFormat::from_extension(e))
            .collect()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub data_dir: PathBuf,
    pub cover_jpeg_quality: u8,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("./data"),
            cover_jpeg_quality: 85,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthConfig {
    pub password_hash: String,
    pub session_ttl_days: u64,
    pub media_token_ttl_secs: u64,
    pub login_max_failures: usize,
    pub login_window_secs: u64,
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            password_hash: String::new(),
            session_ttl_days: 90,
            media_token_ttl_secs: 14_400,
            login_max_failures: 10,
            login_window_secs: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogConfig {
    pub level: String,
    pub format: String,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: "info".to_string(),
            format: "text".to_string(),
        }
    }
}

impl Config {
    pub fn load(config_path: Option<&Path>) -> Result<Self, AppError> {
        let mut fig = Figment::from(Serialized::defaults(Config::default()));
        if let Some(path) = config_path {
            fig = fig.merge(Toml::file(path));
        }
        fig = fig.merge(Env::prefixed("MUSIC_SERVER_").split("__"));
        fig.extract()
            .map_err(|e| AppError::BadRequest(format!("config error: {e}")))
    }

    pub fn validate(&self) -> Result<(), AppError> {
        if self.library.music_dir.as_os_str().is_empty() {
            return Err(AppError::BadRequest(
                "library.music_dir is required".into(),
            ));
        }
        if !self.library.music_dir.is_dir() {
            return Err(AppError::BadRequest(format!(
                "library.music_dir does not exist or is not a directory: {}",
                self.library.music_dir.display()
            )));
        }
        if self.auth.password_hash.trim().is_empty() {
            return Err(AppError::BadRequest(
                "auth.password_hash is required; run `music-player-server hash-password`".into(),
            ));
        }
        crate::security::password::validate_password_hash_format(&self.auth.password_hash)?;
        Ok(())
    }
}
