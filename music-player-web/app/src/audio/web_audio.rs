use crate::audio::AudioEvent;
use js_sys::Reflect;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{Event, HtmlAudioElement};

type EventClosureList = Rc<RefCell<Vec<Closure<dyn FnMut(Event)>>>>;

/// Native HTML5 `<audio>` adapter.
/// Reuses a single element across track switches and never routes audio through WebAudio graphs
/// so iOS background audio and lock-screen controls remain intact.
#[derive(Clone)]
pub struct WebAudioPort {
    el: HtmlAudioElement,
    _closures: EventClosureList,
}

impl WebAudioPort {
    pub fn new() -> Result<Self, String> {
        let el = HtmlAudioElement::new().map_err(|_| "failed to create <audio> element")?;
        el.set_preload("metadata");
        // Explicitly request the system audio category for background media playback.
        let audio_session = web_sys::window().and_then(|window| {
            Reflect::get(
                window.navigator().as_ref(),
                &JsValue::from_str("audioSession"),
            )
            .ok()
        });
        if let Some(session) = audio_session.filter(JsValue::is_object) {
            let _ = Reflect::set(
                &session,
                &JsValue::from_str("type"),
                &JsValue::from_str("playback"),
            );
        }
        Ok(Self {
            el,
            _closures: Rc::new(RefCell::new(Vec::new())),
        })
    }

    pub fn bind_events(&self, on_event: Rc<dyn Fn(AudioEvent)>) {
        self._closures.borrow_mut().clear();

        let register = |name: &str, make_event: Box<dyn Fn(&HtmlAudioElement) -> AudioEvent>| {
            let el_clone = self.el.clone();
            let cb = on_event.clone();
            let closure = Closure::<dyn FnMut(Event)>::new(move |_ev: Event| {
                cb(make_event(&el_clone));
            });
            let _ = self
                .el
                .add_event_listener_with_callback(name, closure.as_ref().unchecked_ref());
            self._closures.borrow_mut().push(closure);
        };

        register(
            "loadedmetadata",
            Box::new(|el| AudioEvent::LoadedMetadata {
                duration: el.duration(),
            }),
        );
        register(
            "durationchange",
            Box::new(|el| AudioEvent::DurationChange {
                duration: el.duration(),
            }),
        );
        register(
            "timeupdate",
            Box::new(|el| AudioEvent::TimeUpdate {
                current_time: el.current_time(),
            }),
        );
        register(
            "seeked",
            Box::new(|el| AudioEvent::Seeked {
                current_time: el.current_time(),
            }),
        );
        register("play", Box::new(|_| AudioEvent::Play));
        register("playing", Box::new(|_| AudioEvent::Playing));
        register(
            "pause",
            Box::new(|el| AudioEvent::Pause { ended: el.ended() }),
        );
        register("waiting", Box::new(|_| AudioEvent::Waiting));
        register("ended", Box::new(|_| AudioEvent::Ended));
        register(
            "volumechange",
            Box::new(|el| AudioEvent::VolumeChange {
                volume: el.volume() as f32,
                muted: el.muted(),
            }),
        );
        register("error", Box::new(|_| AudioEvent::Error));
    }

    pub fn load_src(&self, url: &str) {
        self.el.set_src(url);
    }

    pub fn clear_src(&self) {
        self.pause();
        let _ = self.el.remove_attribute("src");
        self.el.load();
    }

    /// Synchronously triggers `audio.play()` (critical for iOS MediaSession gesture context).
    pub fn play_sync(&self) -> Option<js_sys::Promise> {
        self.el.play().ok()
    }

    pub fn pause(&self) {
        let _ = self.el.pause();
    }

    pub fn is_paused(&self) -> bool {
        self.el.paused() || self.el.ended()
    }

    pub fn current_time(&self) -> f64 {
        let t = self.el.current_time();
        if t.is_finite() && t >= 0.0 {
            t
        } else {
            0.0
        }
    }

    pub fn duration(&self) -> f64 {
        let d = self.el.duration();
        if d.is_finite() && d > 0.0 {
            d
        } else {
            0.0
        }
    }

    pub fn set_current_time(&self, secs: f64) {
        let dur = self.duration();
        let clamped = if dur > 0.0 {
            secs.clamp(0.0, dur)
        } else {
            secs.max(0.0)
        };
        self.el.set_current_time(clamped);
    }

    pub fn set_volume(&self, volume: f32) {
        self.el.set_volume(f64::from(volume.clamp(0.0, 1.0)));
    }

    pub fn set_muted(&self, muted: bool) {
        self.el.set_muted(muted);
    }
}
