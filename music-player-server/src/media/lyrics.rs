use crate::domain::track_id::encode_hex;
use crate::error::AppError;
use crate::media::sandbox::resolve_under;
use crate::media::traits::{LoadedLyrics, LyricReader};
use crate::store::traits::{StoredLyricsSource, StoredTrack};
use async_trait::async_trait;
use lofty::file::TaggedFileExt;
use lofty::probe::Probe;
use lofty::tag::ItemKey;
use music_protocol::LyricSource;
use sha2::{Digest, Sha256};
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct FsLyricReader {
    canonical_music_dir: PathBuf,
    canonical_lyrics_dir: Option<PathBuf>,
    recursive: bool,
}

impl FsLyricReader {
    pub fn new(
        canonical_music_dir: PathBuf,
        canonical_lyrics_dir: Option<PathBuf>,
        recursive: bool,
    ) -> Self {
        Self {
            canonical_music_dir,
            canonical_lyrics_dir,
            recursive,
        }
    }
}

/// Decodes raw lyric bytes: UTF-8 (stripping BOM) first, falling back to GB18030.
pub fn decode_lyric_bytes(raw: &[u8]) -> String {
    if let Ok(s) = std::str::from_utf8(raw) {
        return s.strip_prefix('\u{FEFF}').unwrap_or(s).to_string();
    }
    let (decoded, _, _) = encoding_rs::GB18030.decode(raw);
    decoded.strip_prefix('\u{FEFF}').unwrap_or(&decoded).to_string()
}

pub fn short_sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    encode_hex(&digest[..8])
}

#[async_trait]
impl LyricReader for FsLyricReader {
    async fn load_lyrics(&self, track: &StoredTrack) -> Result<Option<LoadedLyrics>, AppError> {
        match track.lyrics_source {
            StoredLyricsSource::None => Ok(None),
            StoredLyricsSource::ExternalLrc => {
                let Some(rel) = track.lyrics_relpath.as_deref() else {
                    return Ok(None);
                };
                let Some(lyrics_root) = &self.canonical_lyrics_dir else {
                    return Ok(None);
                };
                let resolved = match resolve_under(lyrics_root, rel, false) {
                    Ok(p) => p,
                    Err(_) => return Ok(None),
                };
                let bytes = tokio::fs::read(&resolved)
                    .await
                    .map_err(|_| AppError::LyricsNotFound(track.track.id.to_string()))?;
                let text = decode_lyric_bytes(&bytes);
                let hash = short_sha256_hex(text.as_bytes());
                Ok(Some(LoadedLyrics {
                    source: LyricSource::ExternalLrc,
                    lyrics_hash: hash,
                    raw_lrc: text,
                }))
            }
            StoredLyricsSource::EmbeddedSynced | StoredLyricsSource::EmbeddedUnsynced => {
                let resolved =
                    resolve_under(&self.canonical_music_dir, &track.track.rel_path, self.recursive)
                        .map_err(|_| AppError::TrackNotFound(track.track.id.to_string()))?;
                let source = match track.lyrics_source {
                    StoredLyricsSource::EmbeddedSynced => LyricSource::EmbeddedSynced,
                    _ => LyricSource::EmbeddedUnsynced,
                };
                tokio::task::spawn_blocking(move || -> Result<Option<LoadedLyrics>, AppError> {
                    let Ok(tagged) = Probe::open(&resolved).and_then(|p| p.read()) else {
                        return Ok(None);
                    };
                    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
                    let text = tag.and_then(|t| t.get_string(&ItemKey::Lyrics)).map(str::to_string);
                    Ok(text.map(|raw_lrc| LoadedLyrics {
                        source,
                        lyrics_hash: short_sha256_hex(raw_lrc.as_bytes()),
                        raw_lrc,
                    }))
                })
                .await
                .map_err(|e| AppError::Internal(format!("lyric task join failed: {e}")))?
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_utf8_bom_and_gb18030_lyrics() {
        let bom_utf8 = b"\xEF\xBB\xBF[00:01.00]\xE6\x99\xB4\xE5\xA4\xA9";
        assert_eq!(decode_lyric_bytes(bom_utf8), "[00:01.00]晴天");

        // Encode Chinese text in GB18030 and verify fallback decoding
        let (gb_bytes, _, _) = encoding_rs::GB18030.encode("[00:05.20]故事的小黄花");
        assert_eq!(decode_lyric_bytes(&gb_bytes), "[00:05.20]故事的小黄花");
    }
}
