use clap::Parser;
use music_player_server::api::openapi::ApiDoc;
use music_player_server::app::{build_router, build_state};
use music_player_server::cli::{Cli, Commands};
use music_player_server::clock::SystemClock;
use music_player_server::config::Config;
use music_player_server::security::password::hash_password;
use std::io::{self, BufRead};
use std::sync::Arc;
use tracing_subscriber::EnvFilter;
use utoipa::OpenApi;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    match cli.command {
        Commands::HashPassword { password } => {
            let pw = match password {
                Some(p) => p,
                None => {
                    eprint!("Enter password: ");
                    let mut line = String::new();
                    io::stdin().lock().read_line(&mut line)?;
                    line.trim_end_matches(&['\r', '\n'][..]).to_string()
                }
            };
            if pw.is_empty() {
                eprintln!("Password cannot be empty.");
                std::process::exit(1);
            }
            let hashed = hash_password(&pw)?;
            println!("{hashed}");
        }
        Commands::Openapi { out } => {
            let json = serde_json::to_string_pretty(&ApiDoc::openapi())?;
            if let Some(path) = out {
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&path, format!("{json}\n"))?;
                eprintln!("Wrote OpenAPI schema to {}", path.display());
            } else {
                println!("{json}");
            }
        }
        Commands::CheckConfig { config } => {
            let cfg = Config::load(config.as_deref())?;
            cfg.validate()?;
            println!(
                "Config OK: bind={}:{}, music_dir={}, recursive={}, data_dir={}",
                cfg.server.bind,
                cfg.server.port,
                cfg.library.music_dir.display(),
                cfg.library.recursive,
                cfg.storage.data_dir.display()
            );
        }
        Commands::Scan { config } => {
            let cfg = Config::load(config.as_deref())?;
            let state = build_state(&cfg, Arc::new(SystemClock), true).await?;
            let summary = state.library.refresh().await?;
            println!("{}", serde_json::to_string_pretty(&summary)?);
        }
        Commands::Serve {
            config,
            music_dir,
            lyrics_dir,
            data_dir,
            bind,
            port,
            no_migrate,
        } => {
            let mut cfg = Config::load(config.as_deref())?;
            if let Some(m) = music_dir {
                cfg.library.music_dir = m;
            }
            if let Some(l) = lyrics_dir {
                cfg.library.lyrics_dir = Some(l);
            }
            if let Some(d) = data_dir {
                cfg.storage.data_dir = d;
            }
            if let Some(b) = bind {
                cfg.server.bind = b;
            }
            if let Some(p) = port {
                cfg.server.port = p;
            }

            let filter = EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new(cfg.log.level.clone()));
            tracing_subscriber::fmt().with_env_filter(filter).init();

            let state = build_state(&cfg, Arc::new(SystemClock), !no_migrate).await?;
            let router = build_router(&cfg, state);

            let addr = format!("{}:{}", cfg.server.bind, cfg.server.port);
            let listener = tokio::net::TcpListener::bind(&addr).await?;
            tracing::info!(
                listen = %addr,
                music_dir = %cfg.library.music_dir.display(),
                recursive = cfg.library.recursive,
                "music-player-server listening"
            );

            axum::serve(listener, router)
                .with_graceful_shutdown(shutdown_signal())
                .await?;
        }
    }

    Ok(())
}

async fn shutdown_signal() {
    let _ = tokio::signal::ctrl_c().await;
    tracing::info!("shutdown signal received");
}
