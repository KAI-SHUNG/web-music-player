use crate::LyricLine;
use music_protocol::{LockScreenLyricsMode, Track};

pub const DEFAULT_METADATA_THROTTLE_MS: u64 = 500;
const FALLBACK_ARTIST: &str = "未知歌手";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BilingualLyricStyle {
    /// Show only the primary (first) line so lock-screen cards stay crisp.
    #[default]
    PrimaryOnly,
    /// Prefer translation/secondary line when present, falling back to primary.
    PreferTranslation,
    /// Join primary and translation with " / ".
    InlineSlash,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NowPlayingText {
    pub title: String,
    pub artist: String,
    pub album: String,
}

/// Pure projector turning track metadata + current lyric line into OS Now Playing card fields
/// (iOS Lock Screen / Control Center / Dynamic Island / Apple Watch / CarPlay / Windows SMTC).
pub fn project_now_playing(
    track: &Track,
    active_line: Option<&LyricLine>,
    mode: LockScreenLyricsMode,
    bilingual: BilingualLyricStyle,
) -> NowPlayingText {
    let raw_artist = track
        .artist
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let raw_album = track
        .album
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let standard_artist = raw_artist.unwrap_or(FALLBACK_ARTIST).to_string();
    let standard_album = raw_album.unwrap_or("").to_string();
    let artist_and_album = match (raw_artist, raw_album) {
        (Some(a), Some(al)) => format!("{a} · {al}"),
        (Some(a), None) => a.to_string(),
        (None, Some(al)) => al.to_string(),
        (None, None) => String::new(),
    };

    let lyric_snippet = active_line.and_then(|line| format_lyric_for_card(line, bilingual));

    match (mode, lyric_snippet) {
        (LockScreenLyricsMode::Off, _) | (_, None) => NowPlayingText {
            title: track.title.clone(),
            artist: standard_artist,
            album: standard_album,
        },
        (LockScreenLyricsMode::ArtistLine, Some(lyric)) => NowPlayingText {
            title: track.title.clone(),
            artist: lyric,
            album: artist_and_album,
        },
        (LockScreenLyricsMode::TitleLine, Some(lyric)) => {
            let subtitle = match raw_artist {
                Some(a) => format!("{} · {}", track.title, a),
                None => track.title.clone(),
            };
            NowPlayingText {
                title: lyric,
                artist: subtitle,
                album: standard_album,
            }
        }
    }
}

fn format_lyric_for_card(line: &LyricLine, style: BilingualLyricStyle) -> Option<String> {
    let primary = line.primary_text.trim();
    let secondary = line
        .secondary_text
        .as_deref()
        .map(|s| s.lines().next().unwrap_or("").trim())
        .filter(|s| !s.is_empty());

    let chosen = match style {
        BilingualLyricStyle::PrimaryOnly => {
            if !primary.is_empty() {
                primary.to_string()
            } else {
                secondary?.to_string()
            }
        }
        BilingualLyricStyle::PreferTranslation => match secondary {
            Some(sec) => sec.to_string(),
            None if !primary.is_empty() => primary.to_string(),
            None => return None,
        },
        BilingualLyricStyle::InlineSlash => match (primary.is_empty(), secondary) {
            (false, Some(sec)) => format!("{primary} / {sec}"),
            (false, None) => primary.to_string(),
            (true, Some(sec)) => sec.to_string(),
            (true, None) => return None,
        },
    };

    if chosen.is_empty() {
        None
    } else {
        Some(chosen)
    }
}

/// Pure gate preventing per-frame `MediaMetadata` thrashing on iOS/SMTC.
/// Returns `true` only when the active lyric index changed AND throttle elapsed (or force-flushed on track change).
pub fn should_push_lyric_metadata(
    last_pushed_index: Option<Option<usize>>,
    new_index: Option<usize>,
    last_pushed_at_ms: Option<u64>,
    now_ms: u64,
    min_interval_ms: u64,
) -> bool {
    if last_pushed_index == Some(new_index) {
        return false;
    }
    match last_pushed_at_ms {
        None => true,
        Some(prev) => now_ms.saturating_sub(prev) >= min_interval_ms,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_protocol::{AudioFormat, Timestamp, TrackId};

    fn sample_track() -> Track {
        Track {
            id: TrackId::parse("trk_0123456789abcdef01234567").unwrap(),
            file_name: "晴天 - 周杰伦.mp3".into(),
            rel_path: "晴天 - 周杰伦.mp3".into(),
            title: "晴天".into(),
            artist: Some("周杰伦".into()),
            album: Some("叶惠美".into()),
            duration_ms: Some(269_000),
            format: AudioFormat::Mp3,
            bitrate_kbps: Some(320),
            file_size: 10_000_000,
            has_cover: true,
            cover_hash: Some("a1b2c3d4".into()),
            has_lyrics: true,
            lyrics_hash: Some("deadbeef".into()),
            added_at: Timestamp::from_second(1_700_000_000).unwrap(),
            mtime_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn projects_all_lock_screen_modes_and_fallbacks() {
        let track = sample_track();
        let line = LyricLine {
            time_secs: 5.2,
            text: "故事的小黄花\nLittle yellow flower".into(),
            primary_text: "故事的小黄花".into(),
            secondary_text: Some("Little yellow flower".into()),
        };

        // ArtistLine default
        let a = project_now_playing(
            &track,
            Some(&line),
            LockScreenLyricsMode::ArtistLine,
            BilingualLyricStyle::PrimaryOnly,
        );
        assert_eq!(a.title, "晴天");
        assert_eq!(a.artist, "故事的小黄花");
        assert_eq!(a.album, "周杰伦 · 叶惠美");

        // TitleLine with inline translation
        let t = project_now_playing(
            &track,
            Some(&line),
            LockScreenLyricsMode::TitleLine,
            BilingualLyricStyle::InlineSlash,
        );
        assert_eq!(t.title, "故事的小黄花 / Little yellow flower");
        assert_eq!(t.artist, "晴天 · 周杰伦");
        assert_eq!(t.album, "叶惠美");

        // Intro (None) or empty interlude falls back cleanly to standard track metadata
        let intro = project_now_playing(
            &track,
            None,
            LockScreenLyricsMode::ArtistLine,
            BilingualLyricStyle::PrimaryOnly,
        );
        assert_eq!(intro.title, "晴天");
        assert_eq!(intro.artist, "周杰伦");
        assert_eq!(intro.album, "叶惠美");

        let empty_line = LyricLine {
            time_secs: 20.0,
            text: "   ".into(),
            primary_text: "   ".into(),
            secondary_text: None,
        };
        let interlude = project_now_playing(
            &track,
            Some(&empty_line),
            LockScreenLyricsMode::TitleLine,
            BilingualLyricStyle::PrimaryOnly,
        );
        assert_eq!(interlude, intro);
    }

    #[test]
    fn enforces_lyric_update_throttle_and_change_detection() {
        assert!(should_push_lyric_metadata(None, Some(0), None, 1000, 500));
        // Unchanged index -> false
        assert!(!should_push_lyric_metadata(
            Some(Some(0)),
            Some(0),
            Some(1000),
            2000,
            500
        ));
        // Changed index within throttle window -> false
        assert!(!should_push_lyric_metadata(
            Some(Some(0)),
            Some(1),
            Some(1000),
            1400,
            500
        ));
        // Changed index after throttle window -> true
        assert!(should_push_lyric_metadata(
            Some(Some(0)),
            Some(1),
            Some(1000),
            1500,
            500
        ));
    }
}
