use music_client::{ClientError, MusicClient, WasmTransport};
use music_protocol::{
    CoverSize, DeviceInfo, DeviceKind, ErrorCode, LoginRequest, LoginResponse, LyricResponse,
    MediaTokenResponse, RefreshSummary, SessionInfo, SseTicketResponse, TrackId, TrackListResponse,
};
use music_ui::UiError;
use std::cell::RefCell;
use std::rc::Rc;

/// Infrastructure gateway wrapping `MusicClient<WasmTransport>`.
/// Keeps the underlying transport client strictly private to prevent layer penetration.
#[derive(Clone)]
pub struct HttpGateway {
    inner: Rc<RefCell<MusicClient<WasmTransport>>>,
}

impl HttpGateway {
    pub fn new(api_base: &str) -> Self {
        Self {
            inner: Rc::new(RefCell::new(MusicClient::new(api_base, WasmTransport))),
        }
    }

    pub fn api_base(&self) -> String {
        self.inner.borrow().api_base().to_string()
    }

    pub fn set_token(&self, token: Option<String>) {
        self.inner.borrow_mut().set_token(token);
    }

    pub fn stream_url(&self, id: &TrackId, media_token: &str) -> String {
        self.inner.borrow().urls().stream_url(id, media_token)
    }

    pub fn cover_url(
        &self,
        id: &TrackId,
        size: CoverSize,
        cover_hash: Option<&str>,
        media_token: &str,
    ) -> String {
        self.inner
            .borrow()
            .urls()
            .cover_url(id, size, cover_hash, media_token)
    }

    pub fn events_url(&self, ticket: &str) -> String {
        self.inner.borrow().urls().events_url(ticket)
    }

    pub async fn login(&self, password: String) -> Result<LoginResponse, UiError> {
        let client = self.inner.borrow().clone();
        let req = LoginRequest {
            password,
            device: DeviceInfo {
                name: "Web 浏览器".to_string(),
                kind: DeviceKind::Web,
                platform: detect_platform(),
            },
        };
        client.login(&req).await.map_err(map_client_error)
    }

    pub async fn session(&self) -> Result<SessionInfo, UiError> {
        let client = self.inner.borrow().clone();
        client.session().await.map_err(map_client_error)
    }

    pub async fn logout(&self) -> Result<(), UiError> {
        let client = self.inner.borrow().clone();
        client.logout().await.map_err(map_client_error)
    }

    pub async fn issue_media_token(&self) -> Result<MediaTokenResponse, UiError> {
        let client = self.inner.borrow().clone();
        client.issue_media_token().await.map_err(map_client_error)
    }

    pub async fn list_tracks(&self) -> Result<TrackListResponse, UiError> {
        let client = self.inner.borrow().clone();
        client.list_tracks(None, None).await.map_err(map_client_error)
    }

    pub async fn refresh_library(&self) -> Result<RefreshSummary, UiError> {
        let client = self.inner.borrow().clone();
        client.refresh_library().await.map_err(map_client_error)
    }

    pub async fn get_lyrics(&self, id: &TrackId) -> Result<Option<LyricResponse>, UiError> {
        let client = self.inner.borrow().clone();
        match client.get_lyrics(id).await {
            Ok(lyric) => Ok(Some(lyric)),
            Err(ClientError::NotFound(ErrorCode::LyricsNotFound)) => Ok(None),
            Err(e) => Err(map_client_error(e)),
        }
    }

    pub async fn events_ticket(&self) -> Result<SseTicketResponse, UiError> {
        let client = self.inner.borrow().clone();
        client.events_ticket().await.map_err(map_client_error)
    }
}

fn map_client_error(err: ClientError) -> UiError {
    match err {
        ClientError::Unauthorized => UiError {
            code: Some(ErrorCode::Unauthorized),
            message: "登录状态已失效，请重新输入密码".to_string(),
            retry_after_secs: None,
        },
        ClientError::RateLimited(secs) => UiError {
            code: Some(ErrorCode::RateLimited),
            message: "尝试次数过多，请稍后再试".to_string(),
            retry_after_secs: Some(secs),
        },
        ClientError::Api(env) if env.error.code == ErrorCode::InvalidPassword => UiError {
            code: Some(ErrorCode::InvalidPassword),
            message: "密码错误，请重试".to_string(),
            retry_after_secs: None,
        },
        ClientError::Api(env) => UiError {
            code: Some(env.error.code),
            message: env.error.message,
            retry_after_secs: None,
        },
        ClientError::Forbidden(msg) => UiError {
            code: Some(ErrorCode::Forbidden),
            message: msg,
            retry_after_secs: None,
        },
        ClientError::NotFound(code) => UiError {
            code: Some(code),
            message: "请求的资源不存在".to_string(),
            retry_after_secs: None,
        },
        ClientError::Network(_) | ClientError::HttpStatus(_, _) | ClientError::Decode(_) => {
            UiError::message("无法连接服务器，请稍后重试")
        }
    }
}

fn detect_platform() -> Option<String> {
    let nav = web_sys::window()?.navigator();
    let ua = nav.user_agent().ok()?;
    if ua.contains("iPhone") || ua.contains("iPad") {
        Some("iOS".to_string())
    } else if ua.contains("Windows") {
        Some("Windows".to_string())
    } else if ua.contains("Mac OS") {
        Some("macOS".to_string())
    } else if ua.contains("Android") {
        Some("Android".to_string())
    } else {
        Some("Web".to_string())
    }
}
