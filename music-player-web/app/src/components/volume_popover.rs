use leptos::prelude::*;
use music_ui::{IconVolumeHigh, IconVolumeLow, IconVolumeOff};

/// Exact `#volume-control` popover matching original `index.html`.
#[component]
pub fn VolumePopover(
    #[prop(into)] volume: Signal<f32>,
    #[prop(into)] muted: Signal<bool>,
    on_change: Callback<f32>,
) -> impl IntoView {
    let (pinned, set_pinned) = signal(false);
    let (hovered, set_hovered) = signal(false);
    let open = move || pinned.get() || hovered.get();

    let effective_level = move || if muted.get() { 0.0 } else { volume.get() };
    let percent = move || (effective_level() * 100.0).round() as u32;

    view! {
        <div
            id="volume-control"
            on:pointerenter=move |ev: web_sys::PointerEvent| {
                if ev.pointer_type() != "touch" {
                    set_hovered.set(true);
                }
            }
            on:pointerleave=move |_| set_hovered.set(false)
            on:keydown=move |ev: web_sys::KeyboardEvent| {
                if ev.key() == "Escape" {
                    set_pinned.set(false);
                    set_hovered.set(false);
                }
            }
        >
            <button
                id="volume-button"
                class="icon-button"
                type="button"
                aria-label="调整音量"
                aria-expanded=move || open().to_string()
                aria-controls="volume-popup"
                on:click=move |_| set_pinned.update(|p| *p = !*p)
            >
                {move || {
                    let lvl = effective_level();
                    if lvl <= 0.0 {
                        view! { <IconVolumeOff /> }.into_any()
                    } else if lvl <= 0.4 {
                        view! { <IconVolumeLow /> }.into_any()
                    } else {
                        view! { <IconVolumeHigh /> }.into_any()
                    }
                }}
            </button>
            <div id="volume-popup" role="group" aria-label="音量调节" hidden=move || !open()>
                <input
                    id="volume"
                    type="range"
                    min="0"
                    max="100"
                    step="1"
                    aria-label="音量"
                    aria-valuetext=move || format!("{}%", percent())
                    prop:value=move || percent().to_string()
                    style=move || format!("--volume: {}%", percent())
                    on:input=move |ev| {
                        if let Ok(v) = event_target_value(&ev).parse::<f32>() {
                            on_change.run((v / 100.0).clamp(0.0, 1.0));
                        }
                    }
                />
            </div>
        </div>
    }
}
