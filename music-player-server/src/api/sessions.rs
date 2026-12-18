use crate::api::extract::NonApiSession;
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use music_protocol::{
    CreateTokenRequest, CreateTokenResponse, RenameSessionRequest, SessionId, SessionInfo,
    SessionListResponse,
};

#[utoipa::path(
    get,
    path = "/api/v1/sessions",
    responses((status = 200, body = SessionListResponse))
)]
pub async fn list_sessions(
    State(state): State<AppState>,
    NonApiSession(current): NonApiSession,
) -> Result<Json<SessionListResponse>, AppError> {
    let sessions = state.auth.list_sessions(current.id).await?;
    Ok(Json(SessionListResponse { sessions }))
}

#[utoipa::path(
    patch,
    path = "/api/v1/sessions/{id}",
    request_body = RenameSessionRequest,
    responses((status = 200, body = SessionInfo))
)]
pub async fn rename_session(
    State(state): State<AppState>,
    NonApiSession(current): NonApiSession,
    Path(id): Path<SessionId>,
    Json(req): Json<RenameSessionRequest>,
) -> Result<Json<SessionInfo>, AppError> {
    let updated = state.auth.rename_session(id, current.id, req).await?;
    Ok(Json(updated))
}

#[utoipa::path(
    delete,
    path = "/api/v1/sessions/{id}",
    responses((status = 204))
)]
pub async fn revoke_session(
    State(state): State<AppState>,
    NonApiSession(_current): NonApiSession,
    Path(id): Path<SessionId>,
) -> Result<StatusCode, AppError> {
    state.auth.revoke_session(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/tokens",
    request_body = CreateTokenRequest,
    responses((status = 201, body = CreateTokenResponse))
)]
pub async fn create_token(
    State(state): State<AppState>,
    NonApiSession(_current): NonApiSession,
    Json(req): Json<CreateTokenRequest>,
) -> Result<(StatusCode, Json<CreateTokenResponse>), AppError> {
    let created = state.auth.create_api_token(req).await?;
    Ok((StatusCode::CREATED, Json(created)))
}
