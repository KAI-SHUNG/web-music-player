use crate::error::AppError;
use crate::state::AppState;
use crate::store::traits::StoredSession;
use axum::extract::FromRequestParts;
use axum::http::header::{AUTHORIZATION, CONTENT_RANGE, RETRY_AFTER};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use music_protocol::{DeviceKind, ErrorEnvelope, SessionId};

/// Authenticated bearer session (allows both interactive sessions and read-only API tokens).
#[derive(Debug, Clone)]
pub struct AuthSession(pub StoredSession);

/// Authenticated interactive session (rejects read-only `api` tokens with 403).
#[derive(Debug, Clone)]
pub struct NonApiSession(pub StoredSession);

/// Authenticated media access: accepts `Authorization: Bearer <mp_s_|mp_a_>` OR `?mt=<mp_m_>`.
/// Explicitly rejects long-lived `mp_s_` / `mp_a_` tokens in URL query strings.
#[derive(Debug, Clone)]
pub struct MediaAuth {
    pub session_id: SessionId,
}

pub fn extract_bearer_header(parts: &Parts) -> Option<&str> {
    let raw = parts.headers.get(AUTHORIZATION)?.to_str().ok()?;
    let prefix = raw.get(..7)?;
    if prefix.eq_ignore_ascii_case("bearer ") {
        Some(raw[7..].trim())
    } else {
        None
    }
}

pub fn extract_query_param(parts: &Parts, key: &str) -> Option<String> {
    let query = parts.uri.query()?;
    for pair in query.split('&') {
        let (k, v) = pair.split_once('=')?;
        if k == key {
            return Some(percent_decode(v));
        }
    }
    None
}

pub fn extract_client_ip(parts: &Parts) -> Option<String> {
    if let Some(xff) = parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
    {
        if let Some(first) = xff.split(',').next().map(str::trim).filter(|s| !s.is_empty()) {
            return Some(first.to_string());
        }
    }
    None
}

impl FromRequestParts<AppState> for AuthSession {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = extract_bearer_header(parts).ok_or(AppError::Unauthorized)?;
        // Reject media-only short tickets on non-media endpoints with 403
        if token.starts_with(crate::security::media_ticket::MEDIA_TOKEN_PREFIX) {
            return Err(AppError::Forbidden(
                "media token is restricted to stream and cover endpoints".into(),
            ));
        }
        let ip = extract_client_ip(parts);
        let session = state
            .auth
            .authenticate_bearer(token, ip.as_deref())
            .await?;
        Ok(AuthSession(session))
    }
}

impl FromRequestParts<AppState> for NonApiSession {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let AuthSession(session) = AuthSession::from_request_parts(parts, state).await?;
        if session.kind == DeviceKind::Api {
            return Err(AppError::Forbidden(
                "read-only API token cannot access this endpoint".into(),
            ));
        }
        Ok(NonApiSession(session))
    }
}

impl FromRequestParts<AppState> for MediaAuth {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if let Some(bearer) = extract_bearer_header(parts) {
            if bearer.starts_with(crate::security::media_ticket::MEDIA_TOKEN_PREFIX) {
                let sid = state.auth.verify_media_token(bearer)?;
                return Ok(MediaAuth { session_id: sid });
            }
            let ip = extract_client_ip(parts);
            let session = state
                .auth
                .authenticate_bearer(bearer, ip.as_deref())
                .await?;
            return Ok(MediaAuth {
                session_id: session.id,
            });
        }

        if let Some(mt) = extract_query_param(parts, "mt") {
            // Never accept long-lived session or API tokens in query strings.
            if !mt.starts_with(crate::security::media_ticket::MEDIA_TOKEN_PREFIX) {
                return Err(AppError::Forbidden(
                    "only scoped media tokens (mp_m_) are allowed in query parameters".into(),
                ));
            }
            let sid = state.auth.verify_media_token(&mt)?;
            return Ok(MediaAuth { session_id: sid });
        }

        Err(AppError::Unauthorized)
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        let code = self.error_code();
        match self {
            AppError::RangeNotSatisfiable { total_size } => {
                let env = ErrorEnvelope::new(code, "请求的字节范围超出文件大小");
                let mut resp = (StatusCode::RANGE_NOT_SATISFIABLE, Json(env)).into_response();
                if let Ok(val) = HeaderValue::from_str(&format!("bytes */{total_size}")) {
                    resp.headers_mut().insert(CONTENT_RANGE, val);
                }
                resp
            }
            AppError::RateLimited { retry_after_secs } => {
                let env = ErrorEnvelope::new(code, "尝试次数过多，请稍后再试");
                let mut resp = (StatusCode::TOO_MANY_REQUESTS, Json(env)).into_response();
                if let Ok(val) = HeaderValue::from_str(&retry_after_secs.to_string()) {
                    resp.headers_mut().insert(RETRY_AFTER, val);
                }
                resp
            }
            AppError::Validation(ve) => {
                let env = ErrorEnvelope::new(code, ve.message.clone()).with_details(ve.to_details());
                (StatusCode::UNPROCESSABLE_ENTITY, Json(env)).into_response()
            }
            AppError::Internal(detail) => {
                tracing::error!(error = %detail, "internal server error");
                let env = ErrorEnvelope::new(code, "服务器内部错误");
                (StatusCode::INTERNAL_SERVER_ERROR, Json(env)).into_response()
            }
            other => {
                let status = match &other {
                    AppError::BadRequest(_) => StatusCode::BAD_REQUEST,
                    AppError::Unauthorized | AppError::InvalidPassword => StatusCode::UNAUTHORIZED,
                    AppError::Forbidden(_) => StatusCode::FORBIDDEN,
                    AppError::NotFound(_)
                    | AppError::TrackNotFound(_)
                    | AppError::LyricsNotFound(_) => StatusCode::NOT_FOUND,
                    AppError::Unavailable(_) => StatusCode::SERVICE_UNAVAILABLE,
                    _ => StatusCode::INTERNAL_SERVER_ERROR,
                };
                let env = ErrorEnvelope::new(code, other.to_string());
                (status, Json(env)).into_response()
            }
        }
    }
}

fn percent_decode(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (from_hex(bytes[i + 1]), from_hex(bytes[i + 2])) {
                out.push((h << 4) | l);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}
