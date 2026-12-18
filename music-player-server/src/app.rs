use crate::api::api_router;
use crate::clock::Clock;
use crate::config::Config;
use crate::error::AppError;
use crate::events::{EventHub, SseTicketStore};
use crate::media::{FsAudioReader, FsCoverStore, FsLyricReader, FsMediaScanner, ScannerConfig};
use crate::security::media_ticket::MediaTicketSigner;
use crate::service::{AuthService, LibraryService, MediaService, SettingsService, StateService};
use crate::state::AppState;
use crate::store::SqliteStore;
use axum::http::header::{
    ACCEPT_RANGES, AUTHORIZATION, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    IF_NONE_MATCH, IF_RANGE, RANGE, RETRY_AFTER,
};
use axum::http::{HeaderName, HeaderValue, Method};
use axum::Router;
use futures::FutureExt;
use std::path::PathBuf;
use std::sync::Arc;
use tower_http::cors::{AllowOrigin, CorsLayer};

pub async fn build_state(
    cfg: &Config,
    clock: Arc<dyn Clock>,
    run_migrations: bool,
) -> Result<AppState, AppError> {
    cfg.validate()?;

    let canonical_music_dir = std::fs::canonicalize(&cfg.library.music_dir)
        .map_err(|e| AppError::Unavailable(format!("cannot resolve music_dir: {e}")))?;

    let lyrics_candidate = cfg
        .library
        .lyrics_dir
        .clone()
        .unwrap_or_else(|| canonical_music_dir.join("Lyrics"));
    let canonical_lyrics_dir = std::fs::canonicalize(&lyrics_candidate)
        .ok()
        .filter(|p| p.is_dir());

    let canonical_covers_dir = cfg
        .library
        .covers_dir
        .as_ref()
        .filter(|p| !p.as_os_str().is_empty())
        .and_then(|p| std::fs::canonicalize(p).ok())
        .filter(|p| p.is_dir());

    std::fs::create_dir_all(&cfg.storage.data_dir)
        .map_err(|e| AppError::Internal(format!("create data_dir failed: {e}")))?;

    let db_path = cfg.storage.data_dir.join("music.db");
    let store = Arc::new(SqliteStore::open(&db_path, run_migrations).await?);

    let secret_path = cfg.storage.data_dir.join("secret.key");
    let signer = MediaTicketSigner::load_or_create(&secret_path)?;

    let hub = EventHub::new(1024);
    let sse_tickets = Arc::new(SseTicketStore::default());

    let allowed_formats = cfg.library.allowed_formats();
    let mut supported_formats: Vec<_> = allowed_formats.iter().copied().collect();
    supported_formats.sort_by_key(|f| f.as_str());

    let scanner = Arc::new(FsMediaScanner::new(ScannerConfig {
        canonical_music_dir: canonical_music_dir.clone(),
        canonical_lyrics_dir: canonical_lyrics_dir.clone(),
        canonical_covers_dir: canonical_covers_dir.clone(),
        recursive: cfg.library.recursive,
        allowed_formats,
    }));

    let audio_reader = Arc::new(FsAudioReader::new(
        canonical_music_dir.clone(),
        cfg.library.recursive,
    ));

    let covers_cache_dir: PathBuf = cfg.storage.data_dir.join("covers");
    let cover_store = Arc::new(FsCoverStore::new(
        canonical_music_dir.clone(),
        canonical_covers_dir,
        covers_cache_dir,
        cfg.library.recursive,
        cfg.storage.cover_jpeg_quality,
    ));

    let lyric_reader = Arc::new(FsLyricReader::new(
        canonical_music_dir,
        canonical_lyrics_dir,
        cfg.library.recursive,
    ));

    let auth = Arc::new(
        AuthService::new(
            store.clone(),
            store.clone(),
            clock.clone(),
            hub.clone(),
            cfg.auth.password_hash.clone(),
            cfg.auth.session_ttl_days,
            cfg.auth.media_token_ttl_secs,
            signer,
            cfg.auth.login_max_failures,
            cfg.auth.login_window_secs,
        )
        .await?,
    );

    let library = Arc::new(LibraryService::new(
        store.clone(),
        store.clone(),
        scanner,
        cover_store.clone(),
        clock.clone(),
        hub.clone(),
    ));

    let media = Arc::new(MediaService::new(
        store.clone(),
        audio_reader,
        cover_store,
        lyric_reader,
    ));

    let playback_state = Arc::new(StateService::new(store.clone(), clock.clone(), hub.clone()));
    let settings = Arc::new(SettingsService::new(store.clone(), clock.clone()));

    let store_ping = store.clone();
    let db_ping = Arc::new(move || {
        let s = store_ping.clone();
        async move { s.ping().await }.boxed()
    });

    if cfg.library.scan_on_startup {
        let _ = library.refresh().await?;
    }

    Ok(AppState {
        auth,
        library,
        media,
        playback_state,
        settings,
        hub,
        sse_tickets,
        clock,
        supported_formats,
        db_ping,
    })
}

pub fn build_router(cfg: &Config, state: AppState) -> Router {
    let api = api_router(
        state,
        cfg.server.request_timeout_secs,
        cfg.server.max_body_bytes,
    );

    let mut router = Router::new().nest("/api/v1", api);

    if !cfg.cors.allowed_origins.is_empty() {
        let origins: Vec<HeaderValue> = cfg
            .cors
            .allowed_origins
            .iter()
            .filter_map(|o| HeaderValue::from_str(o).ok())
            .collect();
        let cors = CorsLayer::new()
            .allow_origin(AllowOrigin::list(origins))
            .allow_methods([
                Method::GET,
                Method::HEAD,
                Method::POST,
                Method::PUT,
                Method::PATCH,
                Method::DELETE,
                Method::OPTIONS,
            ])
            .allow_headers([
                AUTHORIZATION,
                CONTENT_TYPE,
                RANGE,
                IF_NONE_MATCH,
                IF_RANGE,
            ])
            .expose_headers([
                ETAG,
                CONTENT_RANGE,
                ACCEPT_RANGES,
                CONTENT_LENGTH,
                RETRY_AFTER,
                HeaderName::from_static("x-library-id"),
                HeaderName::from_static("x-library-rev"),
            ]);
        router = router.layer(cors);
    }

    router
}
