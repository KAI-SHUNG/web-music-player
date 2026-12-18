use crate::error::AppError;
use async_trait::async_trait;
use music_protocol::{
    AudioFormat, DeviceKind, PlaybackStateDto, ServerSettings, SessionId, Timestamp, Track,
    TrackId, TrackSort,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoverSource {
    Embedded,
    Sidecar,
    Folder,
    None,
}

impl CoverSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Embedded => "embedded",
            Self::Sidecar => "sidecar",
            Self::Folder => "folder",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "embedded" => Self::Embedded,
            "sidecar" => Self::Sidecar,
            "folder" => Self::Folder,
            _ => Self::None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredLyricsSource {
    ExternalLrc,
    EmbeddedSynced,
    EmbeddedUnsynced,
    None,
}

impl StoredLyricsSource {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::ExternalLrc => "external_lrc",
            Self::EmbeddedSynced => "embedded_synced",
            Self::EmbeddedUnsynced => "embedded_unsynced",
            Self::None => "none",
        }
    }

    pub fn parse(s: &str) -> Self {
        match s {
            "external_lrc" => Self::ExternalLrc,
            "embedded_synced" => Self::EmbeddedSynced,
            "embedded_unsynced" => Self::EmbeddedUnsynced,
            _ => Self::None,
        }
    }
}

/// Full persisted track record including server-internal storage metadata.
#[derive(Debug, Clone)]
pub struct StoredTrack {
    pub track: Track,
    pub cover_source: CoverSource,
    pub lyrics_source: StoredLyricsSource,
    pub lyrics_relpath: Option<String>,
    pub sort_order: i64,
}

/// Input produced by `MediaScanner` and persisted via `TrackRepo::sync_library`.
#[derive(Debug, Clone)]
pub struct UpsertTrackRecord {
    pub id: TrackId,
    pub rel_path: String,
    pub file_name: String,
    pub title: String,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub duration_ms: Option<u64>,
    pub format: AudioFormat,
    pub bitrate_kbps: Option<u32>,
    pub file_size: u64,
    pub mtime_ms: i64,
    pub has_cover: bool,
    pub cover_hash: Option<String>,
    pub cover_source: CoverSource,
    pub has_lyrics: bool,
    pub lyrics_hash: Option<String>,
    pub lyrics_source: StoredLyricsSource,
    pub lyrics_relpath: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibrarySyncOutcome {
    pub library_id: String,
    pub library_rev: u64,
    pub added: usize,
    pub updated: usize,
    pub removed: usize,
    pub total: usize,
}

#[derive(Debug, Clone)]
pub struct StoredSession {
    pub id: SessionId,
    pub kind: DeviceKind,
    pub name: String,
    pub platform: Option<String>,
    pub created_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub last_ip: Option<String>,
    pub expires_at: Option<Timestamp>,
    pub revoked_at: Option<Timestamp>,
    pub password_epoch: i64,
}

#[derive(Debug, Clone)]
pub struct NewSessionRecord {
    pub id: SessionId,
    pub token_hash: Vec<u8>,
    pub kind: DeviceKind,
    pub name: String,
    pub platform: Option<String>,
    pub created_at: Timestamp,
    pub last_seen_at: Timestamp,
    pub last_ip: Option<String>,
    pub expires_at: Option<Timestamp>,
    pub password_epoch: i64,
}

#[async_trait]
pub trait KvRepo: Send + Sync {
    async fn get_kv(&self, key: &str) -> Result<Option<String>, AppError>;
    async fn set_kv(&self, key: &str, value: &str) -> Result<(), AppError>;
    async fn password_epoch(&self) -> Result<i64, AppError>;
    async fn bump_password_epoch(&self) -> Result<i64, AppError>;
    async fn library_meta(&self) -> Result<(String, u64), AppError>;
}

#[async_trait]
pub trait TrackRepo: Send + Sync {
    async fn list_tracks(
        &self,
        query: Option<&str>,
        sort: TrackSort,
    ) -> Result<Vec<StoredTrack>, AppError>;
    async fn get_track(&self, id: &TrackId) -> Result<Option<StoredTrack>, AppError>;
    async fn list_existing_index_entries(&self) -> Result<Vec<StoredTrack>, AppError>;
    async fn sync_library(
        &self,
        library_id: &str,
        records: &[UpsertTrackRecord],
        now: Timestamp,
    ) -> Result<LibrarySyncOutcome, AppError>;
    async fn list_active_cover_hashes(&self) -> Result<Vec<String>, AppError>;
}

#[async_trait]
pub trait SessionRepo: Send + Sync {
    async fn insert_session(&self, rec: NewSessionRecord) -> Result<StoredSession, AppError>;
    async fn find_session_by_token_hash(
        &self,
        token_hash: &[u8],
    ) -> Result<Option<StoredSession>, AppError>;
    async fn find_session_by_id(&self, id: SessionId) -> Result<Option<StoredSession>, AppError>;
    async fn list_sessions(&self) -> Result<Vec<StoredSession>, AppError>;
    async fn touch_session(
        &self,
        id: SessionId,
        last_seen_at: Timestamp,
        new_expires_at: Option<Timestamp>,
        last_ip: Option<&str>,
    ) -> Result<(), AppError>;
    async fn rename_session(
        &self,
        id: SessionId,
        name: &str,
    ) -> Result<Option<StoredSession>, AppError>;
    async fn revoke_session(&self, id: SessionId, revoked_at: Timestamp) -> Result<bool, AppError>;
    async fn list_revoked_session_ids(&self) -> Result<Vec<SessionId>, AppError>;
}

#[async_trait]
pub trait StateRepo: Send + Sync {
    async fn get_playback_state(&self) -> Result<Option<PlaybackStateDto>, AppError>;
    async fn upsert_playback_state(&self, state: &PlaybackStateDto) -> Result<(), AppError>;
}

#[async_trait]
pub trait SettingsRepo: Send + Sync {
    async fn get_settings(&self) -> Result<Option<ServerSettings>, AppError>;
    async fn upsert_settings(&self, settings: &ServerSettings) -> Result<(), AppError>;
}
