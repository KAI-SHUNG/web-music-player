use crate::components::{LyricScrollShell, VolumePopover};
use crate::services::ServicesHandle;
use crate::store::AppStore;
use crate::view_model::{compute_library_status, compute_search_results};
use leptos::prelude::*;
use music_protocol::TrackId;
use music_ui::{CoverArt, ProgressBar, TrackRow, TransportBar};

#[component]
pub fn PlayerPage() -> impl IntoView {
    let store = expect_context::<AppStore>();
    let services = expect_context::<ServicesHandle>();

    let now_title = Signal::derive(move || {
        store
            .current_track
            .get()
            .map(|t| t.file_name)
            .unwrap_or_else(|| "选择一首歌曲开始播放".to_string())
    });

    let cover_url = Signal::derive(move || {
        let track = store.current_track.get()?;
        services.with(|s| s.cover_url_for(&track))
    });

    let has_current = Signal::derive(move || store.current_track.get().is_some());

    let search_derived = Memo::new(move |_| {
        let tracks = store.tracks.get();
        let q = store.search_query.get();
        compute_search_results(&tracks, &q)
    });

    let library_status = Signal::derive(move || {
        compute_library_status(
            &store.tracks.get(),
            store.mode.get(),
            store.library_loading.get(),
        )
    });

    let on_play_track = Callback::new(move |id: TrackId| services.with(|s| s.play_track(id)));
    let on_toggle_queue =
        Callback::new(move |id: TrackId| services.with(|s| s.toggle_up_next(id)));
    let on_previous = Callback::new(move |()| services.with(|s| s.play_previous()));
    let on_toggle_play = Callback::new(move |()| services.with(|s| s.toggle_play()));
    let on_next = Callback::new(move |()| services.with(|s| s.play_next()));
    let on_toggle_shuffle = Callback::new(move |()| services.with(|s| s.toggle_shuffle()));
    let on_seek = Callback::new(move |pos: f64| services.with(|s| s.seek_to(pos)));
    let on_volume = Callback::new(move |vol: f32| services.with(|s| s.set_volume(vol)));
    let on_logout = move |_| services.with(|s| s.logout());
    let on_refresh = move |_| services.with(|s| s.refresh_library(true));
    let on_search_input = move |ev| services.with(|s| s.set_search_query(event_target_value(&ev)));
    let on_details_toggle = move |ev: web_sys::Event| {
        use wasm_bindgen::JsCast;
        if let Some(el) = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::HtmlDetailsElement>().ok())
        {
            services.with(|s| s.set_library_expanded(el.open()));
        }
    };

    view! {
        <main id="app-content">
            <section class="card player-card" aria-label="播放器">
                <div class="now-heading">
                    <CoverArt is_playing=store.is_playing cover_url=cover_url />
                    <div class="now-copy">
                        <p class="eyebrow">"当前歌曲"</p>
                        <div id="now" aria-live="polite">{move || now_title.get()}</div>
                    </div>
                    <button id="logout" type="button" on:click=on_logout>"退出登录"</button>
                </div>

                <ProgressBar
                    position_secs=store.position_secs
                    duration_secs=store.duration_secs
                    enabled=has_current
                    on_seek=on_seek
                />

                <TransportBar
                    is_playing=store.is_playing
                    mode=store.mode
                    on_previous=on_previous
                    on_toggle_play=on_toggle_play
                    on_next=on_next
                    on_toggle_shuffle=on_toggle_shuffle
                >
                    <VolumePopover
                        volume=store.volume
                        muted=store.muted
                        on_change=on_volume
                    />
                </TransportBar>

                <p id="queue-status" role="status">{move || store.queue_status.get()}</p>
                <p id="notice" role="status">{move || store.notice.get()}</p>

                <LyricScrollShell
                    document=store.lyric_doc
                    active_index=store.active_lyric_index
                    status_text=store.lyric_status
                />
            </section>

            <section class="card search-card" aria-label="歌曲搜索">
                <label class="search-label" for="search">"搜索歌曲"</label>
                <input
                    id="search"
                    type="search"
                    placeholder="输入歌名或歌手"
                    autocomplete="off"
                    prop:value=move || store.search_query.get()
                    on:input=on_search_input
                />
                <p
                    id="search-status"
                    role="status"
                    hidden=move || store.search_query.get().trim().is_empty()
                >
                    {move || search_derived.get().1}
                </p>
                <ul
                    id="results"
                    class="track-list"
                    aria-label="搜索结果"
                    hidden=move || store.search_query.get().trim().is_empty()
                >
                    <For
                        each=move || search_derived.get().0
                        key=|t| t.id.clone()
                        children=move |track| {
                            let tid_cur = track.id.clone();
                            let tid_q = track.id.clone();
                            let is_current = Signal::derive(move || {
                                store.current_track.get().map(|c| c.id) == Some(tid_cur.clone())
                            });
                            let is_queued = Signal::derive(move || {
                                store.up_next_set.get().contains(&tid_q)
                            });
                            view! {
                                <TrackRow
                                    track=track
                                    is_current=is_current
                                    is_queued=is_queued
                                    on_play=on_play_track
                                    on_toggle_queue=on_toggle_queue
                                />
                            }
                        }
                    />
                </ul>
            </section>

            <section class="card" aria-labelledby="library-title">
                <div class="library-head">
                    <div>
                        <h2 id="library-title">"歌曲列表"</h2>
                        <p id="status" role="status">{move || library_status.get()}</p>
                    </div>
                    <button id="refresh" type="button" on:click=on_refresh>"刷新列表"</button>
                </div>
                <details
                    id="library"
                    prop:open=move || store.library_expanded.get()
                    on:toggle=on_details_toggle
                >
                    <summary>"全部歌曲"</summary>
                    <ul id="tracks" class="track-list" aria-label="全部歌曲">
                        <For
                            each=move || store.tracks.get()
                            key=|t| t.id.clone()
                            children=move |track| {
                                let tid_cur = track.id.clone();
                                let tid_q = track.id.clone();
                                let is_current = Signal::derive(move || {
                                    store.current_track.get().map(|c| c.id) == Some(tid_cur.clone())
                                });
                                let is_queued = Signal::derive(move || {
                                    store.up_next_set.get().contains(&tid_q)
                                });
                                view! {
                                    <TrackRow
                                        track=track
                                        is_current=is_current
                                        is_queued=is_queued
                                        on_play=on_play_track
                                        on_toggle_queue=on_toggle_queue
                                    />
                                }
                            }
                        />
                    </ul>
                </details>
            </section>
        </main>
    }
}
