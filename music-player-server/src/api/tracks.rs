use crate::api::extract::{AuthSession, NonApiSession};
use crate::error::AppError;
use crate::state::AppState;
use axum::extract::{Path, Query, State};
use axum::http::header::{ETAG, IF_NONE_MATCH};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use music_protocol::{RefreshSummary, Track, TrackId, TrackListResponse, TrackSort};
use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct ListTracksQuery {
    #[serde(default)]
    pub q: Option<String>,
    #[serde(default)]
    pub sort: Option<TrackSort>,
}

#[utoipa::path(
    get,
    path = "/api/v1/tracks",
    responses((status = 200, body = TrackListResponse))
)]
pub async fn list_tracks(
    State(state): State<AppState>,
    _auth: AuthSession,
    headers: HeaderMap,
    Query(query): Query<ListTracksQuery>,
) -> Result<Response, AppError> {
    let sort = query.sort.unwrap_or_default();
    let has_search = query
        .q
        .as_deref()
        .map(str::trim)
        .map(|s| !s.is_empty())
        .unwrap_or(false);

    let (lib_id, lib_rev) = state.library.library_meta().await?;
    let etag = format!("\"{lib_id}:{lib_rev}\"");

    if !has_search && sort == TrackSort::AddedAsc {
        if let Some(inm) = headers.get(IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
            if inm == etag {
                let mut resp = StatusCode::NOT_MODIFIED.into_response();
                attach_library_headers(resp.headers_mut(), &lib_id, lib_rev, &etag);
                return Ok(resp);
            }
        }
    }

    let list = state.library.list_tracks(query.q.as_deref(), sort).await?;
    let mut resp = Json(list).into_response();
    attach_library_headers(resp.headers_mut(), &lib_id, lib_rev, &etag);
    Ok(resp)
}

#[utoipa::path(
    get,
    path = "/api/v1/tracks/{id}",
    responses((status = 200, body = Track))
)]
pub async fn get_track(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<TrackId>,
) -> Result<Json<Track>, AppError> {
    let track = state.library.get_track(&id).await?;
    Ok(Json(track))
}

#[utoipa::path(
    post,
    path = "/api/v1/library/refresh",
    responses((status = 200, body = RefreshSummary))
)]
pub async fn refresh_library(
    State(state): State<AppState>,
    _auth: NonApiSession,
) -> Result<Json<RefreshSummary>, AppError> {
    let summary = state.library.refresh().await?;
    Ok(Json(summary))
}

fn attach_library_headers(headers: &mut HeaderMap, lib_id: &str, lib_rev: u64, etag: &str) {
    if let Ok(v) = HeaderValue::from_str(etag) {
        headers.insert(ETAG, v);
    }
    if let Ok(v) = HeaderValue::from_str(lib_id) {
        headers.insert("x-library-id", v);
    }
    if let Ok(v) = HeaderValue::from_str(&lib_rev.to_string()) {
        headers.insert("x-library-rev", v);
    }
}
