use music_protocol::{PlaybackMode, Track, TrackId};
use std::collections::VecDeque;

/// Formats playback seconds as `m:ss` or `h:mm:ss` (matching existing player format).
pub fn format_time_secs(secs: f64) -> String {
    let total = if secs.is_finite() && secs > 0.0 {
        secs.floor() as u64
    } else {
        0
    };
    let minutes = total / 60;
    let rem_secs = total % 60;
    if minutes >= 60 {
        format!("{}:{:02}:{:02}", minutes / 60, minutes % 60, rem_secs)
    } else {
        format!("{minutes}:{rem_secs:02}")
    }
}

pub fn track_subtitle(track: &Track) -> Option<String> {
    let artist = track
        .artist
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let album = track
        .album
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    match (artist, album) {
        (Some(a), Some(al)) => Some(format!("{a} · {al}")),
        (Some(a), None) => Some(a.to_string()),
        (None, Some(al)) => Some(al.to_string()),
        (None, None) => None,
    }
}

pub fn queue_status_text(tracks: &[Track], up_next: &VecDeque<TrackId>) -> String {
    let Some(first_id) = up_next.front() else {
        return String::new();
    };
    let Some(first) = tracks.iter().find(|t| &t.id == first_id) else {
        return String::new();
    };
    format!("待播 {} 首 · 下一首：{}", up_next.len(), first.title)
}

pub fn library_status_text(total: usize, mode: PlaybackMode) -> String {
    if total == 0 {
        return "目录里没有受支持的音频文件，放入歌曲后点击刷新列表。".to_string();
    }
    let mode_label = match mode {
        PlaybackMode::Sequential => "顺序播放，末尾循环",
        PlaybackMode::Shuffle => "随机播放",
        PlaybackMode::RepeatOne => "单曲循环",
    };
    format!("共 {total} 首 · {mode_label}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_time_correctly() {
        assert_eq!(format_time_secs(-5.0), "0:00");
        assert_eq!(format_time_secs(f64::NAN), "0:00");
        assert_eq!(format_time_secs(5.9), "0:05");
        assert_eq!(format_time_secs(269.0), "4:29");
        assert_eq!(format_time_secs(3665.0), "1:01:05");
    }
}
