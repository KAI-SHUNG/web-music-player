use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;
use web_sys::{Event, EventSource, MessageEvent};

struct ActiveSse {
    source: EventSource,
    _on_library: Closure<dyn FnMut(MessageEvent)>,
    _on_revoked: Closure<dyn FnMut(MessageEvent)>,
    _on_error: Closure<dyn FnMut(Event)>,
}

/// Sole manager of SSE `EventSource` lifecycle (stores handles & closures, closes cleanly on logout).
#[derive(Clone, Default)]
pub struct SyncController {
    active: Rc<RefCell<Option<ActiveSse>>>,
}

impl SyncController {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn disconnect(&self) {
        if let Some(conn) = self.active.borrow_mut().take() {
            conn.source.close();
        }
    }

    pub fn connect(
        &self,
        events_url: &str,
        on_library_changed: Rc<dyn Fn()>,
        on_session_revoked: Rc<dyn Fn()>,
    ) {
        self.disconnect();
        let Ok(source) = EventSource::new(events_url) else {
            return;
        };

        let on_library = Closure::<dyn FnMut(MessageEvent)>::new(move |_ev: MessageEvent| {
            on_library_changed();
        });
        let on_revoked = Closure::<dyn FnMut(MessageEvent)>::new(move |_ev: MessageEvent| {
            on_session_revoked();
        });
        let on_error = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {});

        let _ = source.add_event_listener_with_callback(
            "library_changed",
            on_library.as_ref().unchecked_ref(),
        );
        let _ = source.add_event_listener_with_callback(
            "session_revoked",
            on_revoked.as_ref().unchecked_ref(),
        );
        let _ = source.add_event_listener_with_callback("error", on_error.as_ref().unchecked_ref());

        *self.active.borrow_mut() = Some(ActiveSse {
            source,
            _on_library: on_library,
            _on_revoked: on_revoked,
            _on_error: on_error,
        });
    }
}
