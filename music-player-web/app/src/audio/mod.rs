pub mod web_audio;

pub use web_audio::WebAudioPort;

#[derive(Debug, Clone, Copy)]
pub enum AudioEvent {
    LoadedMetadata { duration: f64 },
    DurationChange { duration: f64 },
    TimeUpdate { current_time: f64 },
    Seeked { current_time: f64 },
    Play,
    Playing,
    Pause { ended: bool },
    Waiting,
    Ended,
    VolumeChange { volume: f32, muted: bool },
    Error,
}
