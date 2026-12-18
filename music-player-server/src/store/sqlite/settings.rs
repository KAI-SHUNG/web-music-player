use crate::error::AppError;
use crate::store::mapping::db_err;
use crate::store::sqlite::SqliteStore;
use crate::store::traits::SettingsRepo;
use async_trait::async_trait;
use music_protocol::ServerSettings;
use sqlx::Row;

#[async_trait]
impl SettingsRepo for SqliteStore {
    async fn get_settings(&self) -> Result<Option<ServerSettings>, AppError> {
        let row = sqlx::query("SELECT data FROM settings WHERE id = 1")
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        let Some(row) = row else {
            return Ok(None);
        };
        let raw: String = row.try_get("data").map_err(db_err)?;
        let parsed: ServerSettings = serde_json::from_str(&raw)
            .map_err(|e| AppError::Internal(format!("invalid stored settings: {e}")))?;
        Ok(Some(parsed))
    }

    async fn upsert_settings(&self, settings: &ServerSettings) -> Result<(), AppError> {
        let raw = serde_json::to_string(settings)
            .map_err(|e| AppError::Internal(format!("serialize settings: {e}")))?;
        sqlx::query(
            "INSERT INTO settings(id, data, updated_at) VALUES (1, ?, ?) \
             ON CONFLICT(id) DO UPDATE SET data = excluded.data, updated_at = excluded.updated_at",
        )
        .bind(raw)
        .bind(settings.updated_at.as_millisecond())
        .execute(&self.pool)
        .await
        .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use crate::domain::track_id::derive_track_id;
    use crate::store::traits::{
        CoverSource, KvRepo, NewSessionRecord, SessionRepo, StateRepo, StoredLyricsSource,
        TrackRepo, UpsertTrackRecord,
    };
    use crate::store::SqliteStore;
    use music_protocol::{
        AudioFormat, DeviceKind, PlaybackMode, PlaybackStateDto, SessionId, Timestamp, TrackSort,
    };
    use tempfile::tempdir;

    fn sample_upsert(rel: &str, title: &str, artist: Option<&str>) -> UpsertTrackRecord {
        UpsertTrackRecord {
            id: derive_track_id(rel),
            rel_path: rel.into(),
            file_name: rel.into(),
            title: title.into(),
            artist: artist.map(str::to_string),
            album: None,
            duration_ms: Some(210_000),
            format: AudioFormat::Mp3,
            bitrate_kbps: Some(320),
            file_size: 4_000_000,
            mtime_ms: 1_700_000_000_000,
            has_cover: false,
            cover_hash: None,
            cover_source: CoverSource::None,
            has_lyrics: false,
            lyrics_hash: None,
            lyrics_source: StoredLyricsSource::None,
            lyrics_relpath: None,
        }
    }

    #[tokio::test]
    async fn sqlite_store_tracks_fts_sessions_and_state_roundtrip() {
        let dir = tempdir().unwrap();
        let db = dir.path().join("music.db");
        let store = SqliteStore::open(&db, true).await.unwrap();
        let now = Timestamp::from_second(1_765_000_000).unwrap();

        // Sync initial 2 tracks
        let t1 = sample_upsert("b.mp3", "晴天", Some("周杰伦"));
        let t2 = sample_upsert("a.mp3", "Yellow", Some("Coldplay"));
        let r1 = store
            .sync_library("lib_01", &[t1.clone(), t2.clone()], now)
            .await
            .unwrap();
        assert_eq!(r1.added, 2);
        assert_eq!(r1.library_rev, 1);

        // Second sync with same records should be a no-op (library_rev unchanged)
        let r2 = store
            .sync_library("lib_01", &[t1.clone(), t2.clone()], now)
            .await
            .unwrap();
        assert_eq!(r2.added, 0);
        assert_eq!(r2.updated, 0);
        assert_eq!(r2.library_rev, 1);

        // FTS (>= 3 chars) and LIKE (< 3 chars) search
        let fts_hits = store
            .list_tracks(Some("Coldplay"), TrackSort::AddedAsc)
            .await
            .unwrap();
        assert_eq!(fts_hits.len(), 1);
        assert_eq!(fts_hits[0].track.title, "Yellow");

        let like_hits = store
            .list_tracks(Some("晴天"), TrackSort::AddedAsc)
            .await
            .unwrap();
        assert_eq!(like_hits.len(), 1);
        assert_eq!(like_hits[0].track.title, "晴天");

        // Single-row session insert, rename, revoke
        let sid = SessionId::new();
        store
            .insert_session(NewSessionRecord {
                id: sid,
                token_hash: vec![1, 2, 3, 4],
                kind: DeviceKind::Web,
                name: "iPhone".into(),
                platform: Some("iOS".into()),
                created_at: now,
                last_seen_at: now,
                last_ip: Some("127.0.0.1".into()),
                expires_at: None,
                password_epoch: 1,
            })
            .await
            .unwrap();
        let renamed = store.rename_session(sid, "iPhone PWA").await.unwrap().unwrap();
        assert_eq!(renamed.name, "iPhone PWA");
        assert!(store.revoke_session(sid, now).await.unwrap());
        assert_eq!(store.list_revoked_session_ids().await.unwrap(), vec![sid]);

        // Playback state upsert & read
        let state = PlaybackStateDto {
            library_id: "lib_01".into(),
            current_track_id: Some(t1.id.clone()),
            position_secs: 33.5,
            mode: PlaybackMode::Shuffle,
            up_next: vec![t2.id.clone()],
            updated_by_device: "iPhone PWA".into(),
            updated_at: now,
        };
        store.upsert_playback_state(&state).await.unwrap();
        assert_eq!(store.get_playback_state().await.unwrap(), Some(state));

        assert_eq!(store.bump_password_epoch().await.unwrap(), 2);
    }
}
