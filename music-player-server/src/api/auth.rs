use crate::api::extract::{extract_client_ip, AuthSession};
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::State;
use axum::http::request::Parts;
use axum::http::StatusCode;
use axum::Json;
use music_protocol::{LoginRequest, LoginResponse, MediaTokenResponse, SessionInfo};

#[utoipa::path(
    post,
    path = "/api/v1/auth/login",
    request_body = LoginRequest,
    responses(
        (status = 200, body = LoginResponse),
        (status = 401, description = "Invalid password"),
        (status = 429, description = "Rate limited")
    )
)]
pub async fn login(
    State(state): State<AppState>,
    parts: Parts,
    Json(req): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, AppError> {
    let ip = extract_client_ip(&parts);
    let resp = state.auth.login(req, ip.as_deref()).await?;
    Ok(Json(resp))
}

#[utoipa::path(
    get,
    path = "/api/v1/auth/session",
    responses((status = 200, body = SessionInfo))
)]
pub async fn session(
    State(state): State<AppState>,
    AuthSession(stored): AuthSession,
) -> Json<SessionInfo> {
    Json(state.auth.session_info(&stored))
}

#[utoipa::path(
    post,
    path = "/api/v1/auth/logout",
    responses((status = 204))
)]
pub async fn logout(
    State(state): State<AppState>,
    AuthSession(stored): AuthSession,
) -> Result<StatusCode, AppError> {
    state.auth.logout(stored.id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post,
    path = "/api/v1/media/token",
    responses((status = 200, body = MediaTokenResponse))
)]
pub async fn issue_media_token(
    State(state): State<AppState>,
    AuthSession(stored): AuthSession,
) -> Result<Json<MediaTokenResponse>, AppError> {
    let resp = state
        .auth
        .issue_media_token_for_session(stored.id, stored.password_epoch)?;
    Ok(Json(resp))
}
