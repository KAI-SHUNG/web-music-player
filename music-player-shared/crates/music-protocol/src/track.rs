use crate::{Timestamp, TrackId};
use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum AudioFormat {
    Mp3,
    Flac,
    M4a,
    Ogg,
    Opus,
    Wav,
}

impl AudioFormat {
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "mp3" => Some(Self::Mp3),
            "flac" => Some(Self::Flac),
            "m4a" | "mp4" | "aac" => Some(Self::M4a),
            "ogg" => Some(Self::Ogg),
            "opus" => Some(Self::Opus),
            "wav" => Some(Self::Wav),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Mp3 => "mp3",
            Self::Flac => "flac",
            Self::M4a => "m4a",
            Self::Ogg => "ogg",
            Self::Opus => "opus",
            Self::Wav => "wav",
        }
    }

    pub fn mime_type(&self) -> &'static str {
        match self {
            Self::Mp3 => "audio/mpeg",
            Self::Flac => "audio/flac",
            Self::M4a => "audio/mp4",
            Self::Ogg => "audio/ogg",
            Self::Opus => "audio/ogg",
            Self::Wav => "audio/wav",
        }
    }
}

impl fmt::Display for AudioFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Allowed square cover thumbnail sizes (always JPEG or PNG; never SVG).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum CoverSize {
    Small = 96,
    Medium = 256,
    #[default]
    Large = 512,
}

impl CoverSize {
    pub fn from_px(px: u16) -> Option<Self> {
        match px {
            96 => Some(Self::Small),
            256 => Some(Self::Medium),
            512 => Some(Self::Large),
            _ => None,
        }
    }

    pub fn px(self) -> u16 {
        self as u16
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum TrackSort {
    #[default]
    AddedAsc,
    NameAsc,
    TitleAsc,
    ArtistAsc,
    MtimeDesc,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Track {
    pub id: TrackId,
    pub file_name: String,
    pub rel_path: String,
    pub title: String,
    #[serde(default)]
    pub artist: Option<String>,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub duration_ms: Option<u64>,
    pub format: AudioFormat,
    #[serde(default)]
    pub bitrate_kbps: Option<u32>,
    pub file_size: u64,
    pub has_cover: bool,
    #[serde(default)]
    pub cover_hash: Option<String>,
    pub has_lyrics: bool,
    #[serde(default)]
    pub lyrics_hash: Option<String>,
    pub added_at: Timestamp,
    pub mtime_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct TrackListResponse {
    pub library_id: String,
    pub library_rev: u64,
    pub total: usize,
    pub tracks: Vec<Track>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct RefreshSummary {
    pub library_id: String,
    pub library_rev: u64,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub total: usize,
    pub duration_ms: u64,
}
