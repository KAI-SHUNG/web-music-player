use crate::domain::cover_match::{is_cover_image_filename, match_folder_cover, match_sidecar_cover};
use crate::error::AppError;
use crate::media::sandbox::resolve_under;
use crate::media::traits::{CoverStore, RenderedCover};
use crate::store::traits::{CoverSource, StoredTrack};
use async_trait::async_trait;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::{ColorType, DynamicImage, ImageEncoder, Rgba, RgbaImage};
use lofty::file::TaggedFileExt;
use lofty::picture::PictureType;
use lofty::probe::Probe;
use music_protocol::CoverSize;
use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};

const MAX_COVER_BYTES: usize = 20 * 1024 * 1024;
const MAX_COVER_PIXELS: u64 = 16_000_000;

#[derive(Debug, Clone)]
pub struct FsCoverStore {
    canonical_music_dir: PathBuf,
    canonical_covers_dir: Option<PathBuf>,
    cache_dir: PathBuf,
    recursive: bool,
    jpeg_quality: u8,
}

impl FsCoverStore {
    pub fn new(
        canonical_music_dir: PathBuf,
        canonical_covers_dir: Option<PathBuf>,
        cache_dir: PathBuf,
        recursive: bool,
        jpeg_quality: u8,
    ) -> Self {
        Self {
            canonical_music_dir,
            canonical_covers_dir,
            cache_dir,
            recursive,
            jpeg_quality: jpeg_quality.clamp(50, 95),
        }
    }

    fn load_raw_cover_bytes_sync(&self, track: &StoredTrack) -> Option<Vec<u8>> {
        match track.cover_source {
            CoverSource::None => None,
            CoverSource::Embedded => {
                let resolved =
                    resolve_under(&self.canonical_music_dir, &track.track.rel_path, self.recursive)
                        .ok()?;
                let tagged = Probe::open(&resolved).ok()?.read().ok()?;
                let tag = tagged.primary_tag().or_else(|| tagged.first_tag())?;
                let pic = tag
                    .pictures()
                    .iter()
                    .find(|p| p.pic_type() == PictureType::CoverFront)
                    .or_else(|| tag.pictures().first())?;
                let data = pic.data();
                if data.len() <= MAX_COVER_BYTES {
                    Some(data.to_vec())
                } else {
                    None
                }
            }
            CoverSource::Sidecar => {
                let stem = Path::new(&track.track.file_name)
                    .file_stem()
                    .and_then(|s| s.to_str())?;
                if let Some(covers_root) = &self.canonical_covers_dir {
                    if let Some(found) = find_sidecar_in_dir(covers_root, stem) {
                        return read_bounded(&found);
                    }
                }
                let parent_rel = Path::new(&track.track.rel_path).parent();
                let search_dir = match parent_rel {
                    Some(p) if !p.as_os_str().is_empty() => self.canonical_music_dir.join(p),
                    _ => self.canonical_music_dir.clone(),
                };
                let found = find_sidecar_in_dir(&search_dir, stem)?;
                read_bounded(&found)
            }
            CoverSource::Folder => {
                let parent_rel = Path::new(&track.track.rel_path).parent()?;
                if parent_rel.as_os_str().is_empty() {
                    return None;
                }
                let dir = self.canonical_music_dir.join(parent_rel);
                let imgs = list_image_names(&dir);
                let name = match_folder_cover(&imgs)?;
                let rel = format!("{}/{name}", parent_rel.to_string_lossy().replace('\\', "/"));
                let resolved = resolve_under(&self.canonical_music_dir, &rel, true).ok()?;
                read_bounded(&resolved)
            }
        }
    }
}

#[async_trait]
impl CoverStore for FsCoverStore {
    async fn load_cover(
        &self,
        track: &StoredTrack,
        size: CoverSize,
    ) -> Result<RenderedCover, AppError> {
        let px = size.px();
        let cache_dir = self.cache_dir.clone();
        let store = self.clone();
        let track_cloned = track.clone();

        tokio::task::spawn_blocking(move || -> Result<RenderedCover, AppError> {
            std::fs::create_dir_all(&cache_dir)
                .map_err(|e| AppError::Internal(format!("create cover cache dir failed: {e}")))?;

            if let Some(hash) = track_cloned.track.cover_hash.as_deref() {
                let jpg_path = cache_dir.join(format!("{hash}_{px}.jpg"));
                if let Ok(bytes) = std::fs::read(&jpg_path) {
                    return Ok(RenderedCover {
                        bytes,
                        content_type: "image/jpeg",
                        etag: format!("\"{hash}-{px}\""),
                    });
                }
                let png_path = cache_dir.join(format!("{hash}_{px}.png"));
                if let Ok(bytes) = std::fs::read(&png_path) {
                    return Ok(RenderedCover {
                        bytes,
                        content_type: "image/png",
                        etag: format!("\"{hash}-{px}\""),
                    });
                }

                if let Some(raw) = store.load_raw_cover_bytes_sync(&track_cloned) {
                    if let Ok((bytes, is_png)) = render_square_thumbnail(&raw, px, store.jpeg_quality)
                    {
                        let out_path = if is_png { png_path } else { jpg_path };
                        let _ = std::fs::write(&out_path, &bytes);
                        return Ok(RenderedCover {
                            bytes,
                            content_type: if is_png { "image/png" } else { "image/jpeg" },
                            etag: format!("\"{hash}-{px}\""),
                        });
                    }
                }
            }

            // Fallback: crisp default light-blue vinyl PNG (never SVG!).
            let default_path = cache_dir.join(format!("default_{px}.png"));
            if let Ok(bytes) = std::fs::read(&default_path) {
                return Ok(RenderedCover {
                    bytes,
                    content_type: "image/png",
                    etag: format!("\"default-{px}\""),
                });
            }
            let bytes = generate_default_vinyl_png(px)?;
            let _ = std::fs::write(&default_path, &bytes);
            Ok(RenderedCover {
                bytes,
                content_type: "image/png",
                etag: format!("\"default-{px}\""),
            })
        })
        .await
        .map_err(|e| AppError::Internal(format!("cover task failed: {e}")))?
    }

    async fn prune_unused(&self, active_hashes: &[String]) -> Result<usize, AppError> {
        let cache_dir = self.cache_dir.clone();
        let keep: HashSet<String> = active_hashes.iter().cloned().collect();
        tokio::task::spawn_blocking(move || -> Result<usize, AppError> {
            let Ok(entries) = std::fs::read_dir(&cache_dir) else {
                return Ok(0);
            };
            let mut removed = 0usize;
            for entry in entries.flatten() {
                let name = entry.file_name();
                let Some(s) = name.to_str() else { continue };
                if s.starts_with("default_") {
                    continue;
                }
                if let Some((hash, _)) = s.split_once('_') {
                    if !keep.contains(hash) && std::fs::remove_file(entry.path()).is_ok() {
                        removed += 1;
                    }
                }
            }
            Ok(removed)
        })
        .await
        .map_err(|e| AppError::Internal(format!("prune covers failed: {e}")))?
    }
}

fn render_square_thumbnail(raw: &[u8], px: u16, jpeg_quality: u8) -> Result<(Vec<u8>, bool), AppError> {
    let reader = image::ImageReader::new(Cursor::new(raw))
        .with_guessed_format()
        .map_err(|e| AppError::Internal(format!("cover format guess failed: {e}")))?;
    let (w, h) = reader
        .into_dimensions()
        .map_err(|e| AppError::Internal(format!("cover dimensions failed: {e}")))?;
    if (w as u64).saturating_mul(h as u64) > MAX_COVER_PIXELS {
        return Err(AppError::Internal("cover exceeds max pixel budget".into()));
    }

    let img = image::load_from_memory(raw)
        .map_err(|e| AppError::Internal(format!("cover decode failed: {e}")))?;
    let side = img.width().min(img.height());
    let x = (img.width() - side) / 2;
    let y = (img.height() - side) / 2;
    let cropped = img.crop_imm(x, y, side, side);
    let resized = cropped.resize_exact(u32::from(px), u32::from(px), FilterType::Triangle);

    let has_alpha = matches!(
        resized,
        DynamicImage::ImageRgba8(_)
            | DynamicImage::ImageLumaA8(_)
            | DynamicImage::ImageRgba16(_)
            | DynamicImage::ImageLumaA16(_)
            | DynamicImage::ImageRgba32F(_)
    );

    let mut buf = Vec::new();
    if has_alpha {
        let rgba = resized.to_rgba8();
        PngEncoder::new(&mut buf)
            .write_image(rgba.as_raw(), rgba.width(), rgba.height(), ColorType::Rgba8.into())
            .map_err(|e| AppError::Internal(format!("png encode failed: {e}")))?;
        Ok((buf, true))
    } else {
        let rgb = resized.to_rgb8();
        let mut enc = JpegEncoder::new_with_quality(&mut buf, jpeg_quality);
        enc.encode(rgb.as_raw(), rgb.width(), rgb.height(), ColorType::Rgb8.into())
            .map_err(|e| AppError::Internal(format!("jpeg encode failed: {e}")))?;
        Ok((buf, false))
    }
}

/// Generates a clean light-blue vinyl record PNG matching the MusicPlayer aesthetic.
pub fn generate_default_vinyl_png(px: u16) -> Result<Vec<u8>, AppError> {
    let size = u32::from(px);
    let bg = Rgba([0xed, 0xf4, 0xff, 0xff]);
    let accent = Rgba([0x18, 0x75, 0xea, 0xff]);
    let soft_ring = Rgba([0xc7, 0xde, 0xfc, 0xff]);

    let center = (size as f32 - 1.0) / 2.0;
    let outer_r = size as f32 * 0.36;
    let ring_w = (size as f32 * 0.045).max(2.0);
    let mid_r = size as f32 * 0.22;
    let inner_r = size as f32 * 0.095;

    let mut img = RgbaImage::from_pixel(size, size, bg);
    for (x, y, pixel) in img.enumerate_pixels_mut() {
        let dx = x as f32 - center;
        let dy = y as f32 - center;
        let dist = (dx * dx + dy * dy).sqrt();
        if (dist - outer_r).abs() <= ring_w * 0.55 || (dist - inner_r).abs() <= ring_w * 0.45 {
            *pixel = accent;
        } else if (dist - mid_r).abs() <= ring_w * 0.35 {
            *pixel = soft_ring;
        }
    }

    let mut buf = Vec::new();
    PngEncoder::new(&mut buf)
        .write_image(img.as_raw(), size, size, ColorType::Rgba8.into())
        .map_err(|e| AppError::Internal(format!("default cover encode failed: {e}")))?;
    Ok(buf)
}

fn list_image_names(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            if is_cover_image_filename(&name) && e.path().is_file() {
                Some(name)
            } else {
                None
            }
        })
        .collect()
}

fn find_sidecar_in_dir(dir: &Path, stem: &str) -> Option<PathBuf> {
    let imgs = list_image_names(dir);
    let matched = match_sidecar_cover(stem, &imgs)?;
    let canon = std::fs::canonicalize(dir).ok()?;
    resolve_under(&canon, matched, false).ok()
}

fn read_bounded(path: &Path) -> Option<Vec<u8>> {
    let meta = std::fs::metadata(path).ok()?;
    if meta.len() as usize > MAX_COVER_BYTES {
        return None;
    }
    std::fs::read(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_valid_default_png_for_all_sizes() {
        for size in [CoverSize::Small, CoverSize::Medium, CoverSize::Large] {
            let bytes = generate_default_vinyl_png(size.px()).unwrap();
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            let decoded = image::load_from_memory(&bytes).unwrap();
            assert_eq!(decoded.width(), u32::from(size.px()));
            assert_eq!(decoded.height(), u32::from(size.px()));
        }
    }
}
