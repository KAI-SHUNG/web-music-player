use crate::error::AppError;
use crate::store::traits::{CoverSource, StoredLyricsSource, StoredSession, StoredTrack};
use music_protocol::{
    AudioFormat, DeviceKind, PlaybackMode, PlaybackStateDto, SessionId, Timestamp, Track, TrackId,
};
use sqlx::sqlite::SqliteRow;
use sqlx::Row;

pub fn ts_from_ms(ms: i64) -> Result<Timestamp, AppError> {
    Timestamp::from_millisecond(ms)
        .map_err(|e| AppError::Internal(format!("invalid stored timestamp {ms}: {e}")))
}

pub fn row_to_stored_track(row: &SqliteRow) -> Result<StoredTrack, AppError> {
    let format_str: String = row.try_get("format").map_err(db_err)?;
    let format = AudioFormat::from_extension(&format_str)
        .ok_or_else(|| AppError::Internal(format!("unknown stored audio format: {format_str}")))?;
    let id_str: String = row.try_get("id").map_err(db_err)?;
    let duration_ms: Option<i64> = row.try_get("duration_ms").map_err(db_err)?;
    let bitrate_kbps: Option<i64> = row.try_get("bitrate_kbps").map_err(db_err)?;
    let file_size: i64 = row.try_get("file_size").map_err(db_err)?;
    let has_cover: i64 = row.try_get("has_cover").map_err(db_err)?;
    let has_lyrics: i64 = row.try_get("has_lyrics").map_err(db_err)?;
    let added_at_ms: i64 = row.try_get("added_at").map_err(db_err)?;
    let cover_source_str: String = row.try_get("cover_source").map_err(db_err)?;
    let lyrics_source_str: String = row.try_get("lyrics_source").map_err(db_err)?;

    Ok(StoredTrack {
        track: Track {
            id: TrackId::new_unchecked(id_str),
            file_name: row.try_get("file_name").map_err(db_err)?,
            rel_path: row.try_get("rel_path").map_err(db_err)?,
            title: row.try_get("title").map_err(db_err)?,
            artist: row.try_get("artist").map_err(db_err)?,
            album: row.try_get("album").map_err(db_err)?,
            duration_ms: duration_ms.and_then(|v| u64::try_from(v).ok()),
            format,
            bitrate_kbps: bitrate_kbps.and_then(|v| u32::try_from(v).ok()),
            file_size: u64::try_from(file_size).unwrap_or(0),
            has_cover: has_cover != 0,
            cover_hash: row.try_get("cover_hash").map_err(db_err)?,
            has_lyrics: has_lyrics != 0,
            lyrics_hash: row.try_get("lyrics_hash").map_err(db_err)?,
            added_at: ts_from_ms(added_at_ms)?,
            mtime_ms: row.try_get("mtime_ms").map_err(db_err)?,
        },
        cover_source: CoverSource::parse(&cover_source_str),
        lyrics_source: StoredLyricsSource::parse(&lyrics_source_str),
        lyrics_relpath: row.try_get("lyrics_relpath").map_err(db_err)?,
        sort_order: row.try_get("sort_order").map_err(db_err)?,
    })
}

pub fn row_to_stored_session(row: &SqliteRow) -> Result<StoredSession, AppError> {
    let id_str: String = row.try_get("id").map_err(db_err)?;
    let id = id_str
        .parse::<SessionId>()
        .map_err(|e| AppError::Internal(format!("invalid session id {id_str}: {e}")))?;
    let kind_str: String = row.try_get("kind").map_err(db_err)?;
    let kind = match kind_str.as_str() {
        "web" => DeviceKind::Web,
        "win" => DeviceKind::Win,
        "cli" => DeviceKind::Cli,
        "api" => DeviceKind::Api,
        other => return Err(AppError::Internal(format!("unknown device kind: {other}"))),
    };
    let created_at_ms: i64 = row.try_get("created_at").map_err(db_err)?;
    let last_seen_at_ms: i64 = row.try_get("last_seen_at").map_err(db_err)?;
    let expires_at_ms: Option<i64> = row.try_get("expires_at").map_err(db_err)?;
    let revoked_at_ms: Option<i64> = row.try_get("revoked_at").map_err(db_err)?;

    Ok(StoredSession {
        id,
        kind,
        name: row.try_get("name").map_err(db_err)?,
        platform: row.try_get("platform").map_err(db_err)?,
        created_at: ts_from_ms(created_at_ms)?,
        last_seen_at: ts_from_ms(last_seen_at_ms)?,
        last_ip: row.try_get("last_ip").map_err(db_err)?,
        expires_at: expires_at_ms.map(ts_from_ms).transpose()?,
        revoked_at: revoked_at_ms.map(ts_from_ms).transpose()?,
        password_epoch: row.try_get("password_epoch").map_err(db_err)?,
    })
}

pub fn row_to_playback_state(row: &SqliteRow) -> Result<PlaybackStateDto, AppError> {
    let current_id: Option<String> = row.try_get("current_track_id").map_err(db_err)?;
    let mode_str: String = row.try_get("mode").map_err(db_err)?;
    let mode = match mode_str.as_str() {
        "shuffle" => PlaybackMode::Shuffle,
        "repeat_one" => PlaybackMode::RepeatOne,
        _ => PlaybackMode::Sequential,
    };
    let up_next_json: String = row.try_get("up_next_json").map_err(db_err)?;
    let up_next: Vec<TrackId> = serde_json::from_str(&up_next_json)
        .map_err(|e| AppError::Internal(format!("invalid up_next_json: {e}")))?;
    let updated_at_ms: i64 = row.try_get("updated_at").map_err(db_err)?;

    Ok(PlaybackStateDto {
        library_id: row.try_get("library_id").map_err(db_err)?,
        current_track_id: current_id.map(TrackId::new_unchecked),
        position_secs: row.try_get("position_secs").map_err(db_err)?,
        mode,
        up_next,
        updated_by_device: row.try_get("updated_by_device").map_err(db_err)?,
        updated_at: ts_from_ms(updated_at_ms)?,
    })
}

pub fn device_kind_str(kind: DeviceKind) -> &'static str {
    match kind {
        DeviceKind::Web => "web",
        DeviceKind::Win => "win",
        DeviceKind::Cli => "cli",
        DeviceKind::Api => "api",
    }
}

pub fn playback_mode_str(mode: PlaybackMode) -> &'static str {
    match mode {
        PlaybackMode::Sequential => "sequential",
        PlaybackMode::Shuffle => "shuffle",
        PlaybackMode::RepeatOne => "repeat_one",
    }
}

pub fn db_err(e: sqlx::Error) -> AppError {
    AppError::Internal(format!("database error: {e}"))
}
