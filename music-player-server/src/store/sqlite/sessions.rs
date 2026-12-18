use crate::error::AppError;
use crate::store::mapping::{db_err, device_kind_str, row_to_stored_session};
use crate::store::sqlite::SqliteStore;
use crate::store::traits::{NewSessionRecord, SessionRepo, StoredSession};
use async_trait::async_trait;
use music_protocol::{SessionId, Timestamp};
use sqlx::Row;

#[async_trait]
impl SessionRepo for SqliteStore {
    async fn insert_session(&self, rec: NewSessionRecord) -> Result<StoredSession, AppError> {
        let id_str = rec.id.to_string();
        sqlx::query(
            "INSERT INTO sessions(\
             id, token_hash, kind, name, platform, created_at, last_seen_at, last_ip, expires_at, revoked_at, password_epoch\
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, NULL, ?)",
        )
        .bind(&id_str)
        .bind(&rec.token_hash)
        .bind(device_kind_str(rec.kind))
        .bind(&rec.name)
        .bind(&rec.platform)
        .bind(rec.created_at.as_millisecond())
        .bind(rec.last_seen_at.as_millisecond())
        .bind(&rec.last_ip)
        .bind(rec.expires_at.map(|t| t.as_millisecond()))
        .bind(rec.password_epoch)
        .execute(&self.pool)
        .await
        .map_err(db_err)?;

        Ok(StoredSession {
            id: rec.id,
            kind: rec.kind,
            name: rec.name,
            platform: rec.platform,
            created_at: rec.created_at,
            last_seen_at: rec.last_seen_at,
            last_ip: rec.last_ip,
            expires_at: rec.expires_at,
            revoked_at: None,
            password_epoch: rec.password_epoch,
        })
    }

    async fn find_session_by_token_hash(
        &self,
        token_hash: &[u8],
    ) -> Result<Option<StoredSession>, AppError> {
        let row = sqlx::query("SELECT * FROM sessions WHERE token_hash = ?")
            .bind(token_hash)
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_stored_session).transpose()
    }

    async fn find_session_by_id(&self, id: SessionId) -> Result<Option<StoredSession>, AppError> {
        let row = sqlx::query("SELECT * FROM sessions WHERE id = ?")
            .bind(id.to_string())
            .fetch_optional(&self.pool)
            .await
            .map_err(db_err)?;
        row.as_ref().map(row_to_stored_session).transpose()
    }

    async fn list_sessions(&self) -> Result<Vec<StoredSession>, AppError> {
        let rows = sqlx::query(
            "SELECT * FROM sessions WHERE revoked_at IS NULL ORDER BY last_seen_at DESC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(db_err)?;
        rows.iter().map(row_to_stored_session).collect()
    }

    async fn touch_session(
        &self,
        id: SessionId,
        last_seen_at: Timestamp,
        new_expires_at: Option<Timestamp>,
        last_ip: Option<&str>,
    ) -> Result<(), AppError> {
        if let Some(exp) = new_expires_at {
            sqlx::query(
                "UPDATE sessions SET last_seen_at = ?, expires_at = ?, last_ip = COALESCE(?, last_ip) WHERE id = ?",
            )
            .bind(last_seen_at.as_millisecond())
            .bind(exp.as_millisecond())
            .bind(last_ip)
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        } else {
            sqlx::query(
                "UPDATE sessions SET last_seen_at = ?, last_ip = COALESCE(?, last_ip) WHERE id = ?",
            )
            .bind(last_seen_at.as_millisecond())
            .bind(last_ip)
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        }
        Ok(())
    }

    async fn rename_session(
        &self,
        id: SessionId,
        name: &str,
    ) -> Result<Option<StoredSession>, AppError> {
        let res = sqlx::query("UPDATE sessions SET name = ? WHERE id = ? AND revoked_at IS NULL")
            .bind(name)
            .bind(id.to_string())
            .execute(&self.pool)
            .await
            .map_err(db_err)?;
        if res.rows_affected() == 0 {
            return Ok(None);
        }
        self.find_session_by_id(id).await
    }

    async fn revoke_session(&self, id: SessionId, revoked_at: Timestamp) -> Result<bool, AppError> {
        let res =
            sqlx::query("UPDATE sessions SET revoked_at = ? WHERE id = ? AND revoked_at IS NULL")
                .bind(revoked_at.as_millisecond())
                .bind(id.to_string())
                .execute(&self.pool)
                .await
                .map_err(db_err)?;
        Ok(res.rows_affected() > 0)
    }

    async fn list_revoked_session_ids(&self) -> Result<Vec<SessionId>, AppError> {
        let rows = sqlx::query("SELECT id FROM sessions WHERE revoked_at IS NOT NULL")
            .fetch_all(&self.pool)
            .await
            .map_err(db_err)?;
        let mut out = Vec::with_capacity(rows.len());
        for row in rows {
            let s: String = row.try_get("id").map_err(db_err)?;
            if let Ok(id) = s.parse::<SessionId>() {
                out.push(id);
            }
        }
        Ok(out)
    }
}
