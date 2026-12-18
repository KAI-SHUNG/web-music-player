use crate::api::extract::AuthSession;
use crate::api::openapi::ApiDoc;
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::State;
use axum::Json;
use music_protocol::{MetaResponse, MinClientVersions};
use utoipa::OpenApi;

#[utoipa::path(
    get,
    path = "/api/v1/healthz",
    responses((status = 200, description = "Alive", body = String))
)]
pub async fn healthz() -> &'static str {
    "ok"
}

#[utoipa::path(
    get,
    path = "/api/v1/readyz",
    responses(
        (status = 200, description = "Ready", body = String),
        (status = 503, description = "Unavailable")
    )
)]
pub async fn readyz(State(state): State<AppState>) -> Result<&'static str, AppError> {
    (state.db_ping)().await?;
    state.library.health_check().await?;
    Ok("ready")
}

#[utoipa::path(
    get,
    path = "/api/v1/meta",
    responses((status = 200, body = MetaResponse))
)]
pub async fn meta(State(state): State<AppState>) -> Json<MetaResponse> {
    Json(MetaResponse {
        name: "MusicPlayer".to_string(),
        server_version: env!("CARGO_PKG_VERSION").to_string(),
        api_version: 1,
        min_client_version: MinClientVersions {
            web: "1.0.0".to_string(),
            win: "1.0.0".to_string(),
        },
        features: vec![
            "covers".into(),
            "lyrics".into(),
            "sse".into(),
            "playback_state".into(),
            "range_stream".into(),
        ],
        supported_formats: state.supported_formats.clone(),
        server_time: state.clock.now(),
    })
}

pub async fn openapi_json(_auth: AuthSession) -> Json<utoipa::openapi::OpenApi> {
    Json(ApiDoc::openapi())
}
