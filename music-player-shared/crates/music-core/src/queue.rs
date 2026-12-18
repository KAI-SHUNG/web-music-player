use music_protocol::{PlaybackMode, Track, TrackId};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};

pub const MAX_HISTORY: usize = 200;
pub const MAX_FORWARD: usize = 200;

/// Injectable RNG interface for deterministic shuffle testing without heavy dependencies.
pub trait ShuffleRng {
    /// Returns a pseudorandom integer in `0..upper_exclusive`.
    fn next_usize(&mut self, upper_exclusive: usize) -> usize;
}

/// Fast, zero-dependency, WASM-safe SplitMix64 RNG.
#[derive(Debug, Clone)]
pub struct SplitMix64Rng {
    state: u64,
}

impl SplitMix64Rng {
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9e37_79b9_7f4a_7c15
            } else {
                seed
            },
        }
    }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

impl ShuffleRng for SplitMix64Rng {
    fn next_usize(&mut self, upper_exclusive: usize) -> usize {
        if upper_exclusive <= 1 {
            return 0;
        }
        (self.next_u64() as usize) % upper_exclusive
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextTrigger {
    Manual,
    TrackEnded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransitionReason {
    Select,
    Next,
    History,
}

/// Serializable queue snapshot for local persistence across page reloads / app restarts.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct QueueSnapshot {
    pub library_id: Option<String>,
    pub current: Option<TrackId>,
    pub mode: PlaybackMode,
    pub up_next: Vec<TrackId>,
    pub history: Vec<TrackId>,
    pub forward: Vec<TrackId>,
    pub shuffle_order: Vec<TrackId>,
    pub shuffle_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryMergeOutcome {
    pub library_changed: bool,
    pub current_removed: bool,
}

/// Authoritative playback queue state machine shared by Web/iOS PWA and Windows clients.
///
/// Priority order on `next`:
/// `RepeatOne` (only on `TrackEnded`) > `up_next` (FIFO) > `forward` (LIFO) > `shuffle_order` / sequential.
#[derive(Debug, Clone, Default)]
pub struct PlaybackQueue {
    library_id: Option<String>,
    tracks: Vec<Track>,
    current: Option<TrackId>,
    mode: PlaybackMode,
    up_next: VecDeque<TrackId>,
    history: VecDeque<TrackId>,
    forward: VecDeque<TrackId>,
    shuffle_order: VecDeque<TrackId>,
    shuffle_ready: bool,
}

impl PlaybackQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn library_id(&self) -> Option<&str> {
        self.library_id.as_deref()
    }

    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    pub fn current_id(&self) -> Option<&TrackId> {
        self.current.as_ref()
    }

    pub fn current_track(&self) -> Option<&Track> {
        let id = self.current.as_ref()?;
        self.tracks.iter().find(|t| &t.id == id)
    }

    pub fn current_index(&self) -> Option<usize> {
        let id = self.current.as_ref()?;
        self.tracks.iter().position(|t| &t.id == id)
    }

    pub fn mode(&self) -> PlaybackMode {
        self.mode
    }

    pub fn up_next(&self) -> &VecDeque<TrackId> {
        &self.up_next
    }

    pub fn history(&self) -> &VecDeque<TrackId> {
        &self.history
    }

    pub fn forward(&self) -> &VecDeque<TrackId> {
        &self.forward
    }

    pub fn shuffle_order(&self) -> &VecDeque<TrackId> {
        &self.shuffle_order
    }

    pub fn is_up_next(&self, id: &TrackId) -> bool {
        self.up_next.iter().any(|x| x == id)
    }

    pub fn has_track(&self, id: &TrackId) -> bool {
        self.tracks.iter().any(|t| &t.id == id)
    }

    pub fn clear_selection(&mut self) {
        self.current = None;
    }

    /// Directly selects a track (e.g. clicking a row in the library or search results).
    pub fn select(&mut self, id: &TrackId) -> Option<&Track> {
        if !self.has_track(id) {
            return None;
        }
        self.transition_to(id.clone(), true, TransitionReason::Select);
        self.current_track()
    }

    /// Toggle a track in the FIFO "Up Next" queue without interrupting current playback.
    /// Returns `Some(true)` if added, `Some(false)` if removed, `None` if track does not exist.
    pub fn toggle_up_next(&mut self, id: &TrackId) -> Option<bool> {
        if !self.has_track(id) {
            return None;
        }
        if let Some(pos) = self.up_next.iter().position(|x| x == id) {
            self.up_next.remove(pos);
            Some(false)
        } else {
            self.up_next.push_back(id.clone());
            Some(true)
        }
    }

    /// Cycle playback mode: Sequential -> Shuffle -> RepeatOne -> Sequential.
    pub fn cycle_mode(&mut self, rng: &mut dyn ShuffleRng) -> PlaybackMode {
        let next_mode = match self.mode {
            PlaybackMode::Sequential => PlaybackMode::Shuffle,
            PlaybackMode::Shuffle => PlaybackMode::RepeatOne,
            PlaybackMode::RepeatOne => PlaybackMode::Sequential,
        };
        self.set_mode(next_mode, rng);
        next_mode
    }

    pub fn set_mode(&mut self, mode: PlaybackMode, rng: &mut dyn ShuffleRng) {
        if self.mode == mode {
            return;
        }
        let shuffle_changed =
            (self.mode == PlaybackMode::Shuffle) != (mode == PlaybackMode::Shuffle);
        self.mode = mode;
        if shuffle_changed {
            self.forward.clear();
            if self.mode == PlaybackMode::Shuffle {
                self.start_shuffle_round(false, rng);
            } else {
                self.shuffle_order.clear();
                self.shuffle_ready = false;
            }
        }
    }

    /// Advance to the next track according to priority rules.
    pub fn next(&mut self, trigger: NextTrigger, rng: &mut dyn ShuffleRng) -> Option<&Track> {
        if self.tracks.is_empty() {
            return None;
        }

        if trigger == NextTrigger::TrackEnded
            && self.mode == PlaybackMode::RepeatOne
            && self.current.is_some()
        {
            return self.current_track();
        }

        while let Some(id) = self.up_next.pop_front() {
            if self.has_track(&id) {
                self.transition_to(id, true, TransitionReason::Next);
                return self.current_track();
            }
        }

        while let Some(id) = self.forward.pop_back() {
            if self.has_track(&id) && self.current.as_ref() != Some(&id) {
                self.transition_to(id, true, TransitionReason::History);
                return self.current_track();
            }
        }

        if self.mode != PlaybackMode::Shuffle || self.tracks.len() == 1 {
            let next_idx = match self.current_index() {
                Some(idx) => (idx + 1) % self.tracks.len(),
                None => 0,
            };
            let id = self.tracks[next_idx].id.clone();
            self.transition_to(id, true, TransitionReason::Next);
            return self.current_track();
        }

        if !self.shuffle_ready {
            self.start_shuffle_round(false, rng);
        }
        if self.shuffle_order.is_empty() {
            self.start_shuffle_round(true, rng);
        }

        while let Some(id) = self.shuffle_order.pop_front() {
            if self.has_track(&id) {
                self.transition_to(id, true, TransitionReason::Next);
                return self.current_track();
            }
        }

        // Fallback if shuffle_order had only stale IDs
        self.start_shuffle_round(true, rng);
        if let Some(id) = self.shuffle_order.pop_front() {
            self.transition_to(id, true, TransitionReason::Next);
            return self.current_track();
        }

        None
    }

    /// Step back along playback history; falls back to sequential wrap-around when history is empty.
    pub fn previous(&mut self) -> Option<&Track> {
        if self.tracks.is_empty() {
            return None;
        }

        let target = loop {
            match self.history.pop_back() {
                Some(id) if self.has_track(&id) => break id,
                Some(_) => continue,
                None => {
                    let prev_idx = match self.current_index() {
                        Some(idx) => (idx + self.tracks.len() - 1) % self.tracks.len(),
                        None => 0,
                    };
                    break self.tracks[prev_idx].id.clone();
                }
            }
        };

        if let Some(cur) = self.current.clone() {
            if cur != target {
                self.forward.push_back(cur);
                while self.forward.len() > MAX_FORWARD {
                    self.forward.pop_front();
                }
            }
        }

        self.transition_to(target, false, TransitionReason::History);
        self.current_track()
    }

    /// Incrementally merge a refreshed library while preserving track order and remaining shuffle order.
    pub fn apply_library_update(
        &mut self,
        incoming_library_id: Option<String>,
        incoming: Vec<Track>,
        rng: &mut dyn ShuffleRng,
    ) -> LibraryMergeOutcome {
        let changed_folder = matches!(
            (&self.library_id, &incoming_library_id),
            (Some(old), Some(new)) if !old.is_empty() && !new.is_empty() && old != new
        );

        let old_current = self.current.clone();
        let previous_ids: HashSet<TrackId> = self.tracks.iter().map(|t| t.id.clone()).collect();
        let mut by_id: HashMap<TrackId, Track> = HashMap::with_capacity(incoming.len());
        let mut incoming_order: Vec<TrackId> = Vec::with_capacity(incoming.len());
        for track in incoming {
            if !by_id.contains_key(&track.id) {
                incoming_order.push(track.id.clone());
                by_id.insert(track.id.clone(), track);
            }
        }

        let mut merged = Vec::with_capacity(by_id.len());
        let mut seen = HashSet::with_capacity(by_id.len());
        if !changed_folder {
            for old_track in &self.tracks {
                if let Some(fresh) = by_id.get(&old_track.id) {
                    merged.push(fresh.clone());
                    seen.insert(old_track.id.clone());
                }
            }
        }
        for id in &incoming_order {
            if !seen.contains(id) {
                if let Some(fresh) = by_id.get(id) {
                    merged.push(fresh.clone());
                    seen.insert(id.clone());
                }
            }
        }

        self.tracks = merged;
        if let Some(lib_id) = incoming_library_id {
            if !lib_id.is_empty() {
                self.library_id = Some(lib_id);
            }
        }

        if changed_folder {
            self.history.clear();
            self.forward.clear();
            self.up_next.clear();
            self.shuffle_order.clear();
            self.shuffle_ready = false;
            self.current = None;
        } else {
            self.history.retain(|id| by_id.contains_key(id));
            self.forward.retain(|id| by_id.contains_key(id));
            self.up_next.retain(|id| by_id.contains_key(id));
            if let Some(cur) = &self.current {
                if !by_id.contains_key(cur) {
                    self.current = None;
                }
            }
        }

        if self.mode == PlaybackMode::Shuffle {
            if !self.shuffle_ready {
                self.start_shuffle_round(false, rng);
            } else {
                self.shuffle_order.retain(|id| by_id.contains_key(id));
                let mut added: Vec<TrackId> = incoming_order
                    .into_iter()
                    .filter(|id| !previous_ids.contains(id) && self.current.as_ref() != Some(id))
                    .collect();
                fisher_yates(&mut added, rng);
                self.shuffle_order.extend(added);
            }
        }

        let current_removed = old_current.is_some() && self.current.is_none();
        LibraryMergeOutcome {
            library_changed: changed_folder,
            current_removed,
        }
    }

    pub fn export_snapshot(&self) -> QueueSnapshot {
        QueueSnapshot {
            library_id: self.library_id.clone(),
            current: self.current.clone(),
            mode: self.mode,
            up_next: self.up_next.iter().cloned().collect(),
            history: self.history.iter().cloned().collect(),
            forward: self.forward.iter().cloned().collect(),
            shuffle_order: self.shuffle_order.iter().cloned().collect(),
            shuffle_ready: self.shuffle_ready,
        }
    }

    /// Restore a saved snapshot against a known track list.
    pub fn restore_snapshot(
        &mut self,
        tracks: Vec<Track>,
        snapshot: QueueSnapshot,
        rng: &mut dyn ShuffleRng,
    ) {
        self.tracks = tracks;
        let valid: HashSet<TrackId> = self.tracks.iter().map(|t| t.id.clone()).collect();
        self.library_id = snapshot.library_id;
        self.mode = snapshot.mode;
        self.current = snapshot.current.filter(|id| valid.contains(id));

        self.history = snapshot
            .history
            .into_iter()
            .filter(|id| valid.contains(id))
            .collect();
        while self.history.len() > MAX_HISTORY {
            self.history.pop_front();
        }

        self.forward = snapshot
            .forward
            .into_iter()
            .filter(|id| valid.contains(id))
            .collect();
        while self.forward.len() > MAX_FORWARD {
            self.forward.pop_front();
        }

        let mut seen_up_next = HashSet::new();
        self.up_next = snapshot
            .up_next
            .into_iter()
            .filter(|id| valid.contains(id) && seen_up_next.insert(id.clone()))
            .collect();

        let mut seen_shuffle = HashSet::new();
        self.shuffle_order = snapshot
            .shuffle_order
            .into_iter()
            .filter(|id| valid.contains(id) && seen_shuffle.insert(id.clone()))
            .collect();
        self.shuffle_ready = snapshot.shuffle_ready;

        if self.mode == PlaybackMode::Shuffle && !self.shuffle_ready {
            self.start_shuffle_round(false, rng);
        }
    }

    fn transition_to(&mut self, next: TrackId, remember: bool, reason: TransitionReason) {
        if remember {
            if let Some(cur) = self.current.clone() {
                if cur != next {
                    self.history.push_back(cur);
                    while self.history.len() > MAX_HISTORY {
                        self.history.pop_front();
                    }
                }
            }
        }

        self.current = Some(next.clone());

        if reason != TransitionReason::History {
            if let Some(pos) = self.shuffle_order.iter().position(|id| id == &next) {
                self.shuffle_order.remove(pos);
            }
            match reason {
                TransitionReason::Select => self.forward.clear(),
                TransitionReason::Next => self.forward.retain(|id| id != &next),
                TransitionReason::History => {}
            }
            if let Some(pos) = self.up_next.iter().position(|id| id == &next) {
                self.up_next.remove(pos);
            }
        }
    }

    fn start_shuffle_round(&mut self, include_current: bool, rng: &mut dyn ShuffleRng) {
        let mut pool: Vec<TrackId> = self
            .tracks
            .iter()
            .filter(|t| include_current || self.current.as_ref() != Some(&t.id))
            .map(|t| t.id.clone())
            .collect();
        fisher_yates(&mut pool, rng);
        if pool.len() > 1 && self.current.as_ref() == Some(&pool[0]) {
            pool.swap(0, 1);
        }
        self.shuffle_order = pool.into_iter().collect();
        self.shuffle_ready = true;
    }
}

fn fisher_yates<T>(slice: &mut [T], rng: &mut dyn ShuffleRng) {
    if slice.len() <= 1 {
        return;
    }
    for i in (1..slice.len()).rev() {
        let j = rng.next_usize(i + 1);
        slice.swap(i, j);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use music_protocol::{AudioFormat, Timestamp};

    fn make_track(n: u8) -> Track {
        let id = TrackId::parse(&format!("trk_{:024x}", n)).unwrap();
        Track {
            id,
            file_name: format!("song_{n}.mp3"),
            rel_path: format!("song_{n}.mp3"),
            title: format!("Song {n}"),
            artist: Some(format!("Artist {n}")),
            album: None,
            duration_ms: Some(180_000),
            format: AudioFormat::Mp3,
            bitrate_kbps: Some(320),
            file_size: 1024,
            has_cover: false,
            cover_hash: None,
            has_lyrics: false,
            lyrics_hash: None,
            added_at: Timestamp::from_second(1_700_000_000).unwrap(),
            mtime_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn stable_shuffle_does_not_repeat_within_round_or_across_round_boundary() {
        let mut rng = SplitMix64Rng::new(42);
        let mut q = PlaybackQueue::new();
        let tracks: Vec<Track> = (1..=6).map(make_track).collect();
        q.apply_library_update(Some("lib1".into()), tracks.clone(), &mut rng);
        q.select(&tracks[0].id);
        q.set_mode(PlaybackMode::Shuffle, &mut rng);

        let mut seen = HashSet::new();
        seen.insert(tracks[0].id.clone());
        let mut last = tracks[0].id.clone();

        for _ in 0..5 {
            let t = q.next(NextTrigger::TrackEnded, &mut rng).unwrap();
            assert!(seen.insert(t.id.clone()), "duplicate track in shuffle round");
            last = t.id.clone();
        }
        assert_eq!(seen.len(), 6);

        // Next round must not immediately repeat the last track of the previous round
        let first_of_next_round = q.next(NextTrigger::TrackEnded, &mut rng).unwrap();
        assert_ne!(first_of_next_round.id, last);
    }

    #[test]
    fn up_next_takes_priority_over_forward_history_and_shuffle() {
        let mut rng = SplitMix64Rng::new(7);
        let mut q = PlaybackQueue::new();
        let tracks: Vec<Track> = (1..=5).map(make_track).collect();
        q.apply_library_update(Some("lib1".into()), tracks.clone(), &mut rng);

        q.select(&tracks[0].id);
        q.select(&tracks[1].id);
        // Step back so track[1] is in forward stack
        assert_eq!(q.previous().unwrap().id, tracks[0].id);

        // Queue track[4] and track[3] as Up Next
        assert_eq!(q.toggle_up_next(&tracks[4].id), Some(true));
        assert_eq!(q.toggle_up_next(&tracks[3].id), Some(true));
        // Cancel track[4]
        assert_eq!(q.toggle_up_next(&tracks[4].id), Some(false));

        // Up Next (track[3]) beats forward (track[1])
        assert_eq!(q.next(NextTrigger::Manual, &mut rng).unwrap().id, tracks[3].id);
        // Then forward stack resumes (track[1])
        assert_eq!(q.next(NextTrigger::Manual, &mut rng).unwrap().id, tracks[1].id);
    }

    #[test]
    fn direct_select_preserves_remaining_shuffle_relative_order() {
        let mut rng = SplitMix64Rng::new(99);
        let mut q = PlaybackQueue::new();
        let tracks: Vec<Track> = (1..=6).map(make_track).collect();
        q.apply_library_update(Some("lib1".into()), tracks.clone(), &mut rng);
        q.select(&tracks[0].id);
        q.set_mode(PlaybackMode::Shuffle, &mut rng);

        let before: Vec<TrackId> = q.shuffle_order().iter().cloned().collect();
        let picked = before[2].clone();
        q.select(&picked);

        let expected: Vec<TrackId> = before.into_iter().filter(|id| id != &picked).collect();
        let after: Vec<TrackId> = q.shuffle_order().iter().cloned().collect();
        assert_eq!(after, expected);
    }

    #[test]
    fn repeat_one_repeats_on_track_ended_but_advances_on_manual_next() {
        let mut rng = SplitMix64Rng::new(1);
        let mut q = PlaybackQueue::new();
        let tracks: Vec<Track> = (1..=3).map(make_track).collect();
        q.apply_library_update(Some("lib1".into()), tracks.clone(), &mut rng);
        q.select(&tracks[0].id);
        q.set_mode(PlaybackMode::RepeatOne, &mut rng);

        assert_eq!(
            q.next(NextTrigger::TrackEnded, &mut rng).unwrap().id,
            tracks[0].id
        );
        assert_eq!(
            q.next(NextTrigger::Manual, &mut rng).unwrap().id,
            tracks[1].id
        );
    }

    #[test]
    fn library_update_preserves_order_and_appends_new_tracks_without_reshuffling() {
        let mut rng = SplitMix64Rng::new(123);
        let mut q = PlaybackQueue::new();
        let initial = vec![make_track(1), make_track(2), make_track(3)];
        q.apply_library_update(Some("libA".into()), initial.clone(), &mut rng);
        q.select(&initial[0].id);
        q.set_mode(PlaybackMode::Shuffle, &mut rng);
        let remaining_before: Vec<TrackId> = q.shuffle_order().iter().cloned().collect();

        // Refresh removes track 2, keeps 1 & 3, adds 4
        let updated = vec![make_track(3), make_track(1), make_track(4)];
        let outcome = q.apply_library_update(Some("libA".into()), updated, &mut rng);
        assert!(!outcome.library_changed);
        assert!(!outcome.current_removed);

        // Surviving order stays [1, 3], new track 4 appended at end
        let ids: Vec<TrackId> = q.tracks().iter().map(|t| t.id.clone()).collect();
        assert_eq!(ids, vec![make_track(1).id, make_track(3).id, make_track(4).id]);

        // Shuffle order keeps surviving prefix in original relative order, with track 4 appended
        let expected_prefix: Vec<TrackId> = remaining_before
            .into_iter()
            .filter(|id| id != &make_track(2).id)
            .collect();
        let shuffle_after: Vec<TrackId> = q.shuffle_order().iter().cloned().collect();
        assert_eq!(&shuffle_after[..expected_prefix.len()], &expected_prefix[..]);
        assert_eq!(shuffle_after.last(), Some(&make_track(4).id));

        // Changing library_id resets selection and queues
        let reset = q.apply_library_update(Some("libB".into()), vec![make_track(1)], &mut rng);
        assert!(reset.library_changed);
        assert!(reset.current_removed);
        assert!(q.current_id().is_none());
    }
}
