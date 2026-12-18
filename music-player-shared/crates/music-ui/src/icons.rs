use leptos::prelude::*;

/// Inline Lucide SVG icons (ISC License — see THIRD_PARTY_NOTICES.md).
/// Exact paths from original music-player/index.html.

#[component]
pub fn IconLock() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
             stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <rect x="5" y="10" width="14" height="11" rx="2"/>
            <path d="M8 10V7a4 4 0 0 1 8 0v3m-4 5v2"/>
        </svg>
    }
}

#[component]
pub fn IconDisc() -> impl IntoView {
    view! {
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8"
             stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <circle cx="12" cy="12" r="9"/>
            <circle cx="12" cy="12" r="2.5"/>
            <path d="M6 12a6 6 0 0 1 6-6m0 12a6 6 0 0 0 6-6"/>
        </svg>
    }
}

#[component]
pub fn IconPrevious() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M17.971 4.285A2 2 0 0 1 21 6v12a2 2 0 0 1-3.029 1.715l-9.997-5.998a2 2 0 0 1-.003-3.432z"/>
            <path d="M3 20V4"/>
        </svg>
    }
}

#[component]
pub fn IconPlay() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"/>
        </svg>
    }
}

#[component]
pub fn IconPause() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <rect x="14" y="3" width="5" height="18" rx="1"/>
            <rect x="5" y="3" width="5" height="18" rx="1"/>
        </svg>
    }
}

#[component]
pub fn IconNext() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M21 4v16"/>
            <path d="M6.029 4.285A2 2 0 0 0 3 6v12a2 2 0 0 0 3.029 1.715l9.997-5.998a2 2 0 0 0 .003-3.432z"/>
        </svg>
    }
}

#[component]
pub fn IconVolumeHigh() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"/>
            <path d="M16 9a5 5 0 0 1 0 6"/>
            <path d="M19.364 18.364a9 9 0 0 0 0-12.728"/>
        </svg>
    }
}

#[component]
pub fn IconVolumeLow() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z"/>
            <path d="M16 9a5 5 0 0 1 0 6"/>
        </svg>
    }
}

#[component]
pub fn IconVolumeOff() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M11 4.702a.7.7 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.7.7 0 0 0 11 19.298z"/>
            <path d="m16.5 14.5 5-5"/>
            <path d="m16.5 9.5 5 5"/>
        </svg>
    }
}

#[component]
pub fn IconSequence() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="M16 5H3"/>
            <path d="M11 12H3"/>
            <path d="M11 19H3"/>
            <path d="M21 16V5"/>
            <circle cx="18" cy="16" r="3"/>
        </svg>
    }
}

#[component]
pub fn IconShuffle() -> impl IntoView {
    view! {
        <svg class="control-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor"
             stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d="m18 14 4 4-4 4"/>
            <path d="m18 2 4 4-4 4"/>
            <path d="M2 18h1.973a4 4 0 0 0 3.3-1.7l5.454-8.6a4 4 0 0 1 3.3-1.7H22"/>
            <path d="M2 6h1.972a4 4 0 0 1 3.6 2.2"/>
            <path d="M22 18h-6.041a4 4 0 0 1-3.3-1.8l-.359-.45"/>
        </svg>
    }
}
