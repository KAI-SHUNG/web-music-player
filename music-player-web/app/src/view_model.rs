use music_core::{filter_track_indices, library_status_text};
use music_protocol::{PlaybackMode, Track};

pub fn compute_search_results(tracks: &[Track], query: &str) -> (Vec<Track>, String) {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return (Vec::new(), String::new());
    }
    let indices = filter_track_indices(tracks, trimmed);
    let status = if indices.is_empty() {
        "没有找到匹配的歌曲".to_string()
    } else {
        format!("找到 {} 首", indices.len())
    };
    let matched = indices.into_iter().map(|i| tracks[i].clone()).collect();
    (matched, status)
}

pub fn compute_library_status(tracks: &[Track], mode: PlaybackMode, loading: bool) -> String {
    if loading && tracks.is_empty() {
        "正在读取歌曲…".to_string()
    } else {
        library_status_text(tracks.len(), mode)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_loading_and_empty_status() {
        assert_eq!(
            compute_library_status(&[], PlaybackMode::Sequential, true),
            "正在读取歌曲…"
        );
        assert!(
            compute_library_status(&[], PlaybackMode::Sequential, false).contains("没有受支持的音频文件")
        );
    }
}
