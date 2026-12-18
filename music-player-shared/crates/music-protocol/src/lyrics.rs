use crate::TrackId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum LyricSource {
    ExternalLrc,
    EmbeddedSynced,
    EmbeddedUnsynced,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LyricResponse {
    pub track_id: TrackId,
    pub source: LyricSource,
    pub lyrics_hash: String,
    pub raw_lrc: String,
}
