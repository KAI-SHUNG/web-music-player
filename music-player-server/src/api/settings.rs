use crate::api::extract::{AuthSession, NonApiSession};
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::State;
use axum::Json;
use music_protocol::{PatchServerSettings, ServerSettings};

#[utoipa::path(
    get,
    path = "/api/v1/settings",
    responses((status = 200, body = ServerSettings))
)]
pub async fn get_settings(
    State(state): State<AppState>,
    _auth: AuthSession,
) -> Result<Json<ServerSettings>, AppError> {
    let s = state.settings.get_settings().await?;
    Ok(Json(s))
}

#[utoipa::path(
    patch,
    path = "/api/v1/settings",
    request_body = PatchServerSettings,
    responses((status = 200, body = ServerSettings))
)]
pub async fn patch_settings(
    State(state): State<AppState>,
    _auth: NonApiSession,
    Json(patch): Json<PatchServerSettings>,
) -> Result<Json<ServerSettings>, AppError> {
    let updated = state.settings.patch_settings(patch).await?;
    Ok(Json(updated))
}
