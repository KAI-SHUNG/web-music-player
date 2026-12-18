use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(name = "music-player-server", version, about = "MusicPlayer API & streaming server")]
pub struct Cli {
    #[command(subcommand)]
    pub command: Commands,
}

#[derive(Debug, Subcommand)]
pub enum Commands {
    /// Start the HTTP API & media streaming server
    Serve {
        #[arg(long)]
        config: Option<PathBuf>,
        #[arg(long)]
        music_dir: Option<PathBuf>,
        #[arg(long)]
        lyrics_dir: Option<PathBuf>,
        #[arg(long)]
        data_dir: Option<PathBuf>,
        #[arg(long)]
        bind: Option<String>,
        #[arg(long)]
        port: Option<u16>,
        #[arg(long, default_value_t = false)]
        no_migrate: bool,
    },
    /// Generate an Argon2id password hash from stdin or argument
    HashPassword {
        /// Optional password string (omit to read from stdin)
        #[arg(long)]
        password: Option<String>,
    },
    /// Export OpenAPI 3.1 JSON schema
    Openapi {
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate configuration file and print non-secret summary
    CheckConfig {
        #[arg(long)]
        config: Option<PathBuf>,
    },
    /// Trigger an immediate library scan
    Scan {
        #[arg(long)]
        config: Option<PathBuf>,
    },
}
