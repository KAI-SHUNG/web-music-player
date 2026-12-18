-- migrations/0002_fts.sql

CREATE VIRTUAL TABLE tracks_fts USING fts5(
  file_name,
  title,
  artist,
  album,
  content='tracks',
  content_rowid='rowid',
  tokenize='trigram'
);

CREATE TRIGGER tracks_ai AFTER INSERT ON tracks BEGIN
  INSERT INTO tracks_fts(rowid, file_name, title, artist, album)
  VALUES (new.rowid, new.file_name, new.title, COALESCE(new.artist, ''), COALESCE(new.album, ''));
END;

CREATE TRIGGER tracks_ad AFTER DELETE ON tracks BEGIN
  INSERT INTO tracks_fts(tracks_fts, rowid, file_name, title, artist, album)
  VALUES ('delete', old.rowid, old.file_name, old.title, COALESCE(old.artist, ''), COALESCE(old.album, ''));
END;

CREATE TRIGGER tracks_au AFTER UPDATE ON tracks BEGIN
  INSERT INTO tracks_fts(tracks_fts, rowid, file_name, title, artist, album)
  VALUES ('delete', old.rowid, old.file_name, old.title, COALESCE(old.artist, ''), COALESCE(old.album, ''));
  INSERT INTO tracks_fts(rowid, file_name, title, artist, album)
  VALUES (new.rowid, new.file_name, new.title, COALESCE(new.artist, ''), COALESCE(new.album, ''));
END;
