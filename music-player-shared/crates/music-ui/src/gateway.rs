use music_protocol::ErrorCode;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiError {
    pub code: Option<ErrorCode>,
    pub message: String,
    pub retry_after_secs: Option<u64>,
}

impl UiError {
    pub fn message(msg: impl Into<String>) -> Self {
        Self {
            code: None,
            message: msg.into(),
            retry_after_secs: None,
        }
    }
}
