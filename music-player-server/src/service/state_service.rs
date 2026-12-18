use crate::clock::Clock;
use crate::error::AppError;
use crate::events::EventHub;
use crate::store::traits::StateRepo;
use music_protocol::{
    validate_update_playback_state, PlaybackStateDto, SessionId, SseEvent, SseStateChanged,
    UpdatePlaybackStateRequest,
};
use std::sync::Arc;

pub struct StateService {
    repo: Arc<dyn StateRepo>,
    clock: Arc<dyn Clock>,
    hub: EventHub,
}

impl StateService {
    pub fn new(repo: Arc<dyn StateRepo>, clock: Arc<dyn Clock>, hub: EventHub) -> Self {
        Self { repo, clock, hub }
    }

    pub async fn get_state(&self) -> Result<Option<PlaybackStateDto>, AppError> {
        self.repo.get_playback_state().await
    }

    pub async fn update_state(
        &self,
        origin_session: SessionId,
        device_name: &str,
        req: UpdatePlaybackStateRequest,
    ) -> Result<PlaybackStateDto, AppError> {
        validate_update_playback_state(&req)?;
        let now = self.clock.now();
        let dto = PlaybackStateDto {
            library_id: req.library_id,
            current_track_id: req.current_track_id,
            position_secs: req.position_secs,
            mode: req.mode,
            up_next: req.up_next,
            updated_by_device: device_name.to_string(),
            updated_at: now,
        };
        self.repo.upsert_playback_state(&dto).await?;
        self.hub.broadcast(SseEvent::StateChanged(SseStateChanged {
            origin_session,
            updated_at: now,
        }));
        Ok(dto)
    }
}
