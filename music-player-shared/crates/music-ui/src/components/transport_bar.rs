use crate::icons::{IconNext, IconPause, IconPlay, IconPrevious, IconSequence, IconShuffle};
use leptos::prelude::*;
use music_protocol::PlaybackMode;

/// Exact `.transport` bar matching original `index.html`.
#[component]
pub fn TransportBar(
    #[prop(into)] is_playing: Signal<bool>,
    #[prop(into)] mode: Signal<PlaybackMode>,
    on_previous: Callback<()>,
    on_toggle_play: Callback<()>,
    on_next: Callback<()>,
    on_toggle_shuffle: Callback<()>,
    children: Children,
) -> impl IntoView {
    let is_shuffle = move || mode.get() == PlaybackMode::Shuffle;

    view! {
        <div class="transport">
            <button
                id="previous"
                class="icon-button"
                type="button"
                aria-label="上一首"
                on:click=move |_| on_previous.run(())
            >
                <IconPrevious />
            </button>
            <button
                id="toggle-play"
                class="icon-button"
                type="button"
                aria-label=move || if is_playing.get() { "暂停" } else { "播放" }
                on:click=move |_| on_toggle_play.run(())
            >
                {move || if is_playing.get() {
                    view! { <IconPause /> }.into_any()
                } else {
                    view! { <IconPlay /> }.into_any()
                }}
            </button>
            <button
                id="next"
                class="icon-button"
                type="button"
                aria-label="下一首"
                on:click=move |_| on_next.run(())
            >
                <IconNext />
            </button>

            {children()}

            <button
                id="shuffle"
                class="icon-button"
                type="button"
                aria-pressed=move || is_shuffle().to_string()
                aria-label=move || {
                    if is_shuffle() {
                        "随机播放，点击切换为顺序播放"
                    } else {
                        "顺序播放，点击切换为随机播放"
                    }
                }
                on:click=move |_| on_toggle_shuffle.run(())
            >
                {move || if is_shuffle() {
                    view! { <IconShuffle /> }.into_any()
                } else {
                    view! { <IconSequence /> }.into_any()
                }}
            </button>
        </div>
    }
}
