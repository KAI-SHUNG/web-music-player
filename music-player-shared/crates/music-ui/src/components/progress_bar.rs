use leptos::prelude::*;
use music_core::format_time_secs;

/// Exact `.progress-row` matching original `index.html`.
#[component]
pub fn ProgressBar(
    #[prop(into)] position_secs: Signal<f64>,
    #[prop(into)] duration_secs: Signal<f64>,
    #[prop(into)] enabled: Signal<bool>,
    on_seek: Callback<f64>,
) -> impl IntoView {
    let (scrubbing, set_scrubbing) = signal(false);
    let (scrub_val, set_scrub_val) = signal(0.0f64);

    let effective_pos = move || {
        if scrubbing.get() {
            scrub_val.get()
        } else {
            position_secs.get()
        }
    };

    let available = move || {
        let dur = duration_secs.get();
        enabled.get() && dur.is_finite() && dur > 0.0
    };

    let progress_pct = move || {
        if !available() {
            return "0%".to_string();
        }
        let dur = duration_secs.get();
        let pct = (effective_pos() / dur * 100.0).clamp(0.0, 100.0);
        format!("{pct:.3}%")
    };

    view! {
        <div class="progress-row">
            <span id="elapsed" class="time">{move || format_time_secs(effective_pos())}</span>
            <input
                id="seek"
                type="range"
                min="0"
                max=move || if available() { duration_secs.get().to_string() } else { "0".to_string() }
                step="0.1"
                aria-label="播放进度"
                aria-valuetext=move || {
                    let dur_str = if available() {
                        format_time_secs(duration_secs.get())
                    } else {
                        "--:--".to_string()
                    };
                    format!("{} / {}", format_time_secs(effective_pos()), dur_str)
                }
                disabled=move || !available()
                prop:value=move || {
                    if available() {
                        effective_pos().clamp(0.0, duration_secs.get()).to_string()
                    } else {
                        "0".to_string()
                    }
                }
                style=move || format!("--progress: {}", progress_pct())
                on:input=move |ev| {
                    if let Ok(v) = event_target_value(&ev).parse::<f64>() {
                        set_scrubbing.set(true);
                        set_scrub_val.set(v);
                    }
                }
                on:pointercancel=move |_| set_scrubbing.set(false)
                on:change=move |ev| {
                    set_scrubbing.set(false);
                    if let Ok(v) = event_target_value(&ev).parse::<f64>() {
                        on_seek.run(v);
                    }
                }
            />
            <span id="duration" class="time">
                {move || if available() { format_time_secs(duration_secs.get()) } else { "--:--".to_string() }}
            </span>
        </div>
    }
}
