use crate::{Timestamp, TrackId};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum PlaybackMode {
    #[default]
    Sequential,
    Shuffle,
    RepeatOne,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum LockScreenLyricsMode {
    /// Put live lyric line in MediaMetadata.artist (recommended default).
    #[default]
    ArtistLine,
    /// Put live lyric line in MediaMetadata.title.
    TitleLine,
    /// Disable lyric injection; show standard track metadata only.
    Off,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct PlaybackStateDto {
    pub library_id: String,
    #[serde(default)]
    pub current_track_id: Option<TrackId>,
    pub position_secs: f64,
    pub mode: PlaybackMode,
    #[serde(default)]
    pub up_next: Vec<TrackId>,
    pub updated_by_device: String,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct UpdatePlaybackStateRequest {
    pub library_id: String,
    #[serde(default)]
    pub current_track_id: Option<TrackId>,
    pub position_secs: f64,
    pub mode: PlaybackMode,
    #[serde(default)]
    pub up_next: Vec<TrackId>,
}
