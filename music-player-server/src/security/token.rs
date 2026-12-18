use argon2::password_hash::rand_core::{OsRng, RngCore};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use sha2::{Digest, Sha256};

pub const SESSION_TOKEN_PREFIX: &str = "mp_s_";
pub const API_TOKEN_PREFIX: &str = "mp_a_";
pub const SSE_TICKET_PREFIX: &str = "mp_t_";

pub fn generate_session_token() -> String {
    generate_prefixed(SESSION_TOKEN_PREFIX, 32)
}

pub fn generate_api_token() -> String {
    generate_prefixed(API_TOKEN_PREFIX, 32)
}

pub fn generate_sse_ticket() -> String {
    generate_prefixed(SSE_TICKET_PREFIX, 24)
}

pub fn hash_token(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn generate_prefixed(prefix: &str, byte_len: usize) -> String {
    let mut buf = vec![0u8; byte_len];
    OsRng.fill_bytes(&mut buf);
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(buf))
}
