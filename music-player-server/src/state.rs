use crate::clock::Clock;
use crate::events::{EventHub, SseTicketStore};
use crate::service::{AuthService, LibraryService, MediaService, SettingsService, StateService};
use music_protocol::AudioFormat;
use std::sync::Arc;

#[derive(Clone)]
pub struct AppState {
    pub auth: Arc<AuthService>,
    pub library: Arc<LibraryService>,
    pub media: Arc<MediaService>,
    pub playback_state: Arc<StateService>,
    pub settings: Arc<SettingsService>,
    pub hub: EventHub,
    pub sse_tickets: Arc<SseTicketStore>,
    pub clock: Arc<dyn Clock>,
    pub supported_formats: Vec<AudioFormat>,
    pub db_ping: Arc<dyn Fn() -> futures::future::BoxFuture<'static, Result<(), crate::error::AppError>> + Send + Sync>,
}
