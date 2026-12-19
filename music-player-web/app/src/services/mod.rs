use crate::audio::{AudioEvent, WebAudioPort};
use crate::backend::HttpGateway;
use crate::media_session::{
    MediaArtworkEntry, MediaCardMetadata, MediaPlaybackState, MediaRemoteCommand,
    SystemMediaBridge, WebMediaSessionBridge,
};
use crate::storage::{self, StoredAuth, StoredPlayback};
use crate::store::AppStore;
use crate::sync::SyncController;
use leptos::prelude::*;
use music_core::{
    parse_lrc, project_now_playing, should_push_lyric_metadata, BilingualLyricStyle, LyricDocument,
    NextTrigger, SplitMix64Rng, DEFAULT_METADATA_THROTTLE_MS,
};
use music_protocol::{
    CoverSize, ErrorCode, LockScreenLyricsMode, PlaybackMode, Timestamp, Track, TrackId,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen_futures::spawn_local;

/// Pre-refresh media token when remaining lifetime drops below 30 minutes.
const MEDIA_TOKEN_REFRESH_THRESHOLD_MS: f64 = 30.0 * 60.0 * 1000.0;

/// Thread-local copyable handle to `WebServices` for Leptos 0.7 Context & Callbacks.
#[derive(Clone, Copy)]
pub struct ServicesHandle(StoredValue<WebServices, LocalStorage>);

impl ServicesHandle {
    pub fn new(svc: WebServices) -> Self {
        Self(StoredValue::new_local(svc))
    }

    pub fn with<R>(&self, f: impl FnOnce(&WebServices) -> R) -> R {
        self.0.with_value(f)
    }
}

#[derive(Clone)]
pub struct WebServices {
    store: AppStore,
    gateway: HttpGateway,
    audio: WebAudioPort,
    media_session: WebMediaSessionBridge,
    sync: SyncController,
    rng: Rc<RefCell<SplitMix64Rng>>,
    lyric_req_seq: Rc<Cell<u64>>,
    refresh_req_seq: Rc<Cell<u64>>,
    last_saved_ms: Rc<Cell<f64>>,
    state_restored: Rc<Cell<bool>>,
    media_token_expires_ms: Rc<Cell<f64>>,
    media_token_refreshing: Rc<Cell<bool>>,
    media_retry_attempted: Rc<Cell<bool>>,
    last_ms_lyric_idx: Rc<Cell<Option<Option<usize>>>>,
    last_ms_pushed_ms: Rc<Cell<Option<u64>>>,
}

impl WebServices {
    pub fn new(store: AppStore, api_base: &str) -> Result<Self, String> {
        let seed = (js_sys::Date::now() as u64) ^ 0x5a5a_a5a5_1234_5678;
        let svc = Self {
            store,
            gateway: HttpGateway::new(api_base),
            audio: WebAudioPort::new()?,
            media_session: WebMediaSessionBridge::new(),
            sync: SyncController::new(),
            rng: Rc::new(RefCell::new(SplitMix64Rng::new(seed))),
            lyric_req_seq: Rc::new(Cell::new(0)),
            refresh_req_seq: Rc::new(Cell::new(0)),
            last_saved_ms: Rc::new(Cell::new(0.0)),
            state_restored: Rc::new(Cell::new(false)),
            media_token_expires_ms: Rc::new(Cell::new(0.0)),
            media_token_refreshing: Rc::new(Cell::new(false)),
            media_retry_attempted: Rc::new(Cell::new(false)),
            last_ms_lyric_idx: Rc::new(Cell::new(None)),
            last_ms_pushed_ms: Rc::new(Cell::new(None)),
        };
        svc.wire_audio_events();
        svc.wire_media_session();
        Ok(svc)
    }

    fn wire_media_session(&self) {
        let svc = self.clone();
        self.media_session
            .register_handlers(Rc::new(move |cmd| match cmd {
                MediaRemoteCommand::Play => {
                    if !svc.store.authenticated.get_untracked() {
                        return;
                    }
                    if svc.store.current_track.get_untracked().is_none() {
                        svc.play_next();
                    } else if svc.audio.is_paused() {
                        svc.play_audio_sync();
                    }
                }
                MediaRemoteCommand::Pause => {
                    svc.audio.pause();
                    svc.media_session
                        .update_playback_state(MediaPlaybackState::Paused);
                }
                MediaRemoteCommand::Stop => {
                    svc.audio.pause();
                    svc.seek_to(0.0);
                    svc.media_session
                        .update_playback_state(MediaPlaybackState::Paused);
                }
                // Synchronous track switch + play() to keep iOS remote-control activation context alive.
                MediaRemoteCommand::NextTrack => svc.play_next(),
                MediaRemoteCommand::PreviousTrack => svc.play_previous(),
                MediaRemoteCommand::SeekTo(secs) => svc.seek_to(secs),
            }));
    }

    fn wire_audio_events(&self) {
        let svc = self.clone();
        self.audio.bind_events(Rc::new(move |ev| match ev {
            AudioEvent::LoadedMetadata { duration } => {
                if duration.is_finite() && duration > 0.0 {
                    svc.store.duration_secs.set(duration);
                }
                if let Some(pending) = svc.store.pending_position.get_untracked() {
                    svc.audio.set_current_time(pending);
                    svc.store.pending_position.set(None);
                    svc.store.position_secs.set(svc.audio.current_time());
                }
                svc.media_retry_attempted.set(false);
                svc.update_active_lyric();
                svc.sync_media_position();
                svc.persist_state(true);
            }
            AudioEvent::DurationChange { duration } => {
                if duration.is_finite() && duration > 0.0 {
                    svc.store.duration_secs.set(duration);
                    svc.sync_media_position();
                }
            }
            AudioEvent::TimeUpdate { current_time } => {
                if svc.store.pending_position.get_untracked().is_none() {
                    svc.store.position_secs.set(current_time);
                }
                svc.update_active_lyric();
                svc.ensure_fresh_media_token_bg();
                svc.persist_state(false);
            }
            AudioEvent::Seeked { current_time } => {
                svc.store.position_secs.set(current_time);
                svc.update_active_lyric();
                svc.sync_media_position();
                svc.persist_state(true);
            }
            AudioEvent::Play => {
                svc.store.notice.set(String::new());
                let playing = !svc.audio.is_paused();
                svc.store.is_playing.set(playing);
                if playing {
                    svc.media_session
                        .update_playback_state(MediaPlaybackState::Playing);
                }
                svc.sync_media_position();
                svc.persist_state(true);
            }
            AudioEvent::Playing => {
                let playing = !svc.audio.is_paused();
                svc.store.is_playing.set(playing);
                if playing {
                    svc.media_session
                        .update_playback_state(MediaPlaybackState::Playing);
                }
                svc.sync_media_position();
            }
            AudioEvent::Pause { ended } => {
                // A natural finish dispatches pause before ended. Keep the system media
                // session playing until the ended handler can start the next track.
                if ended || !svc.audio.is_paused() {
                    return;
                }
                svc.store.is_playing.set(false);
                svc.media_session
                    .update_playback_state(MediaPlaybackState::Paused);
                svc.sync_media_position();
                svc.persist_state(true);
            }
            AudioEvent::Waiting => {
                // Keep OS media card playbackState unchanged during buffering/track transitions.
                svc.store.is_playing.set(false);
            }
            AudioEvent::Ended => {
                svc.store.is_playing.set(false);
                svc.play_next_with_trigger(NextTrigger::TrackEnded);
            }
            AudioEvent::VolumeChange { volume, muted } => {
                svc.store.volume.set(volume);
                svc.store.muted.set(muted);
                svc.persist_state(true);
            }
            AudioEvent::Error => {
                svc.store.is_playing.set(false);
                if svc.try_recover_expired_media_token() {
                    return;
                }
                svc.media_session
                    .update_playback_state(MediaPlaybackState::Paused);
                if svc.store.current_track.get_untracked().is_some() {
                    svc.store
                        .notice
                        .set("音频读取失败或格式不受支持，请检查文件，或选择另一首。".to_string());
                }
            }
        }));
    }

    pub fn bootstrap(&self) {
        let svc = self.clone();
        spawn_local(async move {
            let api_base = svc.gateway.api_base();
            if let Some(saved) = storage::load_auth(&api_base) {
                svc.gateway.set_token(Some(saved.token));
                match svc.gateway.session().await {
                    Ok(_) => {
                        if let Ok(mt) = svc.gateway.issue_media_token().await {
                            svc.set_media_token(mt.token, mt.expires_at);
                        }
                        svc.unlock_and_load().await;
                    }
                    Err(e) if e.code == Some(ErrorCode::Unauthorized) => {
                        svc.lock_player(String::new());
                    }
                    Err(_) => {
                        svc.lock_player("无法连接服务器，请稍后重试".to_string());
                    }
                }
            } else {
                svc.lock_player(String::new());
            }
            svc.store.ready.set(true);
        });
    }

    pub fn login(&self, password: String) {
        if password.is_empty() {
            self.store.auth_error.set("请输入访问密码".to_string());
            return;
        }
        let svc = self.clone();
        self.store.auth_busy.set(true);
        self.store.auth_error.set(String::new());

        spawn_local(async move {
            match svc.gateway.login(password).await {
                Ok(resp) => {
                    svc.gateway.set_token(Some(resp.token.clone()));
                    storage::save_auth(Some(&StoredAuth {
                        token: resp.token,
                        session_id: resp.session.id.to_string(),
                        api_base: svc.gateway.api_base(),
                    }));
                    svc.set_media_token(resp.media_token.token, resp.media_token.expires_at);
                    svc.store.auth_busy.set(false);
                    svc.unlock_and_load().await;
                }
                Err(err) => {
                    svc.store.auth_busy.set(false);
                    svc.store.auth_error.set(err.message);
                }
            }
        });
    }

    pub fn logout(&self) {
        let svc = self.clone();
        self.lock_player(String::new());
        spawn_local(async move {
            let _ = svc.gateway.logout().await;
            svc.gateway.set_token(None);
        });
    }

    pub fn lock_player(&self, message: String) {
        self.audio.clear_src();
        self.media_session.clear();
        self.sync.disconnect();
        self.store.authenticated.set(false);
        self.store.is_playing.set(false);
        self.store.media_token.set(None);
        self.media_token_expires_ms.set(0.0);
        self.media_token_refreshing.set(false);
        self.media_retry_attempted.set(false);
        self.last_ms_lyric_idx.set(None);
        self.last_ms_pushed_ms.set(None);
        self.store.auth_error.set(message);
        self.store.auth_busy.set(false);
        self.state_restored.set(false);
        self.lyric_req_seq
            .set(self.lyric_req_seq.get().wrapping_add(1));
        self.refresh_req_seq
            .set(self.refresh_req_seq.get().wrapping_add(1));
        storage::save_auth(None);
    }

    /// Called when PWA / browser tab returns to foreground or regains network connectivity.
    pub fn on_app_resume(&self) {
        if !self.store.authenticated.get_untracked() {
            return;
        }
        self.ensure_fresh_media_token_bg();
        self.update_active_lyric();
        self.push_media_metadata(true);
        self.sync_media_position();

        let svc = self.clone();
        spawn_local(async move {
            svc.connect_sse().await;
            svc.load_tracks_inner(None).await;
        });
    }

    fn set_media_token(&self, token: String, expires_at: Timestamp) {
        self.store.media_token.set(Some(token));
        self.media_token_expires_ms
            .set(expires_at.as_millisecond() as f64);
    }

    fn ensure_fresh_media_token_bg(&self) {
        if !self.store.authenticated.get_untracked() || self.media_token_refreshing.get() {
            return;
        }
        let exp = self.media_token_expires_ms.get();
        let now = js_sys::Date::now();
        if exp > 0.0 && exp - now > MEDIA_TOKEN_REFRESH_THRESHOLD_MS {
            return;
        }
        self.media_token_refreshing.set(true);
        let svc = self.clone();
        spawn_local(async move {
            if let Ok(mt) = svc.gateway.issue_media_token().await {
                if svc.store.authenticated.get_untracked() {
                    svc.set_media_token(mt.token, mt.expires_at);
                }
            }
            svc.media_token_refreshing.set(false);
        });
    }

    fn try_recover_expired_media_token(&self) -> bool {
        if !self.store.authenticated.get_untracked() || self.media_retry_attempted.get() {
            return false;
        }
        let Some(track) = self.store.current_track.get_untracked() else {
            return false;
        };
        let exp = self.media_token_expires_ms.get();
        let now = js_sys::Date::now();
        if exp > 0.0 && now + 60_000.0 < exp {
            return false;
        }
        self.media_retry_attempted.set(true);
        let resume_pos = self.store.position_secs.get_untracked();
        let svc = self.clone();
        spawn_local(async move {
            if let Ok(mt) = svc.gateway.issue_media_token().await {
                if svc.store.authenticated.get_untracked() {
                    svc.set_media_token(mt.token, mt.expires_at);
                    svc.load_track_media(&track, true, Some(resume_pos));
                }
            }
        });
        true
    }

    async fn unlock_and_load(&self) {
        self.store.authenticated.set(true);
        self.store.auth_error.set(String::new());
        let saved_playback = if !self.state_restored.get() {
            self.state_restored.set(true);
            storage::load_playback()
        } else {
            None
        };

        if let Some(ref sp) = saved_playback {
            self.audio.set_volume(sp.volume);
            self.audio.set_muted(sp.muted);
            self.store.volume.set(sp.volume);
            self.store.muted.set(sp.muted);
            self.store.search_query.set(sp.query.clone());
            self.store.library_expanded.set(sp.library_expanded);
        }

        self.load_tracks_inner(saved_playback).await;
        self.connect_sse().await;
    }

    async fn connect_sse(&self) {
        let Ok(ticket) = self.gateway.events_ticket().await else {
            return;
        };
        let url = self.gateway.events_url(&ticket.ticket);
        let svc_lib = self.clone();
        let svc_rev = self.clone();
        self.sync.connect(
            &url,
            Rc::new(move || svc_lib.refresh_library(false)),
            Rc::new(move || svc_rev.lock_player("登录状态已失效，请重新输入密码".to_string())),
        );
    }

    pub fn refresh_library(&self, trigger_server_scan: bool) {
        if !self.store.authenticated.get_untracked() {
            return;
        }
        let svc = self.clone();
        spawn_local(async move {
            if trigger_server_scan {
                let _ = svc.gateway.refresh_library().await;
            }
            svc.load_tracks_inner(None).await;
        });
    }

    async fn load_tracks_inner(&self, restore: Option<StoredPlayback>) {
        let seq = self.refresh_req_seq.get().wrapping_add(1);
        self.refresh_req_seq.set(seq);
        self.store.library_loading.set(true);

        match self.gateway.list_tracks().await {
            Ok(resp) => {
                if self.refresh_req_seq.get() != seq || !self.store.authenticated.get_untracked() {
                    return;
                }
                self.store.library_loading.set(false);
                if let Some(saved) = restore {
                    let lib_matches = saved
                        .queue
                        .library_id
                        .as_deref()
                        .map(|id| id == resp.library_id)
                        .unwrap_or(true);
                    self.store.queue.update(|q| {
                        let mut rng = self.rng.borrow_mut();
                        if lib_matches {
                            q.restore_snapshot(resp.tracks.clone(), saved.queue, &mut *rng);
                        } else {
                            q.apply_library_update(
                                Some(resp.library_id.clone()),
                                resp.tracks.clone(),
                                &mut *rng,
                            );
                        }
                    });
                    self.store.sync_from_queue();
                    if let Some(track) = self.store.current_track.get_untracked() {
                        self.load_track_media(&track, false, Some(saved.position_secs));
                    }
                } else {
                    let mut current_removed = false;
                    self.store.queue.update(|q| {
                        let mut rng = self.rng.borrow_mut();
                        let outcome = q.apply_library_update(
                            Some(resp.library_id),
                            resp.tracks,
                            &mut *rng,
                        );
                        current_removed = outcome.current_removed;
                    });
                    self.store.sync_from_queue();
                    if current_removed {
                        self.clear_selection();
                    }
                }
                self.persist_state(true);
            }
            Err(err) => {
                if self.refresh_req_seq.get() != seq {
                    return;
                }
                self.store.library_loading.set(false);
                if err.code == Some(ErrorCode::Unauthorized) {
                    self.lock_player(err.message);
                } else {
                    let has_tracks = !self.store.tracks.get_untracked().is_empty();
                    self.store.notice.set(if has_tracks {
                        "暂时无法更新列表，已保留上次记录。".to_string()
                    } else {
                        "读取列表失败，请确认服务正在运行，然后刷新列表。".to_string()
                    });
                }
            }
        }
    }

    pub fn play_track(&self, id: TrackId) {
        if !self.store.authenticated.get_untracked() {
            return;
        }
        let mut chosen = None;
        self.store.queue.update(|q| {
            chosen = q.select(&id).cloned();
        });
        self.store.sync_from_queue();
        if let Some(track) = chosen {
            self.load_track_media(&track, true, None);
        }
    }

    pub fn toggle_play(&self) {
        if !self.store.authenticated.get_untracked() {
            return;
        }
        if self.store.current_track.get_untracked().is_none() {
            self.play_next();
            return;
        }
        if !self.audio.is_paused() {
            self.audio.pause();
            return;
        }
        self.play_audio_sync();
    }

    fn play_audio_sync(&self) {
        if let Some(promise) = self.audio.play_sync() {
            let store = self.store;
            spawn_local(async move {
                if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
                    store
                        .notice
                        .set("无法开始播放，请检查音频文件后重试。".to_string());
                }
            });
        }
    }

    pub fn play_next(&self) {
        self.play_next_with_trigger(NextTrigger::Manual);
    }

    fn play_next_with_trigger(&self, trigger: NextTrigger) {
        if !self.store.authenticated.get_untracked() {
            return;
        }
        let mut chosen = None;
        self.store.queue.update(|q| {
            let mut rng = self.rng.borrow_mut();
            chosen = q.next(trigger, &mut *rng).cloned();
        });
        self.store.sync_from_queue();
        if let Some(track) = chosen {
            self.load_track_media(&track, true, None);
        } else if trigger == NextTrigger::TrackEnded {
            self.media_session
                .update_playback_state(MediaPlaybackState::Paused);
        }
    }

    pub fn play_previous(&self) {
        if !self.store.authenticated.get_untracked() {
            return;
        }
        let mut chosen = None;
        self.store.queue.update(|q| {
            chosen = q.previous().cloned();
        });
        self.store.sync_from_queue();
        if let Some(track) = chosen {
            self.load_track_media(&track, true, None);
        }
    }

    pub fn toggle_shuffle(&self) {
        self.store.queue.update(|q| {
            let mut rng = self.rng.borrow_mut();
            let next_mode = if q.mode() == PlaybackMode::Shuffle {
                PlaybackMode::Sequential
            } else {
                PlaybackMode::Shuffle
            };
            q.set_mode(next_mode, &mut *rng);
        });
        self.store.sync_from_queue();
        self.persist_state(true);
    }

    pub fn toggle_up_next(&self, id: TrackId) {
        self.store.queue.update(|q| {
            q.toggle_up_next(&id);
        });
        self.store.sync_from_queue();
        self.persist_state(true);
    }

    pub fn seek_to(&self, position_secs: f64) {
        self.audio.set_current_time(position_secs);
        self.store.pending_position.set(None);
        self.store.position_secs.set(self.audio.current_time());
        self.update_active_lyric();
        self.sync_media_position();
        self.persist_state(true);
    }

    pub fn set_volume(&self, volume: f32) {
        let clamped = volume.clamp(0.0, 1.0);
        self.audio.set_volume(clamped);
        self.audio.set_muted(false);
        self.store.volume.set(clamped);
        self.store.muted.set(false);
        self.persist_state(true);
    }

    pub fn set_search_query(&self, q: String) {
        self.store.search_query.set(q);
        self.persist_state(true);
    }

    pub fn set_library_expanded(&self, open: bool) {
        self.store.library_expanded.set(open);
        self.persist_state(true);
    }

    pub fn cover_url_for(&self, track: &Track) -> Option<String> {
        if !track.has_cover {
            return None;
        }
        let mt = self.store.media_token.get()?;
        Some(
            self.gateway
                .cover_url(&track.id, CoverSize::Small, track.cover_hash.as_deref(), &mt),
        )
    }

    fn load_track_media(&self, track: &Track, autoplay: bool, restore_pos: Option<f64>) {
        let Some(mt) = self.store.media_token.get_untracked() else {
            return;
        };
        let stream_url = self.gateway.stream_url(&track.id, &mt);
        self.media_retry_attempted.set(false);
        self.last_ms_lyric_idx.set(None);
        self.last_ms_pushed_ms.set(None);
        self.store.is_playing.set(false);
        self.store.duration_secs.set(
            track
                .duration_ms
                .map(|ms| (ms as f64) / 1000.0)
                .unwrap_or(0.0),
        );
        self.store.pending_position.set(restore_pos);
        self.store.position_secs.set(restore_pos.unwrap_or(0.0));
        self.store.notice.set(if autoplay {
            String::new()
        } else {
            "已恢复上次歌曲与进度，点击播放继续。".to_string()
        });

        self.audio.load_src(&stream_url);
        // Start on the same element before any media-card, storage, or lyrics work.
        let play_request = if autoplay {
            self.audio.play_sync()
        } else {
            None
        };
        self.load_lyrics_async(track.id.clone());
        self.push_media_metadata(true);
        self.sync_media_position();
        self.persist_state(true);

        if let Some(promise) = play_request {
            let svc = self.clone();
            let seq = self.lyric_req_seq.get();
            spawn_local(async move {
                if let Err(err) = wasm_bindgen_futures::JsFuture::from(promise).await {
                    let name = js_sys::Reflect::get(&err, &"name".into())
                        .ok()
                        .and_then(|v| v.as_string());
                    if name.as_deref() != Some("AbortError")
                        && svc.lyric_req_seq.get() == seq
                        && svc.audio.is_paused()
                    {
                        svc.media_session
                            .update_playback_state(MediaPlaybackState::Paused);
                        svc.store
                            .notice
                            .set("请点击播放器播放键继续；若仍失败，请检查音频文件。".to_string());
                    }
                }
            });
        }
    }

    fn load_lyrics_async(&self, track_id: TrackId) {
        let seq = self.lyric_req_seq.get().wrapping_add(1);
        self.lyric_req_seq.set(seq);
        self.store.lyric_doc.set(LyricDocument::Empty);
        self.store.active_lyric_index.set(None);
        self.store.lyric_status.set("正在读取歌词…".to_string());

        let svc = self.clone();
        spawn_local(async move {
            match svc.gateway.get_lyrics(&track_id).await {
                Ok(Some(resp)) => {
                    if svc.lyric_req_seq.get() != seq || !svc.store.authenticated.get_untracked() {
                        return;
                    }
                    let doc = parse_lrc(&resp.raw_lrc);
                    let status = match &doc {
                        LyricDocument::Timed(_) => String::new(),
                        LyricDocument::Plain(_) => "歌词未带时间轴".to_string(),
                        LyricDocument::Empty => "暂无歌词".to_string(),
                    };
                    svc.store.lyric_doc.set(doc);
                    svc.store.lyric_status.set(status);
                    svc.update_active_lyric();
                    svc.push_media_metadata(true);
                }
                Ok(None) => {
                    if svc.lyric_req_seq.get() == seq {
                        svc.store.lyric_status.set("暂无歌词".to_string());
                    }
                }
                Err(err) => {
                    if svc.lyric_req_seq.get() != seq {
                        return;
                    }
                    if err.code == Some(ErrorCode::Unauthorized) {
                        svc.lock_player(err.message);
                    } else {
                        svc.store.lyric_status.set("暂无歌词".to_string());
                    }
                }
            }
        });
    }

    fn update_active_lyric(&self) {
        let pos = self.store.position_secs.get_untracked();
        let next_idx = self
            .store
            .lyric_doc
            .with_untracked(|doc| doc.active_index(pos));
        if self.store.active_lyric_index.get_untracked() != next_idx {
            self.store.active_lyric_index.set(next_idx);
            self.push_media_metadata(false);
        }
    }

    fn push_media_metadata(&self, force: bool) {
        let Some(track) = self.store.current_track.get_untracked() else {
            return;
        };
        let Some(mt) = self.store.media_token.get_untracked() else {
            return;
        };
        let active_idx = self.store.active_lyric_index.get_untracked();
        let now_ms = js_sys::Date::now().max(0.0) as u64;
        if !force
            && !should_push_lyric_metadata(
                self.last_ms_lyric_idx.get(),
                active_idx,
                self.last_ms_pushed_ms.get(),
                now_ms,
                DEFAULT_METADATA_THROTTLE_MS,
            )
        {
            return;
        }

        let active_line = active_idx.and_then(|idx| {
            self.store.lyric_doc.with_untracked(|doc| match doc {
                LyricDocument::Timed(lines) => lines.get(idx).cloned(),
                _ => None,
            })
        });

        let projected = project_now_playing(
            &track,
            active_line.as_ref(),
            LockScreenLyricsMode::ArtistLine,
            BilingualLyricStyle::PrimaryOnly,
        );

        let cover_hash = track.cover_hash.as_deref();
        let artworks = [
            (CoverSize::Small, "96x96"),
            (CoverSize::Medium, "256x256"),
            (CoverSize::Large, "512x512"),
        ]
        .into_iter()
        .map(|(size, dim)| MediaArtworkEntry {
            src: resolve_absolute_url(&self.gateway.cover_url(&track.id, size, cover_hash, &mt)),
            sizes: dim,
            mime: "image/png",
        })
        .collect();

        self.media_session.update_metadata(&MediaCardMetadata {
            title: projected.title,
            artist: projected.artist,
            album: projected.album,
            artworks,
        });
        self.last_ms_lyric_idx.set(Some(active_idx));
        self.last_ms_pushed_ms.set(Some(now_ms));
    }

    fn sync_media_position(&self) {
        let duration = self.store.duration_secs.get_untracked();
        let position = self
            .store
            .pending_position
            .get_untracked()
            .unwrap_or_else(|| self.store.position_secs.get_untracked());
        self.media_session.update_position(duration, position, 1.0);
    }

    fn clear_selection(&self) {
        self.audio.clear_src();
        self.media_session.clear();
        self.last_ms_lyric_idx.set(None);
        self.last_ms_pushed_ms.set(None);
        self.store.current_track.set(None);
        self.store.pending_position.set(None);
        self.store.position_secs.set(0.0);
        self.store.duration_secs.set(0.0);
        self.store.is_playing.set(false);
        self.store.notice.set(String::new());
        self.store.lyric_doc.set(LyricDocument::Empty);
        self.store.active_lyric_index.set(None);
        self.store.lyric_status.set("选择歌曲查看歌词".to_string());
    }

    pub fn persist_state(&self, force: bool) {
        if !self.store.authenticated.get_untracked() || !self.state_restored.get() {
            return;
        }
        let now = js_sys::Date::now();
        if !force && now - self.last_saved_ms.get() < 1000.0 {
            return;
        }
        self.last_saved_ms.set(now);
        let snapshot = self.store.queue.with_untracked(|q| q.export_snapshot());
        storage::save_playback(&StoredPlayback {
            version: 2,
            queue: snapshot,
            position_secs: self
                .store
                .pending_position
                .get_untracked()
                .unwrap_or_else(|| self.store.position_secs.get_untracked()),
            volume: self.store.volume.get_untracked(),
            muted: self.store.muted.get_untracked(),
            query: self.store.search_query.get_untracked(),
            library_expanded: self.store.library_expanded.get_untracked(),
        });
    }
}

fn resolve_absolute_url(url: &str) -> String {
    if url.starts_with("http://") || url.starts_with("https://") {
        return url.to_string();
    }
    let Some(win) = web_sys::window() else {
        return url.to_string();
    };
    let Ok(origin) = win.location().origin() else {
        return url.to_string();
    };
    if url.starts_with('/') {
        format!("{origin}{url}")
    } else {
        format!("{origin}/{url}")
    }
}
