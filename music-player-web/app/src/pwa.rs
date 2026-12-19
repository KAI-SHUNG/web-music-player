use crate::services::WebServices;
use js_sys::{Array, Function, Reflect};
use wasm_bindgen::closure::Closure;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::VisibilityState;

/// Owns PWA Service Worker registration and browser/iOS standalone lifecycle listeners
/// (`visibilitychange`, `pageshow`, `online`, `pagehide`). Closures are retained by this
/// struct instead of leaking via `.forget()`.
pub struct PwaLifecycle {
    _on_visibility: Option<Closure<dyn FnMut(web_sys::Event)>>,
    _on_pageshow: Option<Closure<dyn FnMut(web_sys::Event)>>,
    _on_online: Option<Closure<dyn FnMut(web_sys::Event)>>,
    _on_pagehide: Option<Closure<dyn FnMut(web_sys::Event)>>,
}

impl PwaLifecycle {
    pub fn init(svc: WebServices) -> Self {
        register_service_worker();

        let Some(win) = web_sys::window() else {
            return Self {
                _on_visibility: None,
                _on_pageshow: None,
                _on_online: None,
                _on_pagehide: None,
            };
        };

        let on_visibility = win.document().map(|doc| {
            let doc_ref = doc.clone();
            let svc_vis = svc.clone();
            let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                if doc_ref.visibility_state() == VisibilityState::Visible {
                    svc_vis.on_app_resume();
                } else {
                    svc_vis.persist_state(true);
                }
            });
            let _ = doc.add_event_listener_with_callback(
                "visibilitychange",
                cb.as_ref().unchecked_ref(),
            );
            cb
        });

        let on_pageshow = {
            let svc_ps = svc.clone();
            let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                svc_ps.on_app_resume();
            });
            let _ = win.add_event_listener_with_callback("pageshow", cb.as_ref().unchecked_ref());
            Some(cb)
        };

        let on_online = {
            let svc_on = svc.clone();
            let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                svc_on.on_app_resume();
            });
            let _ = win.add_event_listener_with_callback("online", cb.as_ref().unchecked_ref());
            Some(cb)
        };

        let on_pagehide = {
            let cb = Closure::<dyn FnMut(web_sys::Event)>::new(move |_| {
                svc.persist_state(true);
            });
            let _ = win.add_event_listener_with_callback("pagehide", cb.as_ref().unchecked_ref());
            Some(cb)
        };

        Self {
            _on_visibility: on_visibility,
            _on_pageshow: on_pageshow,
            _on_online: on_online,
            _on_pagehide: on_pagehide,
        }
    }
}

fn register_service_worker() {
    let Some(win) = web_sys::window() else {
        return;
    };
    let nav = win.navigator();
    let Ok(sw) = Reflect::get(nav.as_ref(), &JsValue::from_str("serviceWorker")) else {
        return;
    };
    if sw.is_undefined() || sw.is_null() {
        return;
    }
    let Ok(reg_val) = Reflect::get(&sw, &JsValue::from_str("register")) else {
        return;
    };
    let Ok(reg_fn) = reg_val.dyn_into::<Function>() else {
        return;
    };
    let args = Array::of1(&JsValue::from_str("/sw.js"));
    let _ = Reflect::apply(&reg_fn, &sw, &args);
}
