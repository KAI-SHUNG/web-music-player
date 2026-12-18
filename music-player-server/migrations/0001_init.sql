-- migrations/0001_init.sql

CREATE TABLE kv (
  key   TEXT PRIMARY KEY,
  value TEXT NOT NULL
);

INSERT INTO kv(key, value) VALUES
  ('library_id', ''),
  ('library_rev', '0'),
  ('password_epoch', '1');

CREATE TABLE tracks (
  id             TEXT PRIMARY KEY,
  rel_path       TEXT NOT NULL UNIQUE,
  file_name      TEXT NOT NULL,
  title          TEXT NOT NULL,
  artist         TEXT,
  album          TEXT,
  duration_ms    INTEGER,
  format         TEXT NOT NULL CHECK (format IN ('mp3','flac','m4a','ogg','opus','wav')),
  bitrate_kbps   INTEGER,
  file_size      INTEGER NOT NULL,
  mtime_ms       INTEGER NOT NULL,
  has_cover      INTEGER NOT NULL DEFAULT 0,
  cover_hash     TEXT,
  cover_source   TEXT NOT NULL DEFAULT 'none'
                 CHECK (cover_source IN ('embedded','sidecar','folder','none')),
  has_lyrics     INTEGER NOT NULL DEFAULT 0,
  lyrics_hash    TEXT,
  lyrics_source  TEXT NOT NULL DEFAULT 'none'
                 CHECK (lyrics_source IN ('external_lrc','embedded_synced','embedded_unsynced','none')),
  lyrics_relpath TEXT,
  sort_order     INTEGER NOT NULL,
  added_at       INTEGER NOT NULL,
  updated_at     INTEGER NOT NULL
);

CREATE INDEX idx_tracks_sort   ON tracks(sort_order);
CREATE INDEX idx_tracks_artist ON tracks(artist);
CREATE INDEX idx_tracks_album  ON tracks(album);

CREATE TABLE sessions (
  id              TEXT PRIMARY KEY,
  token_hash      BLOB NOT NULL UNIQUE,
  kind            TEXT NOT NULL CHECK (kind IN ('web','win','cli','api')),
  name            TEXT NOT NULL,
  platform        TEXT,
  created_at      INTEGER NOT NULL,
  last_seen_at    INTEGER NOT NULL,
  last_ip         TEXT,
  expires_at      INTEGER,
  revoked_at      INTEGER,
  password_epoch  INTEGER NOT NULL
);

CREATE INDEX idx_sessions_active ON sessions(revoked_at, expires_at);

CREATE TABLE playback_state (
  id                INTEGER PRIMARY KEY CHECK (id = 1),
  library_id        TEXT NOT NULL,
  current_track_id  TEXT,
  position_secs     REAL NOT NULL DEFAULT 0,
  mode              TEXT NOT NULL DEFAULT 'sequential'
                    CHECK (mode IN ('sequential','shuffle','repeat_one')),
  up_next_json      TEXT NOT NULL DEFAULT '[]',
  updated_by_device TEXT NOT NULL DEFAULT '',
  updated_at        INTEGER NOT NULL
);

CREATE TABLE settings (
  id          INTEGER PRIMARY KEY CHECK (id = 1),
  data        TEXT NOT NULL,
  updated_at  INTEGER NOT NULL
);
