use crate::error::AppError;
use crate::store::mapping::{db_err, row_to_stored_track};
use crate::store::sqlite::SqliteStore;
use crate::store::traits::{LibrarySyncOutcome, StoredTrack, TrackRepo, UpsertTrackRecord};
use async_trait::async_trait;
use music_protocol::{Timestamp, TrackId, TrackSort};
use sqlx::Row;
use std::collections::{HashMap, HashSet};

#[async_trait]
impl TrackRepo for SqliteStore {
    async fn list_tracks(
        &self,
        query: Option<&str>,
        sort: TrackSort,
    ) -> Result<Vec<StoredTrack>, AppError> {
        let order_clause = match sort {
            TrackSort::AddedAsc => "t.sort_order ASC",
            TrackSort::NameAsc => "LOWER(t.file_name) ASC, t.sort_order ASC",
            TrackSort::TitleAsc => "LOWER(t.title) ASC, t.sort_order ASC",
            TrackSort::ArtistAsc => "LOWER(COALESCE(t.artist, '')) ASC, LOWER(t.title) ASC",
            TrackSort::MtimeDesc => "t.mtime_ms DESC, t.sort_order ASC",
        };

        let trimmed = query.map(str::trim).filter(|q| !q.is_empty());

        let rows = match trimmed {
            None => {
                let sql = format!("SELECT t.* FROM tracks t ORDER BY {order_clause}");
                sqlx::query(&sql)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(db_err)?
            }
            Some(q) if q.chars().count() >= 3 => {
                let fts_query = format!("\"{}\"", q.replace('"', "\"\""));
                let sql = format!(
                    "SELECT t.* FROM tracks t \
                     INNER JOIN tracks_fts f ON f.rowid = t.rowid \
                     WHERE tracks_fts MATCH ? \
                     ORDER BY {order_clause}"
                );
                sqlx::query(&sql)
                    .bind(fts_query)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(db_err)?
            }
            Some(q) => {
                let like = format!("%{}%", escape_like(q));
                let sql = format!(
                    "SELECT t.* FROM tracks t \
                     WHERE t.file_name LIKE ? ESCAPE '\\' \
                        OR t.title LIKE ? ESCAPE '\\' \
                        OR COALESCE(t.artist, '') LIKE ? ESCAPE '\\' \
                        OR COALESCE(t.album, '') LIKE ? ESCAPE '\\' \
                     ORDER BY {order_clause}"
                );
                sqlx::query(&sql)
                    .bind(&like)
                    .bind(&like)
                    .bind(&like)
                    .bind(&like)
                    .fetch_all(&self.pool)
                    .await
                    .map_err(db_err)?
            }
        };

        rows.iter().map(row_to_stored_track).collect()
    }

    async fn get_track(&self, id: &TrackId) -> Result<Option<StoredTrack>, AppError> {
        let row = sqlx::query("SELECT * FROM tracks WHERE id = ?")
            .bind(id.as_str())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_stored_track).transpose()
    }

    async fn list_existing_index_entries(&self) -> Result<Vec<StoredTrack>, AppError> {
        let rows = sqlx::query("SELECT * FROM tracks ORDER BY sort_order ASC")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        rows.iter().map(row_to_stored_track).collect()
    }

    async fn sync_library(
        &self,
        library_id: &str,
        records: &[UpsertTrackRecord],
        now: Timestamp,
    ) -> Result<LibrarySyncOutcome, AppError> {
        let now_ms = now.as_millisecond();
        let mut tx = self.pool.begin().await.map_err(db_err)?;

        let prev_lib_id: String = sqlx::query_scalar("SELECT value FROM kv WHERE key = 'library_id'")
            .fetch_optional(&mut *tx)
            .await
            .map_err(db_err)?
            .unwrap_or_default();

        let prev_rev_str: String =
            sqlx::query_scalar("SELECT value FROM kv WHERE key = 'library_rev'")
                .fetch_optional(&mut *tx)
                .await
                .map_err(db_err)?
                .unwrap_or_else(|| "0".into());
        let mut library_rev = prev_rev_str.parse::<u64>().unwrap_or(0);

        let library_changed = !prev_lib_id.is_empty() && prev_lib_id != library_id;
        if library_changed {
            sqlx::query("DELETE FROM tracks")
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }

        let existing_rows = sqlx::query("SELECT * FROM tracks")
            .fetch_all(&mut *tx)
            .await
            .map_err(db_err)?;
        let mut existing: HashMap<String, StoredTrack> = HashMap::with_capacity(existing_rows.len());
        let mut max_sort: i64 = 0;
        for row in &existing_rows {
            let st = row_to_stored_track(row)?;
            if st.sort_order > max_sort {
                max_sort = st.sort_order;
            }
            existing.insert(st.track.id.0.clone(), st);
        }

        let incoming_ids: HashSet<&str> = records.iter().map(|r| r.id.as_str()).collect();
        let mut removed = 0usize;
        for old_id in existing.keys() {
            if !incoming_ids.contains(old_id.as_str()) {
                sqlx::query("DELETE FROM tracks WHERE id = ?")
                    .bind(old_id)
                    .execute(&mut *tx)
                    .await
                    .map_err(db_err)?;
                removed += 1;
            }
        }

        let mut added = 0usize;
        let mut updated = 0usize;

        for rec in records {
            if let Some(prev) = existing.get(rec.id.as_str()) {
                if track_record_changed(prev, rec) {
                    sqlx::query(
                        "UPDATE tracks SET \
                         rel_path = ?, file_name = ?, title = ?, artist = ?, album = ?, \
                         duration_ms = ?, format = ?, bitrate_kbps = ?, file_size = ?, mtime_ms = ?, \
                         has_cover = ?, cover_hash = ?, cover_source = ?, \
                         has_lyrics = ?, lyrics_hash = ?, lyrics_source = ?, lyrics_relpath = ?, \
                         updated_at = ? \
                         WHERE id = ?",
                    )
                    .bind(&rec.rel_path)
                    .bind(&rec.file_name)
                    .bind(&rec.title)
                    .bind(&rec.artist)
                    .bind(&rec.album)
                    .bind(rec.duration_ms.map(|v| v as i64))
                    .bind(rec.format.as_str())
                    .bind(rec.bitrate_kbps.map(i64::from))
                    .bind(rec.file_size as i64)
                    .bind(rec.mtime_ms)
                    .bind(i64::from(rec.has_cover))
                    .bind(&rec.cover_hash)
                    .bind(rec.cover_source.as_str())
                    .bind(i64::from(rec.has_lyrics))
                    .bind(&rec.lyrics_hash)
                    .bind(rec.lyrics_source.as_str())
                    .bind(&rec.lyrics_relpath)
                    .bind(now_ms)
                    .bind(rec.id.as_str())
                    .execute(&mut *tx)
                    .await
                    .map_err(db_err)?;
                    updated += 1;
                }
            } else {
                max_sort += 1;
                sqlx::query(
                    "INSERT INTO tracks(\
                     id, rel_path, file_name, title, artist, album, duration_ms, format, \
                     bitrate_kbps, file_size, mtime_ms, has_cover, cover_hash, cover_source, \
                     has_lyrics, lyrics_hash, lyrics_source, lyrics_relpath, \
                     sort_order, added_at, updated_at\
                     ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                )
                .bind(rec.id.as_str())
                .bind(&rec.rel_path)
                .bind(&rec.file_name)
                .bind(&rec.title)
                .bind(&rec.artist)
                .bind(&rec.album)
                .bind(rec.duration_ms.map(|v| v as i64))
                .bind(rec.format.as_str())
                .bind(rec.bitrate_kbps.map(i64::from))
                .bind(rec.file_size as i64)
                .bind(rec.mtime_ms)
                .bind(i64::from(rec.has_cover))
                .bind(&rec.cover_hash)
                .bind(rec.cover_source.as_str())
                .bind(i64::from(rec.has_lyrics))
                .bind(&rec.lyrics_hash)
                .bind(rec.lyrics_source.as_str())
                .bind(&rec.lyrics_relpath)
                .bind(max_sort)
                .bind(now_ms)
                .bind(now_ms)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
                added += 1;
            }
        }

        if prev_lib_id != library_id {
            sqlx::query(
                "INSERT INTO kv(key, value) VALUES ('library_id', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )
            .bind(library_id)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        if library_changed || added > 0 || updated > 0 || removed > 0 {
            library_rev += 1;
            sqlx::query(
                "INSERT INTO kv(key, value) VALUES ('library_rev', ?) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            )
            .bind(library_rev.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)?;

        Ok(LibrarySyncOutcome {
            library_id: library_id.to_string(),
            library_rev,
            added,
            updated,
            removed,
            total: records.len(),
        })
    }

    async fn list_active_cover_hashes(&self) -> Result<Vec<String>, AppError> {
        let rows = sqlx::query(
            "SELECT DISTINCT cover_hash FROM tracks WHERE cover_hash IS NOT NULL AND cover_hash != ''",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        let mut hashes = Vec::with_capacity(rows.len());
        for row in rows {
            hashes.push(row.try_get("cover_hash").map_err(db_err)?);
        }
        Ok(hashes)
    }
}

fn track_record_changed(prev: &StoredTrack, rec: &UpsertTrackRecord) -> bool {
    prev.track.rel_path != rec.rel_path
        || prev.track.file_name != rec.file_name
        || prev.track.title != rec.title
        || prev.track.artist != rec.artist
        || prev.track.album != rec.album
        || prev.track.duration_ms != rec.duration_ms
        || prev.track.format != rec.format
        || prev.track.bitrate_kbps != rec.bitrate_kbps
        || prev.track.file_size != rec.file_size
        || prev.track.mtime_ms != rec.mtime_ms
        || prev.track.has_cover != rec.has_cover
        || prev.track.cover_hash != rec.cover_hash
        || prev.cover_source != rec.cover_source
        || prev.track.has_lyrics != rec.has_lyrics
        || prev.track.lyrics_hash != rec.lyrics_hash
        || prev.lyrics_source != rec.lyrics_source
        || prev.lyrics_relpath != rec.lyrics_relpath
}

fn escape_like(input: &str) -> String {
    input
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_")
}
