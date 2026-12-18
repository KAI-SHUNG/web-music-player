pub mod auth;
pub mod events;
pub mod extract;
pub mod media;
pub mod openapi;
pub mod sessions;
pub mod settings;
pub mod state;
pub mod system;
pub mod tracks;

use crate::state::AppState;
use axum::routing::{delete, get, patch, post};
use axum::Router;
use std::time::Duration;
use tower_http::compression::CompressionLayer;
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::timeout::TimeoutLayer;

pub fn api_router(state: AppState, request_timeout_secs: u64, max_body_bytes: usize) -> Router {
    let json_routes = Router::new()
        .route("/healthz", get(system::healthz))
        .route("/readyz", get(system::readyz))
        .route("/meta", get(system::meta))
        .route("/openapi.json", get(system::openapi_json))
        .route("/auth/login", post(auth::login))
        .route("/auth/session", get(auth::session))
        .route("/auth/logout", post(auth::logout))
        .route("/media/token", post(auth::issue_media_token))
        .route("/sessions", get(sessions::list_sessions))
        .route("/sessions/{id}", patch(sessions::rename_session))
        .route("/sessions/{id}", delete(sessions::revoke_session))
        .route("/tokens", post(sessions::create_token))
        .route("/tracks", get(tracks::list_tracks))
        .route("/tracks/{id}", get(tracks::get_track))
        .route("/library/refresh", post(tracks::refresh_library))
        .route(
            "/tracks/{id}/lyrics",
            get(media::get_lyrics).head(media::head_lyrics),
        )
        .route("/state", get(state::get_state).put(state::put_state))
        .route("/events/ticket", post(events::issue_ticket))
        .route(
            "/settings",
            get(settings::get_settings).patch(settings::patch_settings),
        )
        .layer(CompressionLayer::new())
        .layer(TimeoutLayer::with_status_code(
            axum::http::StatusCode::REQUEST_TIMEOUT,
            Duration::from_secs(request_timeout_secs),
        ))
        .layer(RequestBodyLimitLayer::new(max_body_bytes));

    // Streaming audio & raster covers bypass compression and short timeout.
    let media_routes = Router::new()
        .route(
            "/tracks/{id}/stream",
            get(media::stream_audio).head(media::head_audio),
        )
        .route(
            "/tracks/{id}/cover",
            get(media::get_cover).head(media::head_cover),
        );

    // SSE long-lived connection bypasses compression and timeout.
    let sse_routes = Router::new().route("/events", get(events::sse_events));

    Router::new()
        .merge(json_routes)
        .merge(media_routes)
        .merge(sse_routes)
        .with_state(state)
}
