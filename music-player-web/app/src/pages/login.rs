use crate::services::ServicesHandle;
use crate::store::AppStore;
use leptos::prelude::*;
use music_ui::LoginCard;

#[component]
pub fn LoginPage() -> impl IntoView {
    let store = expect_context::<AppStore>();
    let services = expect_context::<ServicesHandle>();

    let on_submit = Callback::new(move |password: String| {
        services.with(|s| s.login(password));
    });

    view! {
        <LoginCard
            busy=store.auth_busy
            error=store.auth_error
            on_submit=on_submit
        />
    }
}
