use crate::domain::cover_match::{is_cover_image_filename, match_folder_cover, match_sidecar_cover};
use crate::domain::fallback_meta::fallback_title_from_filename;
use crate::domain::lyric_match::match_lyric_filename;
use crate::domain::track_id::{derive_library_id, derive_track_id, normalize_rel_path};
use crate::error::AppError;
use crate::media::lyrics::short_sha256_hex;
use crate::media::sandbox::resolve_under;
use crate::media::traits::{MediaScanner, ScanResult};
use crate::store::traits::{CoverSource, StoredLyricsSource, StoredTrack, UpsertTrackRecord};
use async_trait::async_trait;
use lofty::file::{AudioFile, TaggedFileExt};
use lofty::picture::PictureType;
use lofty::probe::Probe;
use lofty::tag::{Accessor, ItemKey};
use music_protocol::AudioFormat;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

#[derive(Debug, Clone)]
pub struct ScannerConfig {
    pub canonical_music_dir: PathBuf,
    pub canonical_lyrics_dir: Option<PathBuf>,
    pub canonical_covers_dir: Option<PathBuf>,
    pub recursive: bool,
    pub allowed_formats: HashSet<AudioFormat>,
}

#[derive(Debug, Clone)]
pub struct FsMediaScanner {
    cfg: ScannerConfig,
    library_id: String,
}

impl FsMediaScanner {
    pub fn new(cfg: ScannerConfig) -> Self {
        let library_id = derive_library_id(&cfg.canonical_music_dir.to_string_lossy());
        Self { cfg, library_id }
    }
}

#[async_trait]
impl MediaScanner for FsMediaScanner {
    fn library_id(&self) -> &str {
        &self.library_id
    }

    async fn health_check(&self) -> Result<(), AppError> {
        let dir = self.cfg.canonical_music_dir.clone();
        tokio::task::spawn_blocking(move || {
            std::fs::read_dir(&dir)
                .map(|_| ())
                .map_err(|e| AppError::Unavailable(format!("music_dir unreadable: {e}")))
        })
        .await
        .map_err(|e| AppError::Internal(format!("health_check join failed: {e}")))?
    }

    async fn scan(&self, existing: &[StoredTrack]) -> Result<ScanResult, AppError> {
        let cfg = self.cfg.clone();
        let library_id = self.library_id.clone();
        let existing_map: HashMap<String, StoredTrack> = existing
            .iter()
            .map(|st| (st.track.rel_path.clone(), st.clone()))
            .collect();

        tokio::task::spawn_blocking(move || -> Result<ScanResult, AppError> {
            let lrc_files = collect_lrc_filenames(cfg.canonical_lyrics_dir.as_deref());
            let global_cover_files = collect_image_filenames(cfg.canonical_covers_dir.as_deref());
            let mut discovered = Vec::new();
            collect_audio_files(
                &cfg.canonical_music_dir,
                &cfg.canonical_music_dir,
                "",
                cfg.recursive,
                &cfg.allowed_formats,
                &mut discovered,
            )?;

            discovered.sort_by_key(|a| a.file_name.to_lowercase());

            let mut dir_images_cache: HashMap<PathBuf, Vec<String>> = HashMap::new();
            let mut records = Vec::with_capacity(discovered.len());

            for item in discovered {
                let dir_imgs = dir_images_cache
                    .entry(item.parent_dir.clone())
                    .or_insert_with(|| collect_image_filenames(Some(&item.parent_dir)));

                let rec = build_record(
                    &cfg,
                    &item,
                    existing_map.get(&item.rel_path),
                    &lrc_files,
                    &global_cover_files,
                    dir_imgs,
                );
                records.push(rec);
            }

            Ok(ScanResult {
                library_id,
                records,
            })
        })
        .await
        .map_err(|e| AppError::Internal(format!("scan task join failed: {e}")))?
    }
}

struct DiscoveredFile {
    rel_path: String,
    file_name: String,
    stem: String,
    format: AudioFormat,
    resolved: PathBuf,
    parent_dir: PathBuf,
    file_size: u64,
    mtime_ms: i64,
}

fn collect_audio_files(
    canonical_root: &Path,
    current_dir: &Path,
    rel_prefix: &str,
    recursive: bool,
    allowed_formats: &HashSet<AudioFormat>,
    out: &mut Vec<DiscoveredFile>,
) -> Result<(), AppError> {
    let entries = std::fs::read_dir(current_dir)
        .map_err(|e| AppError::Unavailable(format!("cannot read music_dir: {e}")))?;

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let rel = if rel_prefix.is_empty() {
            name.clone()
        } else {
            format!("{rel_prefix}/{name}")
        };

        let Ok(file_type) = entry.file_type() else {
            continue;
        };

        if file_type.is_dir() {
            if recursive {
                if let Ok(canon_sub) = std::fs::canonicalize(&path) {
                    if canon_sub.starts_with(canonical_root) {
                        let _ = collect_audio_files(
                            canonical_root,
                            &canon_sub,
                            &rel,
                            true,
                            allowed_formats,
                            out,
                        );
                    }
                }
            }
            continue;
        }

        let Some(ext) = path.extension().and_then(|e| e.to_str()) else {
            continue;
        };
        let Some(format) = AudioFormat::from_extension(ext) else {
            continue;
        };
        if !allowed_formats.contains(&format) {
            continue;
        }
        let Some(normalized) = normalize_rel_path(&rel) else {
            continue;
        };
        let Ok(resolved) = resolve_under(canonical_root, &normalized, recursive) else {
            continue;
        };
        let Ok(meta) = std::fs::metadata(&resolved) else {
            continue;
        };
        let mtime_ms = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        let stem = Path::new(&name)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&name)
            .to_string();

        out.push(DiscoveredFile {
            rel_path: normalized,
            file_name: name,
            stem,
            format,
            parent_dir: resolved
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| canonical_root.to_path_buf()),
            resolved,
            file_size: meta.len(),
            mtime_ms,
        });
    }

    Ok(())
}

fn build_record(
    cfg: &ScannerConfig,
    item: &DiscoveredFile,
    prev: Option<&StoredTrack>,
    lrc_files: &[String],
    global_cover_files: &[String],
    dir_images: &[String],
) -> UpsertTrackRecord {
    let id = derive_track_id(&item.rel_path);
    let unchanged_audio = prev
        .map(|p| p.track.file_size == item.file_size && p.track.mtime_ms == item.mtime_ms)
        .unwrap_or(false);

    let (title, artist, album, duration_ms, bitrate_kbps, embedded_cover_hash, embedded_lyrics_hash) =
        if unchanged_audio {
            let p = prev.expect("checked");
            (
                p.track.title.clone(),
                p.track.artist.clone(),
                p.track.album.clone(),
                p.track.duration_ms,
                p.track.bitrate_kbps,
                if p.cover_source == CoverSource::Embedded {
                    p.track.cover_hash.clone()
                } else {
                    None
                },
                if matches!(
                    p.lyrics_source,
                    StoredLyricsSource::EmbeddedSynced | StoredLyricsSource::EmbeddedUnsynced
                ) {
                    p.track.lyrics_hash.clone()
                } else {
                    None
                },
            )
        } else {
            extract_lofty_metadata(&item.resolved, &item.file_name)
        };

    // Cover resolution: embedded -> sidecar (covers_dir or track dir) -> album subfolder cover -> none
    let (has_cover, cover_hash, cover_source) = if let Some(hash) = embedded_cover_hash {
        (true, Some(hash), CoverSource::Embedded)
    } else if let Some(sidecar) = resolve_sidecar_hash(
        cfg.canonical_covers_dir.as_deref(),
        global_cover_files,
        &item.parent_dir,
        dir_images,
        &item.stem,
    ) {
        (true, Some(sidecar), CoverSource::Sidecar)
    } else if item.rel_path.contains('/') {
        if let Some(folder_name) = match_folder_cover(dir_images) {
            let hash = file_mtime_size_hash(&item.parent_dir.join(folder_name));
            let has = hash.is_some();
            (
                has,
                hash,
                if has {
                    CoverSource::Folder
                } else {
                    CoverSource::None
                },
            )
        } else {
            (false, None, CoverSource::None)
        }
    } else {
        (false, None, CoverSource::None)
    };

    // Lyrics resolution: external .lrc -> embedded lyrics -> none
    let (has_lyrics, lyrics_hash, lyrics_source, lyrics_relpath) =
        if let (Some(lyrics_dir), Some(matched_lrc)) = (
            cfg.canonical_lyrics_dir.as_deref(),
            match_lyric_filename(&item.stem, lrc_files),
        ) {
            let hash = file_mtime_size_hash(&lyrics_dir.join(matched_lrc));
            (
                true,
                hash,
                StoredLyricsSource::ExternalLrc,
                Some(matched_lrc.to_string()),
            )
        } else if let Some(emb_hash) = embedded_lyrics_hash {
            (
                true,
                Some(emb_hash),
                StoredLyricsSource::EmbeddedUnsynced,
                None,
            )
        } else {
            (false, None, StoredLyricsSource::None, None)
        };

    UpsertTrackRecord {
        id,
        rel_path: item.rel_path.clone(),
        file_name: item.file_name.clone(),
        title,
        artist,
        album,
        duration_ms,
        format: item.format,
        bitrate_kbps,
        file_size: item.file_size,
        mtime_ms: item.mtime_ms,
        has_cover,
        cover_hash,
        cover_source,
        has_lyrics,
        lyrics_hash,
        lyrics_source,
        lyrics_relpath,
    }
}

#[allow(clippy::type_complexity)]
fn extract_lofty_metadata(
    path: &Path,
    file_name: &str,
) -> (
    String,
    Option<String>,
    Option<String>,
    Option<u64>,
    Option<u32>,
    Option<String>,
    Option<String>,
) {
    let fallback_title = fallback_title_from_filename(file_name);
    let Ok(tagged) = Probe::open(path).and_then(|p| p.read()) else {
        return (fallback_title, None, None, None, None, None, None);
    };

    let props = tagged.properties();
    let duration_ms = {
        let ms = props.duration().as_millis();
        if ms > 0 { Some(ms as u64) } else { None }
    };
    let bitrate_kbps = props.audio_bitrate();

    let tag = tagged.primary_tag().or_else(|| tagged.first_tag());
    let title = tag
        .and_then(|t| t.title())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_title);
    let artist = tag
        .and_then(|t| t.artist())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let album = tag
        .and_then(|t| t.album())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let embedded_cover_hash = tag.and_then(|t| {
        let pic = t
            .pictures()
            .iter()
            .find(|p| p.pic_type() == PictureType::CoverFront)
            .or_else(|| t.pictures().first())?;
        Some(short_sha256_hex(pic.data()))
    });

    let embedded_lyrics_hash = tag
        .and_then(|t| t.get_string(&ItemKey::Lyrics))
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| short_sha256_hex(s.as_bytes()));

    (
        title,
        artist,
        album,
        duration_ms,
        bitrate_kbps,
        embedded_cover_hash,
        embedded_lyrics_hash,
    )
}

fn collect_lrc_filenames(dir: Option<&Path>) -> Vec<String> {
    let Some(root) = dir else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let bytes = name.as_bytes();
            if bytes.len() > 4
                && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".lrc")
                && resolve_under(root, &name, false).is_ok()
            {
                Some(name)
            } else {
                None
            }
        })
        .collect()
}

fn collect_image_filenames(dir: Option<&Path>) -> Vec<String> {
    let Some(root) = dir else {
        return Vec::new();
    };
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if is_cover_image_filename(&name) && resolve_under(root, &name, false).is_ok() {
                Some(name)
            } else {
                None
            }
        })
        .collect()
}

fn resolve_sidecar_hash(
    covers_dir: Option<&Path>,
    global_cover_files: &[String],
    track_dir: &Path,
    dir_images: &[String],
    stem: &str,
) -> Option<String> {
    if let (Some(cdir), Some(name)) = (covers_dir, match_sidecar_cover(stem, global_cover_files)) {
        return file_mtime_size_hash(&cdir.join(name));
    }
    if let Some(name) = match_sidecar_cover(stem, dir_images) {
        return file_mtime_size_hash(&track_dir.join(name));
    }
    None
}

fn file_mtime_size_hash(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let key = format!("{}:{}:{}", path.to_string_lossy(), meta.len(), mtime);
    Some(short_sha256_hex(key.as_bytes()))
}
