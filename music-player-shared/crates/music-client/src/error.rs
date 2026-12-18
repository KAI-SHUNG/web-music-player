use music_protocol::{ErrorCode, ErrorEnvelope};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum ClientError {
    #[error("network error: {0}")]
    Network(String),
    #[error("unauthorized")]
    Unauthorized,
    #[error("forbidden: {0}")]
    Forbidden(String),
    #[error("not found: {0:?}")]
    NotFound(ErrorCode),
    #[error("rate limited; retry after {0}s")]
    RateLimited(u64),
    #[error("api error: {}", .0.error.message)]
    Api(ErrorEnvelope),
    #[error("http status {0}: {1}")]
    HttpStatus(u16, String),
    #[error("decode error: {0}")]
    Decode(String),
}
