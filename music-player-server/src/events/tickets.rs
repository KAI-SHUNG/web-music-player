use crate::security::token::generate_sse_ticket;
use music_protocol::SessionId;
use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct SseTicketStore {
    tickets: Mutex<HashMap<String, (SessionId, Instant)>>,
}

impl SseTicketStore {
    pub const TTL_SECS: u64 = 60;

    pub fn issue(&self, session_id: SessionId) -> String {
        let now = Instant::now();
        let mut map = self.tickets.lock().expect("sse ticket lock");
        map.retain(|_, (_, exp)| *exp > now);
        let ticket = generate_sse_ticket();
        map.insert(ticket.clone(), (session_id, now + Duration::from_secs(Self::TTL_SECS)));
        ticket
    }

    pub fn consume(&self, ticket: &str) -> Option<SessionId> {
        let now = Instant::now();
        let mut map = self.tickets.lock().expect("sse ticket lock");
        let (sid, exp) = map.remove(ticket)?;
        if exp > now {
            Some(sid)
        } else {
            None
        }
    }
}
