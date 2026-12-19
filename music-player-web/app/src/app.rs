use crate::config::load_runtime_config;
use crate::pages::{LoginPage, PlayerPage};
use crate::pwa::PwaLifecycle;
use crate::services::{ServicesHandle, WebServices};
use crate::store::AppStore;
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn App() -> impl IntoView {
    let store = AppStore::new();
    let (services_sig, set_services) = signal(None::<ServicesHandle>);
    let (init_error, set_init_error) = signal(None::<String>);
    let pwa_holder: StoredValue<Option<PwaLifecycle>, LocalStorage> = StoredValue::new_local(None);

    provide_context(store);

    Effect::new(move |_| {
        spawn_local(async move {
            let cfg = load_runtime_config().await;
            match WebServices::new(store, &cfg.api_base) {
                Ok(svc) => {
                    pwa_holder.set_value(Some(PwaLifecycle::init(svc.clone())));
                    svc.bootstrap();
                    set_services.set(Some(ServicesHandle::new(svc)));
                }
                Err(e) => set_init_error.set(Some(e)),
            }
        });
    });

    view! {
        {move || {
            if let Some(err) = init_error.get() {
                return view! { <p role="alert">{err}</p> }.into_any();
            }
            let Some(handle) = services_sig.get() else {
                return ().into_any();
            };
            provide_context(handle);
            if !store.ready.get() {
                return ().into_any();
            }
            if store.authenticated.get() {
                view! { <PlayerPage /> }.into_any()
            } else {
                view! { <LoginPage /> }.into_any()
            }
        }}
    }
}
