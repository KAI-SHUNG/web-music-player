use crate::error::AppError;
use crate::store::mapping::{db_err, playback_mode_str, row_to_playback_state};
use crate::store::sqlite::SqliteStore;
use crate::store::traits::StateRepo;
use async_trait::async_trait;
use music_protocol::PlaybackStateDto;

#[async_trait]
impl StateRepo for SqliteStore {
    async fn get_playback_state(&self) -> Result<Option<PlaybackStateDto>, AppError> {
        let row = sqlx::query("SELECT * FROM playback_state WHERE id = 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_playback_state).transpose()
    }

    async fn upsert_playback_state(&self, state: &PlaybackStateDto) -> Result<(), AppError> {
        let up_next_json = serde_json::to_string(&state.up_next)
            .map_err(|e| AppError::Internal(format!("serialize up_next: {e}")))?;

        sqlx::query(
            "INSERT INTO playback_state(\
             id, library_id, current_track_id, position_secs, mode, up_next_json, updated_by_device, updated_at\
             ) VALUES (1, ?, ?, ?, ?, ?, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET \
             library_id = excluded.library_id, \
             current_track_id = excluded.current_track_id, \
             position_secs = excluded.position_secs, \
             mode = excluded.mode, \
             up_next_json = excluded.up_next_json, \
             updated_by_device = excluded.updated_by_device, \
             updated_at = excluded.updated_at",
        )
        .bind(&state.library_id)
        .bind(state.current_track_id.as_ref().map(|id| id.as_str()))
        .bind(state.position_secs)
        .bind(playback_mode_str(state.mode))
        .bind(up_next_json)
        .bind(&state.updated_by_device)
        .bind(state.updated_at.as_millisecond())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }
}
