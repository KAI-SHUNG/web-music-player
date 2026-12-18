use music_protocol::TrackId;
use sha2::{Digest, Sha256};

/// Normalizes a relative POSIX path and rejects traversal (`..`), empty segments,
/// leading slashes, or backslashes.
pub fn normalize_rel_path(raw: &str) -> Option<String> {
    if raw.is_empty() || raw.contains('\\') || raw.starts_with('/') {
        return None;
    }
    let mut parts = Vec::new();
    for seg in raw.split('/') {
        if seg.is_empty() || seg == "." || seg == ".." || seg.contains('\0') {
            return None;
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        None
    } else {
        Some(parts.join("/"))
    }
}

/// Deterministic TrackId: `trk_<24 lowercase hex of SHA-256("music-player/track/v1/" + rel_path)>`.
pub fn derive_track_id(normalized_rel_path: &str) -> TrackId {
    let mut hasher = Sha256::new();
    hasher.update(b"music-player/track/v1/");
    hasher.update(normalized_rel_path.as_bytes());
    let digest = hasher.finalize();
    let hex = encode_hex(&digest[..12]);
    TrackId::new_unchecked(format!("trk_{hex}"))
}

/// Stable 20-hex library fingerprint derived from canonical music directory path.
pub fn derive_library_id(canonical_music_dir: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(canonical_music_dir.as_bytes());
    let digest = hasher.finalize();
    encode_hex(&digest[..10])
}

pub fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_rejects_traversal_paths() {
        assert_eq!(normalize_rel_path("a.mp3").as_deref(), Some("a.mp3"));
        assert_eq!(
            normalize_rel_path("album/01 - song.flac").as_deref(),
            Some("album/01 - song.flac")
        );
        assert!(normalize_rel_path("../secret.mp3").is_none());
        assert!(normalize_rel_path("a/../b.mp3").is_none());
        assert!(normalize_rel_path("/abs.mp3").is_none());
        assert!(normalize_rel_path(r"a\b.mp3").is_none());
    }

    #[test]
    fn derives_valid_deterministic_track_and_library_ids() {
        let id1 = derive_track_id("晴天 - 周杰伦.mp3");
        let id2 = derive_track_id("晴天 - 周杰伦.mp3");
        assert_eq!(id1, id2);
        assert!(id1.is_valid());

        let lib = derive_library_id("/srv/music");
        assert_eq!(lib.len(), 20);
    }
}
