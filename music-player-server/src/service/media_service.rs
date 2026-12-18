use crate::domain::range::{parse_byte_range, ByteRange};
use crate::error::AppError;
use crate::media::traits::{AudioReader, CoverStore, LyricReader, OpenedAudio, RenderedCover};
use crate::store::traits::TrackRepo;
use music_protocol::{CoverSize, LyricResponse, TrackId};
use std::sync::Arc;

pub struct PreparedAudioStream {
    pub opened: OpenedAudio,
    pub content_type: &'static str,
    pub etag: String,
    pub range: ByteRange,
}

pub struct MediaService {
    tracks: Arc<dyn TrackRepo>,
    audio: Arc<dyn AudioReader>,
    covers: Arc<dyn CoverStore>,
    lyrics: Arc<dyn LyricReader>,
}

impl MediaService {
    pub fn new(
        tracks: Arc<dyn TrackRepo>,
        audio: Arc<dyn AudioReader>,
        covers: Arc<dyn CoverStore>,
        lyrics: Arc<dyn LyricReader>,
    ) -> Self {
        Self {
            tracks,
            audio,
            covers,
            lyrics,
        }
    }

    pub async fn prepare_audio_stream(
        &self,
        id: &TrackId,
        range_header: Option<&str>,
        if_range: Option<&str>,
        is_head: bool,
    ) -> Result<PreparedAudioStream, AppError> {
        if !id.is_valid() {
            return Err(AppError::TrackNotFound(id.to_string()));
        }
        let stored = self
            .tracks
            .get_track(id)
            .await?
            .ok_or_else(|| AppError::TrackNotFound(id.to_string()))?;

        let opened = self.audio.open_audio(&stored.track.rel_path).await?;
        let etag = format!("\"{}-{}-{}\"", stored.track.id, opened.mtime_ms, opened.file_size);

        let effective_range_hdr = if is_head {
            None
        } else if let Some(cond) = if_range.map(str::trim).filter(|s| !s.is_empty()) {
            if cond == etag {
                range_header
            } else {
                None
            }
        } else {
            range_header
        };

        let range = parse_byte_range(effective_range_hdr, opened.file_size);
        if range == ByteRange::Unsatisfiable {
            return Err(AppError::RangeNotSatisfiable {
                total_size: opened.file_size,
            });
        }

        Ok(PreparedAudioStream {
            opened,
            content_type: stored.track.format.mime_type(),
            etag,
            range,
        })
    }

    pub async fn load_cover(
        &self,
        id: &TrackId,
        size: CoverSize,
    ) -> Result<RenderedCover, AppError> {
        if !id.is_valid() {
            return Err(AppError::TrackNotFound(id.to_string()));
        }
        let stored = self
            .tracks
            .get_track(id)
            .await?
            .ok_or_else(|| AppError::TrackNotFound(id.to_string()))?;
        self.covers.load_cover(&stored, size).await
    }

    pub async fn load_lyrics(&self, id: &TrackId) -> Result<LyricResponse, AppError> {
        if !id.is_valid() {
            return Err(AppError::TrackNotFound(id.to_string()));
        }
        let stored = self
            .tracks
            .get_track(id)
            .await?
            .ok_or_else(|| AppError::TrackNotFound(id.to_string()))?;
        let loaded = self
            .lyrics
            .load_lyrics(&stored)
            .await?
            .ok_or_else(|| AppError::LyricsNotFound(id.to_string()))?;

        Ok(LyricResponse {
            track_id: stored.track.id,
            source: loaded.source,
            lyrics_hash: loaded.lyrics_hash,
            raw_lrc: loaded.raw_lrc,
        })
    }
}
