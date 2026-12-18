use leptos::prelude::*;
use music_core::{LyricDocument, PlaybackQueue};
use music_protocol::{PlaybackMode, Track, TrackId};
use std::collections::HashSet;

#[derive(Clone, Copy)]
pub struct AppStore {
    pub ready: RwSignal<bool>,
    pub authenticated: RwSignal<bool>,
    pub auth_busy: RwSignal<bool>,
    pub auth_error: RwSignal<String>,
    pub media_token: RwSignal<Option<String>>,

    pub queue: RwSignal<PlaybackQueue>,
    pub tracks: RwSignal<Vec<Track>>,
    pub current_track: RwSignal<Option<Track>>,
    pub mode: RwSignal<PlaybackMode>,
    pub up_next_set: RwSignal<HashSet<TrackId>>,
    pub queue_status: RwSignal<String>,

    pub is_playing: RwSignal<bool>,
    pub position_secs: RwSignal<f64>,
    pub duration_secs: RwSignal<f64>,
    pub pending_position: RwSignal<Option<f64>>,
    pub volume: RwSignal<f32>,
    pub muted: RwSignal<bool>,

    pub lyric_doc: RwSignal<LyricDocument>,
    pub active_lyric_index: RwSignal<Option<usize>>,
    pub lyric_status: RwSignal<String>,
    pub notice: RwSignal<String>,

    pub search_query: RwSignal<String>,
    pub library_expanded: RwSignal<bool>,
    pub library_loading: RwSignal<bool>,
}

impl AppStore {
    pub fn new() -> Self {
        Self {
            ready: RwSignal::new(false),
            authenticated: RwSignal::new(false),
            auth_busy: RwSignal::new(false),
            auth_error: RwSignal::new(String::new()),
            media_token: RwSignal::new(None),

            queue: RwSignal::new(PlaybackQueue::new()),
            tracks: RwSignal::new(Vec::new()),
            current_track: RwSignal::new(None),
            mode: RwSignal::new(PlaybackMode::Sequential),
            up_next_set: RwSignal::new(HashSet::new()),
            queue_status: RwSignal::new(String::new()),

            is_playing: RwSignal::new(false),
            position_secs: RwSignal::new(0.0),
            duration_secs: RwSignal::new(0.0),
            pending_position: RwSignal::new(None),
            volume: RwSignal::new(1.0),
            muted: RwSignal::new(false),

            lyric_doc: RwSignal::new(LyricDocument::Empty),
            active_lyric_index: RwSignal::new(None),
            lyric_status: RwSignal::new("选择歌曲查看歌词".to_string()),
            notice: RwSignal::new(String::new()),

            search_query: RwSignal::new(String::new()),
            library_expanded: RwSignal::new(false),
            library_loading: RwSignal::new(true),
        }
    }

    pub fn sync_from_queue(&self) {
        self.queue.with_untracked(|q| {
            let tracks = q.tracks().to_vec();
            let current = q.current_track().cloned();
            let mode = q.mode();
            let up_next_set: HashSet<TrackId> = q.up_next().iter().cloned().collect();
            let queue_status = music_core::queue_status_text(&tracks, q.up_next());

            self.tracks.set(tracks);
            self.current_track.set(current);
            self.mode.set(mode);
            self.up_next_set.set(up_next_set);
            self.queue_status.set(queue_status);
        });
    }
}
