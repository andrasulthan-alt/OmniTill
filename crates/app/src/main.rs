//! OmniTill: a point of sale for cafes and small hotels.

mod api;
mod auth;
mod config;
mod db;
mod js;
mod live;
mod lock;
mod photo;
mod receipt;
mod shell;
mod state;
mod ui;
mod views;

use leptos::prelude::*;
use state::{Screen, app};
use wasm_bindgen::prelude::*;

fn main() {
    std::panic::set_hook(Box::new(crashed));
    let a = app();
    a.online.set(js::win().navigator().on_line());
    js::doc().set_title(config::NAME);
    views::settings::apply_theme();
    lock::watch();
    shell::read_route();
    ui::listen_for_escape();
    js::listen(&js::win(), "hashchange", |_| shell::read_route());
    js::listen(&js::win(), "offline", |_| app().online.set(false));
    js::listen(&js::win(), "online", |_| {
        app().online.set(true);
        live::came_online();
    });
    js::listen(&js::doc(), "visibilitychange", |_| {
        if js::visible() {
            live::came_online();
        }
    });
    if let Ok(Some(m)) = js::win().match_media("(prefers-color-scheme: light)") {
        js::listen(&m, "change", |_| views::settings::apply_theme());
    }
    offer_back_button();
    register_worker();
    if let Some(el) = js::doc().get_element_by_id("boot") {
        el.remove();
    }
    mount_to_body(Root);
    auth::boot();
}

#[component]
fn Root() -> impl IntoView {
    let a = app();
    auth::keep_cart();
    Effect::new(move |_| {
        let _ = js::doc().body().map(|b| b.class_list().toggle_with_force("is-locked", a.locked.get()));
    });
    view! {
        <div id="app" prop:inert=move || a.locked.get() || a.modals.with(|m| !m.is_empty())>
            {move || match a.screen.get() {
                Screen::Loading => view! { <div class="center"><p class="mono">"Loading"</p></div> }.into_any(),
                Screen::Setup(p) => view! { <auth::Setup problem_text=p/> }.into_any(),
                Screen::SignIn(n) => view! { <auth::SignIn note=n/> }.into_any(),
                Screen::Pending => view! { <auth::Pending/> }.into_any(),
                Screen::Fatal(t) => view! { <auth::Fatal text=t/> }.into_any(),
                Screen::Till => view! { <shell::Shell/> }.into_any(),
            }}
        </div>
        <ui::Modals/>
        <lock::Lock/>
        <ui::Toasts/>
    }
}

/// The Android app calls `omnitillBack()` when the back button is pressed. "done" means the page
/// used it (closed a dialog), "leave" means the app should go to the background.
fn offer_back_button() {
    let f = Closure::<dyn Fn() -> String>::new(|| {
        let a = app();
        let answer = if a.locked.get_untracked() {
            "leave"
        } else if ui::close_top() {
            "done"
        } else if a.cart_open.get_untracked() {
            a.cart_open.set(false);
            "done"
        } else {
            ""
        };
        answer.into()
    });
    let _ = js_sys::Reflect::set(&js::win(), &"omnitillBack".into(), f.as_ref());
    f.forget();
}

/// Keeps the app on the device so the website also opens without a connection.
fn register_worker() {
    let nav = js::win().navigator();
    // The Android app carries its own copy; some browsers have no service workers on plain http.
    if js::in_android() || !js_sys::Reflect::has(&nav, &"serviceWorker".into()).unwrap_or(false) {
        return;
    }
    let sw = nav.service_worker();
    if sw.controller().is_some() {
        js::listen(&sw, "controllerchange", |_| ui::toast("A new version is ready. It opens the next time you start the app."));
    }
    let _ = sw.register("sw.js");
}

/// A bug must not leave a frozen till. Sales are on the device already, so starting again is safe.
fn crashed(info: &std::panic::PanicHookInfo) {
    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = console, js_name = error)]
        fn log(s: &str);
    }
    log(&info.to_string());
    let doc = js::doc();
    if doc.get_element_by_id("crash").is_some() {
        return;
    }
    if let (Ok(a), Some(body)) = (doc.create_element("a"), doc.body()) {
        a.set_id("crash");
        let _ = a.set_attribute("href", "");
        a.set_text_content(Some("Something went wrong. Your sales are safe. Tap to start again."));
        let _ = body.append_child(&a);
    }
}
