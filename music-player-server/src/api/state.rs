use crate::api::extract::AuthSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::State;
use axum::Json;
use music_protocol::{PlaybackStateDto, UpdatePlaybackStateRequest};

#[utoipa::path(
    get,
    path = "/api/v1/state",
    responses(
        (status = 200, body = PlaybackStateDto),
        (status = 404, description = "No saved state yet")
    )
)]
pub async fn get_state(
    State(state): State<AppState>,
    _auth: AuthSession,
) -> Result<Json<PlaybackStateDto>, AppError> {
    let saved = state
        .playback_state
        .get_state()
        .await?
        .ok_or_else(|| AppError::NotFound("no saved playback state".into()))?;
    Ok(Json(saved))
}

#[utoipa::path(
    put,
    path = "/api/v1/state",
    request_body = UpdatePlaybackStateRequest,
    responses((status = 200, body = PlaybackStateDto))
)]
pub async fn put_state(
    State(state): State<AppState>,
    AuthSession(session): AuthSession,
    Json(req): Json<UpdatePlaybackStateRequest>,
) -> Result<Json<PlaybackStateDto>, AppError> {
    let updated = state
        .playback_state
        .update_state(session.id, &session.name, req)
        .await?;
    Ok(Json(updated))
}
