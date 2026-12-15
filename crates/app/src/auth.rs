//! From opening the app to standing at the till: connect, sign in, wait for approval, unlock.

use crate::state::{Screen, app};
use crate::ui::{self, Logo, field, problem};
use crate::{api, config, db, js, live, lock};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::cart::Cart;
use omnitill_core::config::Connection;
use serde::{Deserialize, Serialize};

const OWN_DB: &str = "ot.db";
/// Where version 1 kept an address that was typed in.
const OLD_DB: &str = "ot.cfg";
const CART: &str = "ot.cart";
const NO_SERVER: &str = "The database does not answer. Check the internet connection. A free Supabase project also goes to sleep after a week without use; its owner can wake it in the Supabase dashboard.";

// ---- which database ---------------------------------------------------------------------

fn built_in() -> Option<Connection> {
    Connection::check(config::URL, config::KEY).ok()
}
fn saved(key: &str) -> Option<Connection> {
    let c: Connection = serde_json::from_str(&js::load(key)?).ok()?;
    Connection::check(&c.url, &c.key).ok()
}

pub fn boot() {
    let a = app();
    let typed_in_v1 = || saved(OLD_DB).filter(|c| !config::CLOSED.contains(&c.host()));
    match saved(OWN_DB).or_else(typed_in_v1).or_else(built_in) {
        None => a.screen.set(Screen::Setup(String::new())),
        Some(c) => {
            a.conn.set(c);
            if api::restore() {
                spawn_local(enter(false));
            } else {
                a.screen.set(Screen::SignIn(String::new()));
            }
        }
    }
}

// ---- entering and leaving ----------------------------------------------------------------

/// `fresh`: the password was typed just now, so the device PIN is not asked as well.
async fn enter(fresh: bool) {
    let a = app();
    a.screen.set(Screen::Loading);
    let fatal = |m: String| app().screen.set(Screen::Fatal(m));
    let p = match api::load_profile().await {
        Ok(Some(p)) => p,
        Ok(None) => return fatal("Your account has no profile row. Run supabase/schema.sql in the Supabase SQL Editor, then sign out and sign in again.".into()),
        Err(_) if a.session.with_untracked(Option::is_none) => return, // signed out meanwhile
        Err(e) if e.is_offline() => return fatal(NO_SERVER.into()),
        Err(e) => return fatal(format!("Could not read your profile: {e} If this is a new project, run supabase/schema.sql in the SQL Editor.")),
    };
    if !p.may_enter() {
        return a.screen.set(Screen::Pending);
    }
    if fresh {
        // A PIN left by someone else is of no use to this person.
        if lock::config().is_some_and(|c| c.uid.is_some_and(|u| u != a.uid())) {
            lock::remove();
        }
    } else if lock::config().is_some() && !lock::ask_pin().await {
        return panic().await;
    }
    if let Err(e) = api::load_catalog().await {
        return fatal(format!("Could not load data: {e}"));
    }
    if a.session.with_untracked(Option::is_none) {
        return;
    }
    restore_cart();
    live::count().await;
    live::start();
    spawn_local(live::flush());
    a.screen.set(Screen::Till);
    if lock::config().is_none() && js::first_time("ot.pinask") {
        offer_pin();
    }
}

/// Shows the sign-in page after the sign-in ended by itself. Waiting sales stay on the device.
pub fn signed_out(note: &str) {
    live::stop();
    app().reset();
    app().screen.set(Screen::SignIn(note.into()));
}

pub async fn sign_out() {
    live::stop();
    js::forget(CART);
    js::forget_first_time("ot.pinask");
    app().reset_after(api::sign_out()).await;
}

/// Duress PIN, forgotten PIN or too many wrong tries: leave no trace except sales that still have to be sent.
pub async fn panic() {
    live::stop();
    lock::remove();
    js::forget(CART);
    let a = app();
    a.modals.set(vec![]);
    a.screen.set(Screen::Loading);
    db::clear_copies().await;
    a.reset_after(api::sign_out()).await;
}

impl crate::state::App {
    /// Shows the sign-in page at once; telling the server may take a while and may fail.
    async fn reset_after(&self, tell_server: impl Future<Output = ()> + 'static) {
        // The first step of `tell_server` takes the token out of the app.
        spawn_local(tell_server);
        js::sleep(0).await;
        self.reset();
        self.screen.set(Screen::SignIn(String::new()));
    }
}

fn offer_pin() {
    ui::open("Protect this device", |d| {
        view! {
            <p class="muted">"Set a PIN so nobody can use the till if you walk away. It locks the screen after a few idle minutes."</p>
            <div class="row end gap">
                <button type="button" class="btn" on:click=move |_| d.close()>"Not now"</button>
                <button type="button" class="btn primary" on:click=move |_| { d.close(); lock::setup_dialog() }>"Set PIN"</button>
            </div>
        }
        .into_any()
    });
}

// ---- the open order survives a reload --------------------------------------------------------

#[derive(Serialize, Deserialize)]
struct SavedCart {
    uid: String,
    cart: Cart,
}

fn restore_cart() {
    let a = app();
    let Some(s) = js::load(CART).and_then(|s| serde_json::from_str::<SavedCart>(&s).ok()) else { return };
    if s.uid == a.uid() && a.cart.with_untracked(Cart::is_empty) {
        let mut cart = s.cart;
        a.products.with_untracked(|p| a.bookings.with_untracked(|b| cart.tidy(p, b)));
        a.cart.set(cart);
    }
}

pub fn keep_cart() {
    Effect::new(move |_| {
        let a = app();
        let cart = a.cart.get();
        if a.screen.get_untracked() == Screen::Till {
            js::save(CART, &serde_json::to_string(&SavedCart { uid: a.uid(), cart }).unwrap_or_default());
        }
    });
}

// ---- pages ----------------------------------------------------------------------------------------

#[component]
pub fn Setup(problem_text: String) -> impl IntoView {
    let [url, key] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let err = RwSignal::new(problem_text);
    let connect = move || match Connection::check(&url.get_untracked(), &key.get_untracked()) {
        Err(e) => err.set(e.into()),
        Ok(c) => {
            if js::save(OWN_DB, &serde_json::to_string(&c).unwrap_or_default()) {
                js::forget("ot-auth");
                boot();
            } else {
                err.set("Storage is blocked in this browser.".into());
            }
        }
    };
    view! {
        <div class="center">
            <form class="auth" on:submit=move |e| { e.prevent_default(); connect() }>
                <Logo/>
                <h2>"Connect to your database"</h2>
                <p class="muted">"Paste the Project URL and the anon (public) key from Supabase: Project settings, API. See the README for the one-time setup."</p>
                {field("Project URL", "", view! { <input type="url" required placeholder="https://xxxx.supabase.co" autocomplete="off" spellcheck="false" bind:value=url/> })}
                {field("Anon key", "", view! { <input type="text" required placeholder="anon / publishable key" autocomplete="off" spellcheck="false" bind:value=key/> })}
                {problem(err)}
                <button class="btn primary block">"Connect"</button>
                {built_in().map(|_| view! {
                    <button type="button" class="link" on:click=move |_| { js::forget(OWN_DB); js::forget(OLD_DB); boot() }>"Go back to the built-in database"</button>
                })}
            </form>
        </div>
    }
}

#[component]
pub fn SignIn(note: String) -> impl IntoView {
    let up = RwSignal::new(false);
    let [email, password, name] = std::array::from_fn(|_| RwSignal::new(String::new()));
    let (err, busy) = (RwSignal::new(note), RwSignal::new(false));
    let go = move || async move {
        let (e, p) = (email.get_untracked(), password.get_untracked());
        let done = if up.get_untracked() { api::sign_up(&e, &p, &name.get_untracked()).await } else { api::sign_in(&e, &p).await.map(|_| true) };
        match done {
            Ok(true) => enter(true).await,
            Ok(false) => {
                up.set(false);
                err.set("Account created. Confirm your email, then sign in.".into());
            }
            Err(e) if e.is_offline() => err.set(NO_SERVER.into()),
            Err(e) => err.set(e.to_string()),
        }
    };
    view! {
        <div class="center">
            <form class="auth" on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(busy, go()) }>
                <Logo/>
                <h2>{move || if up.get() { "Create your account" } else { "Sign in to continue" }}</h2>
                {move || up.get().then(|| field("Your name", "", view! { <input type="text" required autocomplete="name" maxlength="60" bind:value=name/> }))}
                {field("Email", "", view! { <input type="email" required autocomplete="username" autocapitalize="none" spellcheck="false" bind:value=email/> })}
                {field("Password", "", view! {
                    <input type="password" required minlength=move || if up.get() { "8" } else { "1" } placeholder=move || if up.get() { "8 characters or more" } else { "" }
                        autocomplete=move || if up.get() { "new-password" } else { "current-password" } bind:value=password/>
                })}
                {problem(err)}
                <button class="btn primary block" class:busy=busy prop:disabled=busy>{move || if up.get() { "Create account" } else { "Sign in" }}</button>
                <div class="row between mt">
                    <button type="button" class="btn sm" on:click=move |_| { up.update(|u| *u = !*u); err.set(String::new()) }>
                        {move || if up.get() { "I have an account" } else { "Create account" }}
                    </button>
                    <button type="button" class="link" on:click=move |_| app().screen.set(Screen::Setup(String::new()))>"Use another database"</button>
                </div>
                {move || up.get().then(|| view! { <p class="faint mt">"The first account becomes the admin. Later accounts wait for the admin to approve them."</p> })}
            </form>
        </div>
    }
}

#[component]
pub fn Pending() -> impl IntoView {
    let a = app();
    let disabled = move || a.profile.with(|p| p.as_ref().is_some_and(|p| !p.active));
    let check = move || async move {
        let ok = matches!(api::load_profile().await, Ok(Some(p)) if p.may_enter());
        if ok && app().screen.get_untracked() == Screen::Pending {
            enter(false).await;
        }
        ok
    };
    let again = StoredValue::new_local(gloo_timers::callback::Interval::new(8000, move || {
        spawn_local(async move {
            let _ = check().await;
        })
    }));
    on_cleanup(move || again.dispose());
    let busy = RwSignal::new(false);
    view! {
        <div class="center">
            <div class="auth">
                <Logo/>
                <h2>{move || if disabled() { "Account disabled" } else { "Waiting for approval" }}</h2>
                <p class="muted">{move || if disabled() {
                    "An admin turned this account off. Ask them to switch it back on.".to_string()
                } else {
                    format!("You are signed in as {}. An admin must approve your account and give it a role. This page updates by itself.", a.email())
                }}</p>
                <div class="row gap">
                    <button type="button" class="btn" class:busy=busy on:click=move |_| ui::run(busy, async move { if !check().await { ui::toast("Still waiting") } })>"Check again"</button>
                    <button type="button" class="btn" on:click=|_| spawn_local(sign_out())>"Sign out"</button>
                </div>
            </div>
        </div>
    }
}

#[component]
pub fn Fatal(text: String) -> impl IntoView {
    view! {
        <div class="center">
            <div class="auth">
                <Logo/>
                <p class="form-err">{text}</p>
                <div class="row gap">
                    <button type="button" class="btn primary" on:click=|_| spawn_local(enter(false))>"Try again"</button>
                    <button type="button" class="btn" on:click=|_| spawn_local(sign_out())>"Sign out"</button>
                </div>
            </div>
        </div>
    }
}
