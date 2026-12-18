use crate::error::AppError;
use argon2::password_hash::rand_core::{OsRng, RngCore};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hmac::{Hmac, Mac};
use music_protocol::{SessionId, Timestamp};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use std::path::Path;

pub const MEDIA_TOKEN_PREFIX: &str = "mp_m_";
type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaTicketClaims {
    pub sid: SessionId,
    pub epoch: i64,
    pub exp: i64, // Unix seconds
    pub scope: String,
}

#[derive(Clone)]
pub struct MediaTicketSigner {
    key: [u8; 32],
}

impl std::fmt::Debug for MediaTicketSigner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MediaTicketSigner(***)")
    }
}

impl MediaTicketSigner {
    pub fn from_bytes(key: [u8; 32]) -> Self {
        Self { key }
    }

    pub fn load_or_create(path: &Path) -> Result<Self, AppError> {
        if let Ok(bytes) = std::fs::read(path) {
            if bytes.len() == 32 {
                let mut key = [0u8; 32];
                key.copy_from_slice(&bytes);
                return Ok(Self { key });
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| AppError::Internal(format!("create secret key dir failed: {e}")))?;
        }
        let mut key = [0u8; 32];
        OsRng.fill_bytes(&mut key);
        std::fs::write(path, key)
            .map_err(|e| AppError::Internal(format!("write secret.key failed: {e}")))?;
        Ok(Self { key })
    }

    pub fn sign(
        &self,
        session_id: SessionId,
        password_epoch: i64,
        expires_at: Timestamp,
    ) -> Result<String, AppError> {
        let claims = MediaTicketClaims {
            sid: session_id,
            epoch: password_epoch,
            exp: expires_at.as_second(),
            scope: "media".to_string(),
        };
        let payload = serde_json::to_vec(&claims)
            .map_err(|e| AppError::Internal(format!("encode media ticket: {e}")))?;
        let payload_b64 = URL_SAFE_NO_PAD.encode(payload);

        let mut mac =
            HmacSha256::new_from_slice(&self.key).expect("HMAC accepts any key size");
        mac.update(b"music-player/media-ticket/v1/");
        mac.update(payload_b64.as_bytes());
        let sig_b64 = URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes());

        Ok(format!("{MEDIA_TOKEN_PREFIX}{payload_b64}.{sig_b64}"))
    }

    pub fn verify(&self, token: &str, now: Timestamp) -> Result<MediaTicketClaims, AppError> {
        let Some(rest) = token.strip_prefix(MEDIA_TOKEN_PREFIX) else {
            return Err(AppError::Unauthorized);
        };
        let Some((payload_b64, sig_b64)) = rest.split_once('.') else {
            return Err(AppError::Unauthorized);
        };
        let sig_bytes = URL_SAFE_NO_PAD
            .decode(sig_b64)
            .map_err(|_| AppError::Unauthorized)?;

        let mut mac =
            HmacSha256::new_from_slice(&self.key).expect("HMAC accepts any key size");
        mac.update(b"music-player/media-ticket/v1/");
        mac.update(payload_b64.as_bytes());
        mac.verify_slice(&sig_bytes)
            .map_err(|_| AppError::Unauthorized)?;

        let payload_bytes = URL_SAFE_NO_PAD
            .decode(payload_b64)
            .map_err(|_| AppError::Unauthorized)?;
        let claims: MediaTicketClaims =
            serde_json::from_slice(&payload_bytes).map_err(|_| AppError::Unauthorized)?;

        if claims.scope != "media" {
            return Err(AppError::Forbidden("invalid ticket scope".into()));
        }
        if claims.exp <= now.as_second() {
            return Err(AppError::Unauthorized);
        }
        Ok(claims)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signs_verifies_and_rejects_tampered_or_expired_media_ticket() {
        let signer = MediaTicketSigner::from_bytes([7u8; 32]);
        let sid = SessionId::new();
        let now = Timestamp::from_second(1_765_000_000).unwrap();
        let exp = Timestamp::from_second(1_765_003_600).unwrap();

        let tok = signer.sign(sid, 1, exp).unwrap();
        assert!(tok.starts_with(MEDIA_TOKEN_PREFIX));

        let claims = signer.verify(&tok, now).unwrap();
        assert_eq!(claims.sid, sid);
        assert_eq!(claims.epoch, 1);

        // Tampered
        let tampered = format!("{tok}x");
        assert!(signer.verify(&tampered, now).is_err());

        // Expired
        let later = Timestamp::from_second(1_765_003_601).unwrap();
        assert!(signer.verify(&tok, later).is_err());
    }
}
