use crate::icons::IconLock;
use leptos::prelude::*;

/// Exact login card matching original `#auth-gate` in `index.html`.
#[component]
pub fn LoginCard(
    #[prop(into)] busy: Signal<bool>,
    #[prop(into)] error: Signal<String>,
    on_submit: Callback<String>,
) -> impl IntoView {
    let (password, set_password) = signal(String::new());

    let handle_submit = move |ev: leptos::ev::SubmitEvent| {
        ev.prevent_default();
        if busy.get_untracked() {
            return;
        }
        on_submit.run(password.get_untracked());
    };

    view! {
        <section id="auth-gate" class="card" aria-labelledby="auth-title">
            <div class="auth-lock" aria-hidden="true">
                <IconLock />
            </div>
            <h1 id="auth-title">"登录听歌"</h1>
            <p class="auth-intro">"输入访问密码，开启你的音乐。"</p>
            <form id="auth-form" on:submit=handle_submit>
                <label for="auth-password">"访问密码"</label>
                <input
                    id="auth-password"
                    type="password"
                    name="password"
                    autocomplete="current-password"
                    placeholder="请输入密码"
                    maxlength="1024"
                    prop:value=move || password.get()
                    on:input=move |ev| set_password.set(event_target_value(&ev))
                />
                <button id="auth-submit" type="submit" disabled=move || busy.get()>
                    {move || if busy.get() { "正在登录…" } else { "登录" }}
                </button>
                <p id="auth-error" role="alert">{move || error.get()}</p>
            </form>
        </section>
    }
}
