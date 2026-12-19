pub mod web_ms;

pub use web_ms::WebMediaSessionBridge;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MediaRemoteCommand {
    Play,
    Pause,
    Stop,
    NextTrack,
    PreviousTrack,
    SeekTo(f64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaPlaybackState {
    None,
    Paused,
    Playing,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaArtworkEntry {
    pub src: String,
    pub sizes: &'static str,
    pub mime: &'static str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaCardMetadata {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub artworks: Vec<MediaArtworkEntry>,
}

/// Platform abstraction for OS media cards & headphone/hardware remote controls.
pub trait SystemMediaBridge {
    fn register_handlers(&self, on_command: std::rc::Rc<dyn Fn(MediaRemoteCommand)>);
    fn update_metadata(&self, meta: &MediaCardMetadata);
    fn update_playback_state(&self, state: MediaPlaybackState);
    fn update_position(&self, duration_secs: f64, position_secs: f64, playback_rate: f64);
    fn clear(&self);
}
