use leptos::prelude::*;
use music_protocol::{Track, TrackId};

/// Exact track list row (`li` with `.track-play` + `.queue-add`) matching original `index.html`.
#[component]
pub fn TrackRow(
    track: Track,
    #[prop(into)] is_current: Signal<bool>,
    #[prop(into)] is_queued: Signal<bool>,
    on_play: Callback<TrackId>,
    on_toggle_queue: Callback<TrackId>,
) -> impl IntoView {
    let play_id = track.id.clone();
    let queue_id = track.id.clone();
    let display_name = track.file_name.clone();
    let aria_name = track.file_name.clone();

    view! {
        <li>
            <button
                type="button"
                class="track-play"
                aria-current=move || is_current.get().to_string()
                on:click=move |_| on_play.run(play_id.clone())
            >
                {display_name}
            </button>
            <button
                type="button"
                class="queue-add"
                aria-pressed=move || is_queued.get().to_string()
                aria-label=move || {
                    let action = if is_queued.get() { "取消待播" } else { "下一首播放" };
                    format!("{action}：{aria_name}")
                }
                on:click=move |_| on_toggle_queue.run(queue_id.clone())
            >
                {move || if is_queued.get() { "取消待播" } else { "下一首播放" }}
            </button>
        </li>
    }
}
