use music_core::QueueSnapshot;
use serde::{Deserialize, Serialize};

const AUTH_KEY: &str = "music.auth.v1";
const PLAYBACK_KEY: &str = "music.playback.v1";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredAuth {
    pub token: String,
    pub session_id: String,
    pub api_base: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StoredPlayback {
    pub version: u32,
    pub queue: QueueSnapshot,
    pub position_secs: f64,
    pub volume: f32,
    pub muted: bool,
    pub query: String,
    pub library_expanded: bool,
}

fn local_store() -> Option<web_sys::Storage> {
    web_sys::window()?.local_storage().ok()?
}

pub fn load_auth(expected_api_base: &str) -> Option<StoredAuth> {
    let raw = local_store()?.get_item(AUTH_KEY).ok()??;
    let parsed: StoredAuth = serde_json::from_str(&raw).ok()?;
    if parsed.api_base == expected_api_base && !parsed.token.is_empty() {
        Some(parsed)
    } else {
        None
    }
}

pub fn save_auth(auth: Option<&StoredAuth>) {
    let Some(store) = local_store() else {
        return;
    };
    match auth {
        Some(a) => {
            if let Ok(json) = serde_json::to_string(a) {
                let _ = store.set_item(AUTH_KEY, &json);
            }
        }
        None => {
            let _ = store.remove_item(AUTH_KEY);
        }
    }
}

pub fn load_playback() -> Option<StoredPlayback> {
    let raw = local_store()?.get_item(PLAYBACK_KEY).ok()??;
    let parsed: StoredPlayback = serde_json::from_str(&raw).ok()?;
    if parsed.version == 2 {
        Some(parsed)
    } else {
        None
    }
}

pub fn save_playback(state: &StoredPlayback) {
    let Some(store) = local_store() else {
        return;
    };
    if let Ok(json) = serde_json::to_string(state) {
        let _ = store.set_item(PLAYBACK_KEY, &json);
    }
}
