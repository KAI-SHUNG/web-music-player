pub mod auth;
pub mod error;
pub mod library;
pub mod state;
pub mod system;
pub mod transport;
pub mod urls;

#[cfg(feature = "native")]
pub mod transport_native;
#[cfg(feature = "wasm")]
pub mod transport_wasm;

pub use error::ClientError;
pub use transport::{HttpMethod, HttpRequest, HttpResponse, Transport};
pub use urls::ApiUrls;

#[cfg(feature = "native")]
pub use transport_native::ReqwestTransport;
#[cfg(feature = "wasm")]
pub use transport_wasm::WasmTransport;

use music_protocol::{ErrorCode, ErrorEnvelope};
use serde::de::DeserializeOwned;
use serde::Serialize;

#[derive(Debug, Clone)]
pub struct MusicClient<T: Transport> {
    urls: ApiUrls,
    token: Option<String>,
    transport: T,
}

impl<T: Transport> MusicClient<T> {
    pub fn new(api_base: impl AsRef<str>, transport: T) -> Self {
        Self {
            urls: ApiUrls::new(api_base.as_ref()),
            token: None,
            transport,
        }
    }

    pub fn with_token(mut self, token: impl Into<String>) -> Self {
        self.token = Some(token.into());
        self
    }

    pub fn set_token(&mut self, token: Option<String>) {
        self.token = token;
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn urls(&self) -> &ApiUrls {
        &self.urls
    }

    pub fn api_base(&self) -> &str {
        self.urls.api_base()
    }

    pub(crate) fn build_request(&self, method: HttpMethod, path: &str, auth: bool) -> HttpRequest {
        let mut req = HttpRequest::new(method, self.urls.endpoint(path));
        if auth {
            if let Some(tok) = &self.token {
                req = req.with_header("Authorization", format!("Bearer {tok}"));
            }
        }
        req
    }

    pub(crate) async fn send_json<Req: Serialize, Resp: DeserializeOwned>(
        &self,
        method: HttpMethod,
        path: &str,
        body: Option<&Req>,
        auth: bool,
    ) -> Result<Resp, ClientError> {
        let mut req = self.build_request(method, path, auth);
        if let Some(payload) = body {
            let bytes = serde_json::to_vec(payload)
                .map_err(|e| ClientError::Decode(e.to_string()))?;
            req = req.with_header("Content-Type", "application/json");
            req.body = Some(bytes);
        }
        let resp = self.transport.send(req).await?;
        parse_json_response(resp)
    }

    pub(crate) async fn send_empty(
        &self,
        method: HttpMethod,
        path: &str,
        auth: bool,
    ) -> Result<(), ClientError> {
        let req = self.build_request(method, path, auth);
        let resp = self.transport.send(req).await?;
        if (200..300).contains(&resp.status) {
            Ok(())
        } else {
            Err(map_error_response(resp))
        }
    }
}

fn parse_json_response<Resp: DeserializeOwned>(resp: HttpResponse) -> Result<Resp, ClientError> {
    if (200..300).contains(&resp.status) {
        serde_json::from_slice(&resp.body).map_err(|e| ClientError::Decode(e.to_string()))
    } else {
        Err(map_error_response(resp))
    }
}

fn map_error_response(resp: HttpResponse) -> ClientError {
    if resp.status == 429 {
        let retry_after = resp
            .header("retry-after")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(60);
        return ClientError::RateLimited(retry_after);
    }

    if let Ok(env) = serde_json::from_slice::<ErrorEnvelope>(&resp.body) {
        return match (resp.status, env.error.code) {
            (401, ErrorCode::InvalidPassword) => ClientError::Api(env),
            (401, _) => ClientError::Unauthorized,
            (403, _) => ClientError::Forbidden(env.error.message),
            (404, ErrorCode::LyricsNotFound) => ClientError::NotFound(env.error.code),
            (404, ErrorCode::TrackNotFound) => ClientError::NotFound(env.error.code),
            (404, _) => ClientError::NotFound(ErrorCode::NotFound),
            _ => ClientError::Api(env),
        };
    }

    match resp.status {
        401 => ClientError::Unauthorized,
        403 => ClientError::Forbidden("forbidden".into()),
        404 => ClientError::NotFound(ErrorCode::NotFound),
        s => ClientError::HttpStatus(s, String::from_utf8_lossy(&resp.body).into_owned()),
    }
}
