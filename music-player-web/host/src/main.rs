mod config;
mod headers;
mod proxy;

use axum::extract::State;
use axum::http::header::{CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE};
use axum::http::{HeaderValue, Request};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get};
use axum::Router;
use clap::Parser;
use config::HostConfig;
use headers::{build_csp, compute_inline_script_hashes};
use proxy::{proxy_api, ProxyState};
use std::sync::Arc;
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};
use tracing_subscriber::EnvFilter;

#[derive(Clone)]
struct HostState {
    config_json: Arc<String>,
    csp: HeaderValue,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let cfg = HostConfig::parse();
    let index_path = cfg.dist.join("index.html");
    let index_html = std::fs::read_to_string(&index_path).unwrap_or_default();
    let hashes = compute_inline_script_hashes(&index_html);
    let effective_api = cfg.effective_api_base();
    let csp_str = build_csp(&hashes, &effective_api, cfg.csp_connect_extra.as_deref());

    let config_json = serde_json::json!({
        "api_base": effective_api,
        "app_name": cfg.app_name,
    })
    .to_string();

    let state = HostState {
        config_json: Arc::new(config_json),
        csp: HeaderValue::from_str(&csp_str)?,
    };

    let spa_service = ServeDir::new(&cfg.dist)
        .append_index_html_on_directories(true)
        .not_found_service(ServeFile::new(index_path));

    let mut static_router = Router::new()
        .route("/config.json", get(serve_runtime_config))
        .fallback_service(spa_service)
        .layer(middleware::from_fn_with_state(
            state.clone(),
            apply_security_headers,
        ))
        .layer(CompressionLayer::new())
        .with_state(state);

    if let Some(upstream) = cfg.api_proxy.clone() {
        let pstate = ProxyState {
            upstream,
            client: reqwest::Client::new(),
        };
        let proxy_router = Router::new()
            .route("/api/{*rest}", any(proxy_api))
            .with_state(pstate);
        static_router = static_router.merge(proxy_router);
    }

    let addr = format!("{}:{}", cfg.bind, cfg.port);
    let listener = tokio::net::TcpListener::bind(&addr).await?;
    tracing::info!(listen = %addr, dist = %cfg.dist.display(), "music-player-web-host listening");
    axum::serve(listener, static_router).await?;
    Ok(())
}

async fn serve_runtime_config(State(state): State<HostState>) -> impl IntoResponse {
    (
        [
            (CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8")),
            (CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        (*state.config_json).clone(),
    )
}

async fn apply_security_headers(
    State(state): State<HostState>,
    req: Request<axum::body::Body>,
    next: Next,
) -> Response {
    let path = req.uri().path().to_string();
    let mut resp = next.run(req).await;
    let headers = resp.headers_mut();
    headers.insert(CONTENT_SECURITY_POLICY, state.csp.clone());
    headers.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    headers.insert("referrer-policy", HeaderValue::from_static("no-referrer"));
    headers.insert("x-frame-options", HeaderValue::from_static("DENY"));
    if path == "/"
        || path == "/index.html"
        || path == "/sw.js"
        || path == "/config.json"
        || path == "/manifest.webmanifest"
    {
        headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    }
    resp
}
