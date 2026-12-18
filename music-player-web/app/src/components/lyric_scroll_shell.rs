use leptos::html;
use leptos::prelude::*;
use music_core::LyricDocument;
use music_ui::LyricLines;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use wasm_bindgen::closure::Closure;
use wasm_bindgen::JsCast;

/// Web DOM interaction shell for `#lyrics`:
/// 420ms cubic ease-in-out rAF auto-follow + 3000ms manual scroll yield + reduced-motion support.
#[component]
pub fn LyricScrollShell(
    #[prop(into)] document: Signal<LyricDocument>,
    #[prop(into)] active_index: Signal<Option<usize>>,
    #[prop(into)] status_text: Signal<String>,
) -> impl IntoView {
    let panel_ref = NodeRef::<html::Div>::new();
    let raf_id = Rc::new(Cell::new(None::<i32>));
    let manual_until = Rc::new(Cell::new(0.0f64));
    let manual_hold = Rc::new(Cell::new(false));
    let last_centered = Rc::new(Cell::new(None::<Option<usize>>));

    let cancel_raf = {
        let raf_id = raf_id.clone();
        Rc::new(move || {
            if let Some(id) = raf_id.take() {
                if let Some(win) = web_sys::window() {
                    let _ = win.cancel_animation_frame(id);
                }
            }
        })
    };

    let mark_manual = {
        let cancel_raf = cancel_raf.clone();
        let manual_until = manual_until.clone();
        let last_centered = last_centered.clone();
        Rc::new(move || {
            cancel_raf();
            last_centered.set(None);
            manual_until.set(js_sys::Date::now() + 3000.0);
        })
    };

    // Reset scroll position when a new lyric document loads
    {
        let cancel_raf = cancel_raf.clone();
        let manual_until = manual_until.clone();
        let manual_hold = manual_hold.clone();
        let last_centered = last_centered.clone();
        Effect::new(move |_| {
            let _ = document.get();
            cancel_raf();
            manual_until.set(0.0);
            manual_hold.set(false);
            last_centered.set(None);
            if let Some(panel) = panel_ref.get() {
                panel.set_scroll_top(0);
            }
        });
    }

    // Animate to active lyric line when active_index changes
    {
        let cancel_raf = cancel_raf.clone();
        let raf_id = raf_id.clone();
        let manual_until = manual_until.clone();
        let manual_hold = manual_hold.clone();
        let last_centered = last_centered.clone();
        Effect::new(move |_| {
            let active = active_index.get();
            if manual_hold.get()
                || js_sys::Date::now() < manual_until.get()
                || last_centered.get() == Some(active)
            {
                return;
            }
            let Some(panel) = panel_ref.get() else {
                return;
            };
            last_centered.set(Some(active));

            let target = match active {
                Some(idx) => {
                    let container = panel.first_element_child();
                    let line_el = container
                        .and_then(|c| c.children().item(idx as u32))
                        .and_then(|n| n.dyn_into::<web_sys::HtmlElement>().ok());
                    if let Some(el) = line_el {
                        let offset_top = el.offset_top() as f64;
                        let line_h = (el.offset_height() as f64).max(32.0);
                        let view_h = panel.client_height() as f64;
                        offset_top - view_h / 2.0 + line_h / 2.0
                    } else {
                        0.0
                    }
                }
                None => 0.0,
            };

            let max_scroll = (panel.scroll_height() - panel.client_height()).max(0) as f64;
            let end = target.clamp(0.0, max_scroll);
            let start = panel.scroll_top() as f64;

            cancel_raf();
            let reduce_motion = web_sys::window()
                .and_then(|w| w.match_media("(prefers-reduced-motion: reduce)").ok().flatten())
                .map(|m| m.matches())
                .unwrap_or(false);

            if (end - start).abs() < 0.5 || reduce_motion {
                panel.set_scroll_top(end.round() as i32);
                return;
            }

            let Some(win) = web_sys::window() else {
                panel.set_scroll_top(end.round() as i32);
                return;
            };
            let started = js_sys::Date::now();
            type RafStepHolder = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
            let step_holder: RafStepHolder = Rc::new(RefCell::new(None));
            let step_holder_inner = step_holder.clone();
            let raf_id_inner = raf_id.clone();
            let panel_el = panel.clone();

            *step_holder.borrow_mut() = Some(Closure::new(move |_ts: f64| {
                let progress = ((js_sys::Date::now() - started) / 420.0).clamp(0.0, 1.0);
                let eased = if progress < 0.5 {
                    4.0 * progress * progress * progress
                } else {
                    1.0 - (-2.0 * progress + 2.0).powi(3) / 2.0
                };
                panel_el.set_scroll_top((start + (end - start) * eased).round() as i32);
                if progress < 1.0 {
                    if let Some(w) = web_sys::window() {
                        if let Some(cb) = step_holder_inner.borrow().as_ref() {
                            if let Ok(next_id) =
                                w.request_animation_frame(cb.as_ref().unchecked_ref())
                            {
                                raf_id_inner.set(Some(next_id));
                                return;
                            }
                        }
                    }
                }
                raf_id_inner.set(None);
                *step_holder_inner.borrow_mut() = None;
            }));

            if let Some(cb) = step_holder.borrow().as_ref() {
                if let Ok(id) = win.request_animation_frame(cb.as_ref().unchecked_ref()) {
                    raf_id.set(Some(id));
                }
            }
        });
    }

    let on_wheel = {
        let m = mark_manual.clone();
        move |_| m()
    };
    let on_touchstart = {
        let m = mark_manual.clone();
        let hold = manual_hold.clone();
        move |_| {
            hold.set(true);
            m();
        }
    };
    let on_touchend = {
        let m = mark_manual.clone();
        let hold = manual_hold.clone();
        move |_| {
            if hold.replace(false) {
                m();
            }
        }
    };
    let on_pointerdown = {
        let m = mark_manual.clone();
        let hold = manual_hold.clone();
        move |_| {
            hold.set(true);
            m();
        }
    };
    let on_pointerup = {
        let m = mark_manual.clone();
        let hold = manual_hold.clone();
        move |_| {
            if hold.replace(false) {
                m();
            }
        }
    };
    let on_keydown = {
        let m = mark_manual.clone();
        move |ev: web_sys::KeyboardEvent| {
            if matches!(
                ev.key().as_str(),
                "ArrowUp" | "ArrowDown" | "PageUp" | "PageDown" | "Home" | "End" | " "
            ) {
                m();
            }
        }
    };

    view! {
        <div class="lyrics-shell">
            <p id="lyric-status" aria-live="polite">{move || status_text.get()}</p>
            <div
                id="lyrics"
                node_ref=panel_ref
                hidden=move || document.get().is_empty()
                tabindex="0"
                aria-label="歌曲歌词"
                on:wheel=on_wheel
                on:touchstart=on_touchstart
                on:touchmove=move |_| mark_manual()
                on:touchend=on_touchend.clone()
                on:touchcancel=on_touchend
                on:pointerdown=on_pointerdown
                on:pointerup=on_pointerup.clone()
                on:pointercancel=on_pointerup
                on:keydown=on_keydown
            >
                <LyricLines document=document active_index=active_index />
            </div>
        </div>
    }
}
