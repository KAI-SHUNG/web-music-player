use crate::media_session::{
    MediaCardMetadata, MediaPlaybackState, MediaRemoteCommand, SystemMediaBridge,
};
use js_sys::{Array, Function, Object, Reflect};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};

type ActionClosureList = Rc<RefCell<Vec<Closure<dyn FnMut(JsValue)>>>>;

/// W3C Media Session API bridge for iOS Safari / Standalone PWA and desktop browsers.
///
/// Key iOS safeguards:
/// - Registers ONLY `play`, `pause`, `nexttrack`, `previoustrack`, `seekto`, `stop`
///   (deliberately omits `seekbackward`/`seekforward` so iOS lock screen always renders skip buttons).
/// - Every `setActionHandler` call is individually guarded against unsupported action errors.
/// - Never clears `playbackState` to `"none"` during track switches.
/// - Guards `setPositionState` against NaN / Infinity / out-of-range positions.
#[derive(Clone, Default)]
pub struct WebMediaSessionBridge {
    closures: ActionClosureList,
}

impl WebMediaSessionBridge {
    pub fn new() -> Self {
        Self::default()
    }

    fn media_session() -> Option<JsValue> {
        let win = web_sys::window()?;
        let nav = win.navigator();
        let ms = Reflect::get(nav.as_ref(), &JsValue::from_str("mediaSession")).ok()?;
        if ms.is_undefined() || ms.is_null() {
            None
        } else {
            Some(ms)
        }
    }

    fn set_action_handler(ms: &JsValue, action: &str, cb: &Closure<dyn FnMut(JsValue)>) {
        let Ok(fn_val) = Reflect::get(ms, &JsValue::from_str("setActionHandler")) else {
            return;
        };
        let Ok(func) = fn_val.dyn_into::<Function>() else {
            return;
        };
        let args = Array::of2(&JsValue::from_str(action), cb.as_ref());
        let _ = Reflect::apply(&func, ms, &args);
    }
}

impl SystemMediaBridge for WebMediaSessionBridge {
    fn register_handlers(&self, on_command: Rc<dyn Fn(MediaRemoteCommand)>) {
        self.closures.borrow_mut().clear();
        let Some(ms) = Self::media_session() else {
            return;
        };

        let bind = |action: &str, handler: Box<dyn Fn(JsValue)>| {
            let closure = Closure::<dyn FnMut(JsValue)>::new(move |details: JsValue| {
                handler(details);
            });
            Self::set_action_handler(&ms, action, &closure);
            self.closures.borrow_mut().push(closure);
        };

        {
            let cb = on_command.clone();
            bind("play", Box::new(move |_| cb(MediaRemoteCommand::Play)));
        }
        {
            let cb = on_command.clone();
            bind("pause", Box::new(move |_| cb(MediaRemoteCommand::Pause)));
        }
        {
            let cb = on_command.clone();
            bind("stop", Box::new(move |_| cb(MediaRemoteCommand::Stop)));
        }
        {
            let cb = on_command.clone();
            bind(
                "nexttrack",
                Box::new(move |_| cb(MediaRemoteCommand::NextTrack)),
            );
        }
        {
            let cb = on_command.clone();
            bind(
                "previoustrack",
                Box::new(move |_| cb(MediaRemoteCommand::PreviousTrack)),
            );
        }
        {
            let cb = on_command;
            bind(
                "seekto",
                Box::new(move |details| {
                    if let Ok(val) = Reflect::get(&details, &JsValue::from_str("seekTime")) {
                        if let Some(secs) = val.as_f64() {
                            if secs.is_finite() && secs >= 0.0 {
                                cb(MediaRemoteCommand::SeekTo(secs));
                            }
                        }
                    }
                }),
            );
        }
    }

    fn update_metadata(&self, meta: &MediaCardMetadata) {
        let Some(ms) = Self::media_session() else {
            return;
        };
        let Some(win) = web_sys::window() else {
            return;
        };
        let Ok(ctor_val) = Reflect::get(win.as_ref(), &JsValue::from_str("MediaMetadata")) else {
            return;
        };
        let Ok(ctor) = ctor_val.dyn_into::<Function>() else {
            return;
        };

        let init = Object::new();
        let _ = Reflect::set(&init, &JsValue::from_str("title"), &JsValue::from_str(&meta.title));
        let _ = Reflect::set(
            &init,
            &JsValue::from_str("artist"),
            &JsValue::from_str(&meta.artist),
        );
        let _ = Reflect::set(&init, &JsValue::from_str("album"), &JsValue::from_str(&meta.album));

        let artworks = Array::new();
        for art in &meta.artworks {
            let item = Object::new();
            let _ = Reflect::set(&item, &JsValue::from_str("src"), &JsValue::from_str(&art.src));
            let _ = Reflect::set(
                &item,
                &JsValue::from_str("sizes"),
                &JsValue::from_str(art.sizes),
            );
            let _ = Reflect::set(&item, &JsValue::from_str("type"), &JsValue::from_str(art.mime));
            artworks.push(&item);
        }
        let _ = Reflect::set(&init, &JsValue::from_str("artwork"), &artworks);

        let args = Array::of1(&init);
        if let Ok(instance) = Reflect::construct(&ctor, &args) {
            let _ = Reflect::set(&ms, &JsValue::from_str("metadata"), &instance);
        }
    }

    fn update_playback_state(&self, state: MediaPlaybackState) {
        let Some(ms) = Self::media_session() else {
            return;
        };
        let label = match state {
            MediaPlaybackState::None => "none",
            MediaPlaybackState::Paused => "paused",
            MediaPlaybackState::Playing => "playing",
        };
        let _ = Reflect::set(
            &ms,
            &JsValue::from_str("playbackState"),
            &JsValue::from_str(label),
        );
    }

    fn update_position(&self, duration_secs: f64, position_secs: f64, playback_rate: f64) {
        if !duration_secs.is_finite()
            || duration_secs <= 0.0
            || !position_secs.is_finite()
            || position_secs < 0.0
        {
            return;
        }
        let Some(ms) = Self::media_session() else {
            return;
        };
        let Ok(fn_val) = Reflect::get(&ms, &JsValue::from_str("setPositionState")) else {
            return;
        };
        let Ok(func) = fn_val.dyn_into::<Function>() else {
            return;
        };

        let clamped_pos = position_secs.clamp(0.0, duration_secs);
        let rate = if playback_rate.is_finite() && playback_rate > 0.0 {
            playback_rate
        } else {
            1.0
        };

        let state = Object::new();
        let _ = Reflect::set(
            &state,
            &JsValue::from_str("duration"),
            &JsValue::from_f64(duration_secs),
        );
        let _ = Reflect::set(
            &state,
            &JsValue::from_str("playbackRate"),
            &JsValue::from_f64(rate),
        );
        let _ = Reflect::set(
            &state,
            &JsValue::from_str("position"),
            &JsValue::from_f64(clamped_pos),
        );

        let args = Array::of1(&state);
        let _ = Reflect::apply(&func, &ms, &args);
    }

    fn clear(&self) {
        let Some(ms) = Self::media_session() else {
            return;
        };
        let _ = Reflect::set(&ms, &JsValue::from_str("metadata"), &JsValue::NULL);
        self.update_playback_state(MediaPlaybackState::None);
    }
}
