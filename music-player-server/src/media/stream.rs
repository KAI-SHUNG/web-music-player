use crate::error::AppError;
use crate::media::sandbox::resolve_under;
use crate::media::traits::{AudioReader, OpenedAudio};
use async_trait::async_trait;
use std::path::PathBuf;
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone)]
pub struct FsAudioReader {
    canonical_music_dir: PathBuf,
    recursive: bool,
}

impl FsAudioReader {
    pub fn new(canonical_music_dir: PathBuf, recursive: bool) -> Self {
        Self {
            canonical_music_dir,
            recursive,
        }
    }
}

#[async_trait]
impl AudioReader for FsAudioReader {
    async fn open_audio(&self, rel_path: &str) -> Result<OpenedAudio, AppError> {
        let resolved = resolve_under(&self.canonical_music_dir, rel_path, self.recursive)
            .map_err(|_| AppError::TrackNotFound(rel_path.to_string()))?;

        let file = tokio::fs::File::open(&resolved)
            .await
            .map_err(|_| AppError::TrackNotFound(rel_path.to_string()))?;
        let meta = file
            .metadata()
            .await
            .map_err(|e| AppError::Internal(format!("audio metadata failed: {e}")))?;
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        Ok(OpenedAudio {
            file,
            file_size: meta.len(),
            mtime_ms,
        })
    }
}
