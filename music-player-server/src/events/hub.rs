use music_protocol::{SessionId, SseEvent};
use tokio::sync::broadcast;

#[derive(Debug, Clone)]
pub struct RoutedEvent {
    pub target_session: Option<SessionId>,
    pub event: SseEvent,
}

#[derive(Debug, Clone)]
pub struct EventHub {
    tx: broadcast::Sender<RoutedEvent>,
}

impl Default for EventHub {
    fn default() -> Self {
        Self::new(1024)
    }
}

impl EventHub {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self { tx }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<RoutedEvent> {
        self.tx.subscribe()
    }

    pub fn broadcast(&self, event: SseEvent) {
        let _ = self.tx.send(RoutedEvent {
            target_session: None,
            event,
        });
    }

    pub fn send_to_session(&self, session_id: SessionId, event: SseEvent) {
        let _ = self.tx.send(RoutedEvent {
            target_session: Some(session_id),
            event,
        });
    }
}
