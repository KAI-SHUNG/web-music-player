use leptos::prelude::*;
use music_core::{lyric_emphasis_px, LyricDocument};

/// Pure presentation component for `#lyric-lines` with exact `+4px` / `+1px` / `0px` emphasis.
#[component]
pub fn LyricLines(
    #[prop(into)] document: Signal<LyricDocument>,
    #[prop(into)] active_index: Signal<Option<usize>>,
) -> impl IntoView {
    view! {
        <div id="lyric-lines">
            {move || match document.get() {
                LyricDocument::Empty => Vec::new(),
                LyricDocument::Plain(text) => vec![view! { <p>{text}</p> }.into_any()],
                LyricDocument::Timed(lines) => {
                    let active = active_index.get();
                    lines
                        .into_iter()
                        .enumerate()
                        .map(|(i, line)| {
                            let is_active = active == Some(i);
                            let emp = lyric_emphasis_px(i, active);
                            view! {
                                <p
                                    class:active=is_active
                                    style=format!("--lyric-emphasis: {emp}px")
                                >
                                    {line.text}
                                </p>
                            }
                            .into_any()
                        })
                        .collect()
                }
            }}
        </div>
    }
}
