use crate::clock::Clock;
use crate::error::AppError;
use crate::store::traits::SettingsRepo;
use music_protocol::{LockScreenLyricsMode, PatchServerSettings, ServerSettings};
use std::sync::Arc;

pub struct SettingsService {
    repo: Arc<dyn SettingsRepo>,
    clock: Arc<dyn Clock>,
}

impl SettingsService {
    pub fn new(repo: Arc<dyn SettingsRepo>, clock: Arc<dyn Clock>) -> Self {
        Self { repo, clock }
    }

    pub async fn get_settings(&self) -> Result<ServerSettings, AppError> {
        if let Some(s) = self.repo.get_settings().await? {
            return Ok(s);
        }
        Ok(ServerSettings {
            default_lock_screen_lyrics: LockScreenLyricsMode::ArtistLine,
            watch_library: false,
            updated_at: self.clock.now(),
        })
    }

    pub async fn patch_settings(
        &self,
        patch: PatchServerSettings,
    ) -> Result<ServerSettings, AppError> {
        let mut current = self.get_settings().await?;
        if let Some(mode) = patch.default_lock_screen_lyrics {
            current.default_lock_screen_lyrics = mode;
        }
        if let Some(watch) = patch.watch_library {
            current.watch_library = watch;
        }
        current.updated_at = self.clock.now();
        self.repo.upsert_settings(&current).await?;
        Ok(current)
    }
}
