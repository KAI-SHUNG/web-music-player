use crate::clock::Clock;
use crate::error::AppError;
use crate::events::EventHub;
use crate::media::traits::{CoverStore, MediaScanner};
use crate::store::traits::{KvRepo, StoredTrack, TrackRepo};
use music_protocol::{
    RefreshSummary, SseEvent, SseLibraryChanged, Track, TrackId, TrackListResponse, TrackSort,
};
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::Mutex;

pub struct LibraryService {
    tracks: Arc<dyn TrackRepo>,
    kv: Arc<dyn KvRepo>,
    scanner: Arc<dyn MediaScanner>,
    covers: Arc<dyn CoverStore>,
    clock: Arc<dyn Clock>,
    hub: EventHub,
    scan_lock: Mutex<()>,
}

impl LibraryService {
    pub fn new(
        tracks: Arc<dyn TrackRepo>,
        kv: Arc<dyn KvRepo>,
        scanner: Arc<dyn MediaScanner>,
        covers: Arc<dyn CoverStore>,
        clock: Arc<dyn Clock>,
        hub: EventHub,
    ) -> Self {
        Self {
            tracks,
            kv,
            scanner,
            covers,
            clock,
            hub,
            scan_lock: Mutex::new(()),
        }
    }

    pub async fn health_check(&self) -> Result<(), AppError> {
        self.scanner.health_check().await
    }

    pub async fn library_meta(&self) -> Result<(String, u64), AppError> {
        let (lib_id, rev) = self.kv.library_meta().await?;
        let effective_id = if lib_id.is_empty() {
            self.scanner.library_id().to_string()
        } else {
            lib_id
        };
        Ok((effective_id, rev))
    }

    pub async fn list_tracks(
        &self,
        query: Option<&str>,
        sort: TrackSort,
    ) -> Result<TrackListResponse, AppError> {
        let (library_id, library_rev) = self.library_meta().await?;
        let stored = self.tracks.list_tracks(query, sort).await?;
        let tracks: Vec<Track> = stored.into_iter().map(|s| s.track).collect();
        Ok(TrackListResponse {
            library_id,
            library_rev,
            total: tracks.len(),
            tracks,
        })
    }

    pub async fn get_track(&self, id: &TrackId) -> Result<Track, AppError> {
        if !id.is_valid() {
            return Err(AppError::TrackNotFound(id.to_string()));
        }
        let stored = self
            .tracks
            .get_track(id)
            .await?
            .ok_or_else(|| AppError::TrackNotFound(id.to_string()))?;
        Ok(stored.track)
    }

    pub async fn get_stored_track(&self, id: &TrackId) -> Result<StoredTrack, AppError> {
        if !id.is_valid() {
            return Err(AppError::TrackNotFound(id.to_string()));
        }
        self.tracks
            .get_track(id)
            .await?
            .ok_or_else(|| AppError::TrackNotFound(id.to_string()))
    }

    pub async fn refresh(&self) -> Result<RefreshSummary, AppError> {
        let _guard = self.scan_lock.lock().await;
        let started = Instant::now();
        let existing = self.tracks.list_existing_index_entries().await?;
        let scan_res = self.scanner.scan(&existing).await?;
        let now = self.clock.now();

        let outcome = self
            .tracks
            .sync_library(&scan_res.library_id, &scan_res.records, now)
            .await?;

        if outcome.added > 0 || outcome.updated > 0 || outcome.removed > 0 {
            if let Ok(active_hashes) = self.tracks.list_active_cover_hashes().await {
                let _ = self.covers.prune_unused(&active_hashes).await;
            }
            self.hub.broadcast(SseEvent::LibraryChanged(SseLibraryChanged {
                library_id: outcome.library_id.clone(),
                library_rev: outcome.library_rev,
                added: outcome.added,
                removed: outcome.removed,
            }));
        }

        Ok(RefreshSummary {
            library_id: outcome.library_id,
            library_rev: outcome.library_rev,
            added: outcome.added,
            updated: outcome.updated,
            removed: outcome.removed,
            total: outcome.total,
            duration_ms: started.elapsed().as_millis() as u64,
        })
    }
}
