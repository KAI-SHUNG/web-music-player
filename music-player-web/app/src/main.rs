mod app;
mod audio;
mod backend;
mod components;
mod config;
mod pages;
mod services;
mod storage;
mod store;
mod sync;
mod view_model;

use app::App;
use leptos::prelude::*;

fn main() {
    console_error_panic_hook::set_once();
    mount_to_body(App);
}
