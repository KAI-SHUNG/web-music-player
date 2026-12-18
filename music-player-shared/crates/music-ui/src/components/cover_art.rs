use crate::icons::IconDisc;
use leptos::prelude::*;

/// Exact `58x58` `.record` block from original `index.html`.
/// Displays album cover when available (same dimensions & radius), falling back to spinning vinyl disc.
#[component]
pub fn CoverArt(
    #[prop(into)] is_playing: Signal<bool>,
    #[prop(into)] cover_url: Signal<Option<String>>,
) -> impl IntoView {
    let (img_failed, set_img_failed) = signal(false);

    Effect::new(move |_| {
        let _ = cover_url.get();
        set_img_failed.set(false);
    });

    view! {
        <div class="record" class:is-playing=move || is_playing.get() aria-hidden="true">
            {move || match cover_url.get() {
                Some(url) if !url.is_empty() && !img_failed.get() => view! {
                    <img
                        src=url
                        alt=""
                        on:error=move |_| set_img_failed.set(true)
                    />
                }.into_any(),
                _ => view! { <IconDisc /> }.into_any(),
            }}
        </div>
    }
}
