use crate::{SessionId, Timestamp};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SseTicketResponse {
    pub ticket: String,
    pub expires_in: u64,
}

/// Wire SSE event payload. Always serialized directly via serde; event name comes from `event_name()`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SseEvent {
    Hello(SseHello),
    LibraryChanged(SseLibraryChanged),
    StateChanged(SseStateChanged),
    SessionRevoked(SseSessionRevoked),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SseHello {
    pub session_id: SessionId,
    pub library_id: String,
    pub library_rev: u64,
    pub server_time: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SseLibraryChanged {
    pub library_id: String,
    pub library_rev: u64,
    pub added: usize,
    pub removed: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SseStateChanged {
    pub origin_session: SessionId,
    pub updated_at: Timestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct SseSessionRevoked {
    pub session_id: SessionId,
}

impl SseEvent {
    pub fn event_name(&self) -> &'static str {
        match self {
            Self::Hello(_) => "hello",
            Self::LibraryChanged(_) => "library_changed",
            Self::StateChanged(_) => "state_changed",
            Self::SessionRevoked(_) => "session_revoked",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn serializes_sse_events_with_stable_event_names() {
        let sid = SessionId::from_uuid(Uuid::nil());
        let ev = SseEvent::LibraryChanged(SseLibraryChanged {
            library_id: "lib123".into(),
            library_rev: 5,
            added: 2,
            removed: 1,
        });
        assert_eq!(ev.event_name(), "library_changed");
        let json = serde_json::to_string(&ev).unwrap();
        assert!(json.contains("\"library_rev\":5"));

        let rev = SseEvent::SessionRevoked(SseSessionRevoked { session_id: sid });
        assert_eq!(rev.event_name(), "session_revoked");
        let parsed: SseSessionRevoked =
            serde_json::from_str(&serde_json::to_string(&rev).unwrap()).unwrap();
        assert_eq!(parsed.session_id, sid);
    }
}
