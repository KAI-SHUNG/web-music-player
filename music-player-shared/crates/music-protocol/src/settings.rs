use crate::{LockScreenLyricsMode, Timestamp};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct ServerSettings {
    pub default_lock_screen_lyrics: LockScreenLyricsMode,
    pub watch_library: bool,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PatchServerSettings {
    #[serde(default)]
    pub default_lock_screen_lyrics: Option<LockScreenLyricsMode>,
    #[serde(default)]
    pub watch_library: Option<bool>,
}
