use crate::error::AppError;
use crate::store::traits::{StoredTrack, UpsertTrackRecord};
use async_trait::async_trait;
use music_protocol::{CoverSize, LyricSource};
use tokio::fs::File;

#[derive(Debug)]
pub struct ScanResult {
    pub library_id: String,
    pub records: Vec<UpsertTrackRecord>,
}

#[derive(Debug)]
pub struct OpenedAudio {
    pub file: File,
    pub file_size: u64,
    pub mtime_ms: i64,
}

#[derive(Debug, Clone)]
pub struct RenderedCover {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    pub etag: String,
}

#[derive(Debug, Clone)]
pub struct LoadedLyrics {
    pub source: LyricSource,
    pub lyrics_hash: String,
    pub raw_lrc: String,
}

#[async_trait]
pub trait MediaScanner: Send + Sync {
    fn library_id(&self) -> &str;
    async fn health_check(&self) -> Result<(), AppError>;
    async fn scan(&self, existing: &[StoredTrack]) -> Result<ScanResult, AppError>;
}

#[async_trait]
pub trait AudioReader: Send + Sync {
    async fn open_audio(&self, rel_path: &str) -> Result<OpenedAudio, AppError>;
}

#[async_trait]
pub trait CoverStore: Send + Sync {
    async fn load_cover(
        &self,
        track: &StoredTrack,
        size: CoverSize,
    ) -> Result<RenderedCover, AppError>;
    async fn prune_unused(&self, active_hashes: &[String]) -> Result<usize, AppError>;
}

#[async_trait]
pub trait LyricReader: Send + Sync {
    async fn load_lyrics(&self, track: &StoredTrack) -> Result<Option<LoadedLyrics>, AppError>;
}
