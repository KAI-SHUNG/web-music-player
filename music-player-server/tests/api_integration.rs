use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use http_body_util::BodyExt;
use music_player_server::api::openapi::ApiDoc;
use music_player_server::app::{build_router, build_state};
use music_player_server::clock::MockClock;
use music_player_server::config::Config;
use music_player_server::security::password::hash_password;
use music_protocol::{
    DeviceInfo, DeviceKind, LoginRequest, LoginResponse, LyricResponse, SseTicketResponse,
    Timestamp, TrackListResponse,
};
use std::sync::Arc;
use tempfile::tempdir;
use tower::ServiceExt;
use utoipa::OpenApi;

async fn setup_test_app() -> (
    axum::Router,
    tempfile::TempDir,
    Arc<MockClock>,
) {
    let dir = tempdir().unwrap();
    let music_dir = dir.path().join("Music");
    let lyrics_dir = music_dir.join("Lyrics");
    let sub_dir = music_dir.join("Subfolder");
    let data_dir = dir.path().join("data");
    std::fs::create_dir_all(&lyrics_dir).unwrap();
    std::fs::create_dir_all(&sub_dir).unwrap();

    // Sample audio bytes (non-empty deterministic payload for Range verification)
    let audio_bytes: Vec<u8> = (0..1024).map(|i| (i % 251) as u8).collect();
    std::fs::write(music_dir.join("晴天 - 周杰伦.mp3"), &audio_bytes).unwrap();
    // Nested file must be ignored when recursive = false (default)
    std::fs::write(sub_dir.join("nested.mp3"), &audio_bytes).unwrap();

    // GB18030-encoded lyric file with prefix match
    let (gb_lrc, _, _) = encoding_rs::GB18030.encode("[00:05.20]故事的小黄花\n");
    std::fs::write(lyrics_dir.join("晴天 - 周杰伦翻译版.lrc"), &gb_lrc).unwrap();

    let mut cfg = Config::default();
    cfg.library.music_dir = music_dir;
    cfg.library.recursive = false;
    cfg.storage.data_dir = data_dir;
    cfg.auth.password_hash = hash_password("test-pass-123").unwrap();
    cfg.auth.login_max_failures = 3;

    let clock = Arc::new(MockClock::new(
        Timestamp::from_second(1_765_000_000).unwrap(),
    ));
    let state = build_state(&cfg, clock.clone(), true).await.unwrap();
    let router = build_router(&cfg, state);
    (router, dir, clock)
}

async fn body_bytes(resp: axum::response::Response) -> Vec<u8> {
    resp.into_body().collect().await.unwrap().to_bytes().to_vec()
}

#[tokio::test]
async fn end_to_end_auth_media_ticket_range_cover_lyrics_and_revocation() {
    let (app, _dir, _clock) = setup_test_app().await;

    // 1. Public healthz & readyz
    let resp = app
        .clone()
        .oneshot(Request::get("/api/v1/readyz").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);

    // 2. Unauthenticated /tracks -> 401
    let resp = app
        .clone()
        .oneshot(Request::get("/api/v1/tracks").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::UNAUTHORIZED);

    // 3. Login with valid password
    let login_req = LoginRequest {
        password: "test-pass-123".into(),
        device: DeviceInfo {
            name: "iPhone PWA".into(),
            kind: DeviceKind::Web,
            platform: Some("iOS 19".into()),
        },
    };
    let resp = app
        .clone()
        .oneshot(
            Request::post("/api/v1/auth/login")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_vec(&login_req).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let login: LoginResponse = serde_json::from_slice(&body_bytes(resp).await).unwrap();
    assert!(login.token.starts_with("mp_s_"));
    assert!(login.media_token.token.starts_with("mp_m_"));

    // 4. Media ticket mp_m_ is FORBIDDEN on /tracks
    let resp = app
        .clone()
        .oneshot(
            Request::get("/api/v1/tracks")
                .header("authorization", format!("Bearer {}", login.media_token.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // 5. Fetch tracks with Bearer mp_s_; verify recursive=false ignored nested.mp3
    let resp = app
        .clone()
        .oneshot(
            Request::get("/api/v1/tracks")
                .header("authorization", format!("Bearer {}", login.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let list: TrackListResponse = serde_json::from_slice(&body_bytes(resp).await).unwrap();
    assert_eq!(list.total, 1);
    let track = &list.tracks[0];
    assert_eq!(track.file_name, "晴天 - 周杰伦.mp3");
    assert!(track.has_lyrics);

    // 6. Long-lived mp_s_ token is REJECTED in ?mt= query string
    let bad_stream = format!("/api/v1/tracks/{}/stream?mt={}", track.id, login.token);
    let resp = app
        .clone()
        .oneshot(Request::get(&bad_stream).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::FORBIDDEN);

    // 7. iOS CoreMedia Range: bytes=0-1 probe with ?mt=mp_m_ -> 206 Partial Content (2 bytes)
    let stream_url = format!(
        "/api/v1/tracks/{}/stream?mt={}",
        track.id, login.media_token.token
    );
    let resp = app
        .clone()
        .oneshot(
            Request::get(&stream_url)
                .header("range", "bytes=0-1")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::PARTIAL_CONTENT);
    assert_eq!(
        resp.headers().get("content-range").unwrap(),
        "bytes 0-1/1024"
    );
    assert_eq!(resp.headers().get("accept-ranges").unwrap(), "bytes");
    assert_eq!(body_bytes(resp).await, vec![0u8, 1u8]);

    // 8. Out-of-bounds range -> 416
    let resp = app
        .clone()
        .oneshot(
            Request::get(&stream_url)
                .header("range", "bytes=5000-6000")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::RANGE_NOT_SATISFIABLE);
    assert_eq!(resp.headers().get("content-range").unwrap(), "bytes */1024");

    // 9. HEAD stream -> 200 with empty body
    let resp = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::HEAD)
                .uri(&stream_url)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get("content-length").unwrap(), "1024");
    assert!(body_bytes(resp).await.is_empty());

    // 10. Cover endpoint returns 512x512 PNG default cover & honors If-None-Match 304
    let cover_url = format!(
        "/api/v1/tracks/{}/cover?size=512&mt={}",
        track.id, login.media_token.token
    );
    let resp = app
        .clone()
        .oneshot(Request::get(&cover_url).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(resp.headers().get("content-type").unwrap(), "image/png");
    let etag = resp.headers().get("etag").unwrap().to_str().unwrap().to_string();
    let png_bytes = body_bytes(resp).await;
    assert!(png_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));

    let resp_304 = app
        .clone()
        .oneshot(
            Request::get(&cover_url)
                .header("if-none-match", &etag)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp_304.status(), StatusCode::NOT_MODIFIED);

    // 11. Lyrics endpoint decodes GB18030 prefix-matched .lrc to UTF-8
    let resp = app
        .clone()
        .oneshot(
            Request::get(format!("/api/v1/tracks/{}/lyrics", track.id))
                .header("authorization", format!("Bearer {}", login.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let lyric: LyricResponse = serde_json::from_slice(&body_bytes(resp).await).unwrap();
    assert!(lyric.raw_lrc.contains("故事的小黄花"));

    // 12. SSE ticket issue
    let resp = app
        .clone()
        .oneshot(
            Request::post("/api/v1/events/ticket")
                .header("authorization", format!("Bearer {}", login.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    let ticket: SseTicketResponse = serde_json::from_slice(&body_bytes(resp).await).unwrap();
    assert!(ticket.ticket.starts_with("mp_t_"));

    // 13. Logout revokes BOTH mp_s_ AND its derived mp_m_ immediately
    let resp = app
        .clone()
        .oneshot(
            Request::post("/api/v1/auth/logout")
                .header("authorization", format!("Bearer {}", login.token))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(resp.status(), StatusCode::NO_CONTENT);

    let resp_after_logout = app
        .clone()
        .oneshot(Request::get(&stream_url).body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(resp_after_logout.status(), StatusCode::UNAUTHORIZED);

    // 14. OpenAPI schema builds cleanly
    let doc = ApiDoc::openapi();
    assert!(doc.paths.paths.contains_key("/api/v1/tracks"));
    assert!(doc.paths.paths.contains_key("/api/v1/media/token"));
}
