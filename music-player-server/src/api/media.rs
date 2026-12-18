use crate::api::extract::{AuthSession, MediaAuth};
use crate::domain::range::ByteRange;
use crate::error::AppError;
use crate::state::AppState;
use axum::body::Body;
use axum::extract::{Path, Query, State};
use axum::http::header::{
    ACCEPT_RANGES, CACHE_CONTROL, CONTENT_LENGTH, CONTENT_RANGE, CONTENT_TYPE, ETAG,
    IF_NONE_MATCH, IF_RANGE, RANGE,
};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use music_protocol::{CoverSize, LyricResponse, TrackId};
use serde::Deserialize;
use std::io::SeekFrom;
use tokio::io::{AsyncReadExt, AsyncSeekExt};
use tokio_util::io::ReaderStream;

const STREAM_CHUNK_BYTES: usize = 64 * 1024;

#[derive(Debug, Deserialize)]
pub struct CoverQuery {
    #[serde(default)]
    pub size: Option<u16>,
}

#[derive(Debug, Deserialize)]
pub struct LyricsQuery {
    #[serde(default)]
    pub format: Option<String>,
}

pub async fn stream_audio(
    State(state): State<AppState>,
    _auth: MediaAuth,
    Path(id): Path<TrackId>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    serve_audio(state, id, headers, false).await
}

pub async fn head_audio(
    State(state): State<AppState>,
    _auth: MediaAuth,
    Path(id): Path<TrackId>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    serve_audio(state, id, headers, true).await
}

async fn serve_audio(
    state: AppState,
    id: TrackId,
    headers: HeaderMap,
    is_head: bool,
) -> Result<Response, AppError> {
    let range_hdr = headers.get(RANGE).and_then(|v| v.to_str().ok());
    let if_range = headers.get(IF_RANGE).and_then(|v| v.to_str().ok());

    let prepared = state
        .media
        .prepare_audio_stream(&id, range_hdr, if_range, is_head)
        .await?;

    let total_size = prepared.opened.file_size;
    let (status, start, length, content_range) = match prepared.range {
        ByteRange::Full => (StatusCode::OK, 0u64, total_size, None),
        ByteRange::Partial { start, end } => (
            StatusCode::PARTIAL_CONTENT,
            start,
            end - start + 1,
            Some(format!("bytes {start}-{end}/{total_size}")),
        ),
        ByteRange::Unsatisfiable => {
            return Err(AppError::RangeNotSatisfiable { total_size });
        }
    };

    let body = if is_head {
        Body::empty()
    } else {
        let mut file = prepared.opened.file;
        if start > 0 {
            file.seek(SeekFrom::Start(start))
                .await
                .map_err(|e| AppError::Internal(format!("audio seek failed: {e}")))?;
        }
        let limited = file.take(length);
        let stream = ReaderStream::with_capacity(limited, STREAM_CHUNK_BYTES);
        Body::from_stream(stream)
    };

    let mut resp = Response::new(body);
    *resp.status_mut() = status;
    let hdrs = resp.headers_mut();
    hdrs.insert(CONTENT_TYPE, HeaderValue::from_static(prepared.content_type));
    hdrs.insert(ACCEPT_RANGES, HeaderValue::from_static("bytes"));
    hdrs.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=3600"),
    );
    hdrs.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(v) = HeaderValue::from_str(&length.to_string()) {
        hdrs.insert(CONTENT_LENGTH, v);
    }
    if let Ok(v) = HeaderValue::from_str(&prepared.etag) {
        hdrs.insert(ETAG, v);
    }
    if let Some(cr) = content_range {
        if let Ok(v) = HeaderValue::from_str(&cr) {
            hdrs.insert(CONTENT_RANGE, v);
        }
    }
    Ok(resp)
}

pub async fn get_cover(
    State(state): State<AppState>,
    _auth: MediaAuth,
    Path(id): Path<TrackId>,
    Query(query): Query<CoverQuery>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    serve_cover(state, id, query, headers, false).await
}

pub async fn head_cover(
    State(state): State<AppState>,
    _auth: MediaAuth,
    Path(id): Path<TrackId>,
    Query(query): Query<CoverQuery>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    serve_cover(state, id, query, headers, true).await
}

async fn serve_cover(
    state: AppState,
    id: TrackId,
    query: CoverQuery,
    headers: HeaderMap,
    is_head: bool,
) -> Result<Response, AppError> {
    let size = match query.size {
        None => CoverSize::Large,
        Some(px) => CoverSize::from_px(px)
            .ok_or_else(|| AppError::BadRequest("cover size must be 96, 256, or 512".into()))?,
    };

    let cover = state.media.load_cover(&id, size).await?;

    if let Some(inm) = headers.get(IF_NONE_MATCH).and_then(|v| v.to_str().ok()) {
        if inm == cover.etag {
            let mut resp = StatusCode::NOT_MODIFIED.into_response();
            if let Ok(v) = HeaderValue::from_str(&cover.etag) {
                resp.headers_mut().insert(ETAG, v);
            }
            return Ok(resp);
        }
    }

    let len = cover.bytes.len();
    let body = if is_head {
        Body::empty()
    } else {
        Body::from(cover.bytes)
    };
    let mut resp = Response::new(body);
    let hdrs = resp.headers_mut();
    hdrs.insert(CONTENT_TYPE, HeaderValue::from_static(cover.content_type));
    hdrs.insert(
        CACHE_CONTROL,
        HeaderValue::from_static("private, max-age=86400"),
    );
    hdrs.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    if let Ok(v) = HeaderValue::from_str(&len.to_string()) {
        hdrs.insert(CONTENT_LENGTH, v);
    }
    if let Ok(v) = HeaderValue::from_str(&cover.etag) {
        hdrs.insert(ETAG, v);
    }
    Ok(resp)
}

#[utoipa::path(
    get,
    path = "/api/v1/tracks/{id}/lyrics",
    responses(
        (status = 200, body = LyricResponse),
        (status = 404, description = "No lyrics")
    )
)]
pub async fn get_lyrics(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<TrackId>,
    Query(query): Query<LyricsQuery>,
) -> Result<Response, AppError> {
    let lyric = state.media.load_lyrics(&id).await?;
    if query.format.as_deref() == Some("raw") {
        let mut resp = Response::new(Body::from(lyric.raw_lrc));
        resp.headers_mut().insert(
            CONTENT_TYPE,
            HeaderValue::from_static("text/plain; charset=utf-8"),
        );
        return Ok(resp);
    }
    Ok(Json(lyric).into_response())
}

pub async fn head_lyrics(
    State(state): State<AppState>,
    _auth: AuthSession,
    Path(id): Path<TrackId>,
) -> Result<StatusCode, AppError> {
    let _ = state.media.load_lyrics(&id).await?;
    Ok(StatusCode::OK)
}
