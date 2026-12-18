use music_protocol::Track;

/// Case-insensitive substring filter over title, artist, album, and file_name.
/// Returns indices into `tracks` so callers preserve library ordering without cloning tracks.
pub fn filter_track_indices(tracks: &[Track], query: &str) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return Vec::new();
    }

    tracks
        .iter()
        .enumerate()
        .filter_map(|(idx, track)| {
            if track_matches_lower(track, &needle) {
                Some(idx)
            } else {
                None
            }
        })
        .collect()
}

fn track_matches_lower(track: &Track, needle_lower: &str) -> bool {
    if track.title.to_lowercase().contains(needle_lower)
        || track.file_name.to_lowercase().contains(needle_lower)
    {
        return true;
    }
    if let Some(artist) = &track.artist {
        if artist.to_lowercase().contains(needle_lower) {
            return true;
        }
    }
    if let Some(album) = &track.album {
        if album.to_lowercase().contains(needle_lower) {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_protocol::{AudioFormat, Timestamp, TrackId};

    fn track(n: u8, title: &str, artist: Option<&str>, album: Option<&str>) -> Track {
        Track {
            id: TrackId::parse(&format!("trk_{:024x}", n)).unwrap(),
            file_name: format!("{title}.mp3"),
            rel_path: format!("{title}.mp3"),
            title: title.into(),
            artist: artist.map(str::to_string),
            album: album.map(str::to_string),
            duration_ms: None,
            format: AudioFormat::Mp3,
            bitrate_kbps: None,
            file_size: 100,
            has_cover: false,
            cover_hash: None,
            has_lyrics: false,
            lyrics_hash: None,
            added_at: Timestamp::from_second(1_700_000_000).unwrap(),
            mtime_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn filters_by_title_artist_album_and_filename() {
        let tracks = vec![
            track(1, "晴天", Some("周杰伦"), Some("叶惠美")),
            track(2, "Yellow", Some("Coldplay"), Some("Parachutes")),
        ];
        assert_eq!(filter_track_indices(&tracks, "  "), Vec::<usize>::new());
        assert_eq!(filter_track_indices(&tracks, "周杰伦"), vec![0]);
        assert_eq!(filter_track_indices(&tracks, "PARACHUTES"), vec![1]);
        assert_eq!(filter_track_indices(&tracks, "yellow"), vec![1]);
    }
}
