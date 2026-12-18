use crate::clock::Clock;
use crate::error::AppError;
use crate::events::EventHub;
use crate::security::media_ticket::MediaTicketSigner;
use crate::security::password::verify_password;
use crate::security::rate_limit::LoginRateLimiter;
use crate::security::token::{generate_api_token, generate_session_token, hash_token};
use crate::store::traits::{KvRepo, NewSessionRecord, SessionRepo, StoredSession};
use music_protocol::{
    validate_create_token, validate_login_request, validate_rename_session, CreateTokenRequest,
    CreateTokenResponse, DeviceKind, LoginRequest, LoginResponse, MediaTokenResponse,
    RenameSessionRequest, SessionId, SessionInfo, SseEvent, SseSessionRevoked, Timestamp,
};
use std::collections::HashSet;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, RwLock};

pub struct AuthService {
    sessions: Arc<dyn SessionRepo>,
    kv: Arc<dyn KvRepo>,
    clock: Arc<dyn Clock>,
    hub: EventHub,
    password_hash: String,
    session_ttl_days: u64,
    media_token_ttl_secs: u64,
    ticket_signer: MediaTicketSigner,
    login_limiter: LoginRateLimiter,
    revoked_sessions: RwLock<HashSet<SessionId>>,
    cached_password_epoch: AtomicI64,
}

impl AuthService {
    #[allow(clippy::too_many_arguments)]
    pub async fn new(
        sessions: Arc<dyn SessionRepo>,
        kv: Arc<dyn KvRepo>,
        clock: Arc<dyn Clock>,
        hub: EventHub,
        password_hash: String,
        session_ttl_days: u64,
        media_token_ttl_secs: u64,
        ticket_signer: MediaTicketSigner,
        login_max_failures: usize,
        login_window_secs: u64,
    ) -> Result<Self, AppError> {
        let epoch = kv.password_epoch().await?;
        let revoked: HashSet<SessionId> = sessions
            .list_revoked_session_ids()
            .await?
            .into_iter()
            .collect();
        Ok(Self {
            sessions,
            kv,
            clock,
            hub,
            password_hash,
            session_ttl_days: session_ttl_days.max(1),
            media_token_ttl_secs: media_token_ttl_secs.max(300),
            ticket_signer,
            login_limiter: LoginRateLimiter::new(login_max_failures, login_window_secs),
            revoked_sessions: RwLock::new(revoked),
            cached_password_epoch: AtomicI64::new(epoch),
        })
    }

    pub async fn login(
        &self,
        req: LoginRequest,
        client_ip: Option<&str>,
    ) -> Result<LoginResponse, AppError> {
        validate_login_request(&req)?;
        let ip_key = client_ip.unwrap_or("unknown");
        if let Some(retry_after_secs) = self.login_limiter.check_locked(ip_key) {
            return Err(AppError::RateLimited { retry_after_secs });
        }

        let password = req.password;
        let expected_hash = self.password_hash.clone();
        let valid = tokio::task::spawn_blocking(move || verify_password(&password, &expected_hash))
            .await
            .map_err(|e| AppError::Internal(format!("password verify join failed: {e}")))?;

        if !valid {
            self.login_limiter.record_failure(ip_key);
            return Err(AppError::InvalidPassword);
        }
        self.login_limiter.record_success(ip_key);

        let now = self.clock.now();
        let epoch = self.cached_password_epoch.load(Ordering::SeqCst);
        let expires_at = add_secs(now, (self.session_ttl_days as i64) * 86_400)?;
        let token = generate_session_token();
        let sid = SessionId::new();

        let stored = self
            .sessions
            .insert_session(NewSessionRecord {
                id: sid,
                token_hash: hash_token(&token),
                kind: req.device.kind,
                name: req.device.name.trim().to_string(),
                platform: req.device.platform.map(|p| p.trim().to_string()),
                created_at: now,
                last_seen_at: now,
                last_ip: client_ip.map(str::to_string),
                expires_at: Some(expires_at),
                password_epoch: epoch,
            })
            .await?;

        let media_token = self.issue_media_token_for_session(sid, epoch)?;

        Ok(LoginResponse {
            token,
            token_type: "Bearer".to_string(),
            session: to_session_info(&stored, Some(sid)),
            media_token,
        })
    }

    pub async fn authenticate_bearer(
        &self,
        raw_token: &str,
        client_ip: Option<&str>,
    ) -> Result<StoredSession, AppError> {
        if raw_token.is_empty() || raw_token.len() > 256 {
            return Err(AppError::Unauthorized);
        }
        let hash = hash_token(raw_token);
        let Some(stored) = self.sessions.find_session_by_token_hash(&hash).await? else {
            return Err(AppError::Unauthorized);
        };
        let now = self.clock.now();
        let current_epoch = self.cached_password_epoch.load(Ordering::SeqCst);

        if stored.revoked_at.is_some() || stored.password_epoch != current_epoch {
            return Err(AppError::Unauthorized);
        }
        if let Some(exp) = stored.expires_at {
            if exp <= now {
                return Err(AppError::Unauthorized);
            }
        }

        // Sliding renewal at most once per day to avoid write amplification on every request.
        let since_last_seen_secs = now.as_second() - stored.last_seen_at.as_second();
        if since_last_seen_secs >= 86_400 {
            let new_exp = if stored.kind == DeviceKind::Api {
                None
            } else {
                Some(add_secs(now, (self.session_ttl_days as i64) * 86_400)?)
            };
            let _ = self
                .sessions
                .touch_session(stored.id, now, new_exp, client_ip)
                .await;
        }

        Ok(stored)
    }

    pub fn issue_media_token_for_session(
        &self,
        session_id: SessionId,
        password_epoch: i64,
    ) -> Result<MediaTokenResponse, AppError> {
        let now = self.clock.now();
        let exp = add_secs(now, self.media_token_ttl_secs as i64)?;
        let token = self.ticket_signer.sign(session_id, password_epoch, exp)?;
        Ok(MediaTokenResponse {
            token,
            expires_at: exp,
            ttl_secs: Some(self.media_token_ttl_secs),
        })
    }

    pub fn verify_media_token(&self, token: &str) -> Result<SessionId, AppError> {
        let now = self.clock.now();
        let claims = self.ticket_signer.verify(token, now)?;
        let current_epoch = self.cached_password_epoch.load(Ordering::SeqCst);
        if claims.epoch != current_epoch {
            return Err(AppError::Unauthorized);
        }
        let revoked = self.revoked_sessions.read().expect("revoked lock");
        if revoked.contains(&claims.sid) {
            return Err(AppError::Unauthorized);
        }
        Ok(claims.sid)
    }

    pub async fn logout(&self, session_id: SessionId) -> Result<(), AppError> {
        self.revoke_session(session_id).await
    }

    pub async fn list_sessions(&self, current_id: SessionId) -> Result<Vec<SessionInfo>, AppError> {
        let all = self.sessions.list_sessions().await?;
        let now = self.clock.now();
        let current_epoch = self.cached_password_epoch.load(Ordering::SeqCst);
        Ok(all
            .iter()
            .filter(|s| {
                s.password_epoch == current_epoch
                    && s.expires_at.map(|e| e > now).unwrap_or(true)
            })
            .map(|s| to_session_info(s, Some(current_id)))
            .collect())
    }

    pub async fn rename_session(
        &self,
        target_id: SessionId,
        current_id: SessionId,
        req: RenameSessionRequest,
    ) -> Result<SessionInfo, AppError> {
        validate_rename_session(&req)?;
        let Some(updated) = self
            .sessions
            .rename_session(target_id, req.name.trim())
            .await?
        else {
            return Err(AppError::NotFound("session not found".into()));
        };
        Ok(to_session_info(&updated, Some(current_id)))
    }

    pub async fn revoke_session(&self, target_id: SessionId) -> Result<(), AppError> {
        let now = self.clock.now();
        let revoked = self.sessions.revoke_session(target_id, now).await?;
        if !revoked {
            return Err(AppError::NotFound("session not found".into()));
        }
        self.revoked_sessions
            .write()
            .expect("revoked lock")
            .insert(target_id);
        self.hub.send_to_session(
            target_id,
            SseEvent::SessionRevoked(SseSessionRevoked {
                session_id: target_id,
            }),
        );
        Ok(())
    }

    pub async fn create_api_token(
        &self,
        req: CreateTokenRequest,
    ) -> Result<CreateTokenResponse, AppError> {
        validate_create_token(&req)?;
        let now = self.clock.now();
        let epoch = self.cached_password_epoch.load(Ordering::SeqCst);
        let expires_at = match req.expires_in_days {
            Some(days) => Some(add_secs(now, i64::from(days) * 86_400)?),
            None => None,
        };
        let token = generate_api_token();
        let sid = SessionId::new();
        let stored = self
            .sessions
            .insert_session(NewSessionRecord {
                id: sid,
                token_hash: hash_token(&token),
                kind: DeviceKind::Api,
                name: req.name.trim().to_string(),
                platform: None,
                created_at: now,
                last_seen_at: now,
                last_ip: None,
                expires_at,
                password_epoch: epoch,
            })
            .await?;

        Ok(CreateTokenResponse {
            token,
            session: to_session_info(&stored, None),
        })
    }

    pub async fn bump_password_epoch(&self) -> Result<i64, AppError> {
        let next = self.kv.bump_password_epoch().await?;
        self.cached_password_epoch.store(next, Ordering::SeqCst);
        Ok(next)
    }

    pub fn session_info(&self, stored: &StoredSession) -> SessionInfo {
        to_session_info(stored, Some(stored.id))
    }
}

fn to_session_info(stored: &StoredSession, current_id: Option<SessionId>) -> SessionInfo {
    SessionInfo {
        id: stored.id,
        name: stored.name.clone(),
        kind: stored.kind,
        platform: stored.platform.clone(),
        created_at: stored.created_at,
        last_seen_at: stored.last_seen_at,
        expires_at: stored.expires_at,
        current: current_id == Some(stored.id),
    }
}

fn add_secs(ts: Timestamp, delta_secs: i64) -> Result<Timestamp, AppError> {
    Timestamp::from_second(ts.as_second().saturating_add(delta_secs))
        .map_err(|e| AppError::Internal(format!("timestamp arithmetic failed: {e}")))
}
