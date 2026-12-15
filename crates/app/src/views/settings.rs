use crate::js;
use crate::state::{Screen, app};
use crate::ui::{self, choices, field, icon, problem};
use crate::{api, auth, config, lock};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::Dec;
use omnitill_core::model::Role;
use omnitill_core::rest::Query;
use serde_json::json;

const THEME: &str = "ot.theme";

/// `None` follows the phone or computer.
fn theme() -> Option<&'static str> {
    match js::load(THEME).as_deref() {
        Some("light") => Some("light"),
        Some("dark") => Some("dark"),
        _ => None,
    }
}

/// Android says it itself, because the browser part of Android 10 to 12 always answers "light".
fn phone_theme() -> Option<&'static str> {
    js::android("night", &[]).map(|night| if night.is_truthy() { "dark" } else { "light" })
}

pub fn apply_theme() {
    let Some(root) = js::doc().document_element() else { return };
    let t = theme().or_else(phone_theme);
    let _ = match t {
        Some(t) => root.set_attribute("data-theme", t),
        None => root.remove_attribute("data-theme"),
    };
    let light = t.map_or_else(|| js::win().match_media("(prefers-color-scheme: light)").ok().flatten().is_some_and(|m| m.matches()), |t| t == "light");
    if let Ok(Some(m)) = js::doc().query_selector("meta[name=theme-color]") {
        let _ = m.set_attribute("content", if light { "#f2f2f0" } else { "#0c0c0d" });
    }
    js::android("setLook", &[if light { "light" } else { "dark" }]);
}

#[component]
pub fn Settings() -> impl IntoView {
    let a = app();
    let look = RwSignal::new(theme());
    let set_look = move |t: Option<&'static str>| {
        match t {
            Some(t) => {
                js::save(THEME, t);
            }
            None => js::forget(THEME),
        }
        look.set(t);
        apply_theme();
    };
    let leave = |_| {
        let n = app().waiting.get_untracked();
        if n.mine + n.rejected > 0 {
            ui::confirm("Sign out?", "Some sales are not on the server yet. They stay on this device and are sent when you sign in here again.", "Sign out", || {
                spawn_local(auth::sign_out())
            });
        } else {
            spawn_local(auth::sign_out());
        }
    };
    view! {
        <div class="page-h"><h1>"Settings"</h1></div>
        <div class="card">
            <h3>"Account"</h3>
            <div class="list-item">
                <span>{move || { let n = a.profile.with(|p| p.as_ref().map(|p| p.full_name.clone()).unwrap_or_default()); if n.is_empty() { a.email() } else { n } }}<div class="muted">{move || a.email()}</div></span>
                <span class="tag solid">{move || a.role().label()}</span>
            </div>
            <div class="row end"><button type="button" class="btn" on:click=leave>{icon("logout", 18)}"Sign out"</button></div>
        </div>
        <div class="card mt">
            <h3>"This device"</h3>
            <div class="list-item"><span>"Appearance"</span>{choices("Theme", "seg", vec![(None, "Auto".into()), (Some("dark"), "Dark".into()), (Some("light"), "Light".into())], move || look.get(), set_look)}</div>
            <PinSettings/>
        </div>
        {move || (a.role() == Role::Admin).then(|| view! { <Business/> })}
        <div class="card mt">
            <h3>"About"</h3>
            <p class="muted">{format!("{} is free software. Data lives in your own Supabase project. The code never sends it anywhere else.", config::NAME)}</p>
            <div class="list-item"><span>"Database"</span><span class="muted">{move || a.conn.with(|c| c.host().to_string())}</span></div>
            <div class="list-item"><span>"Version"</span><span class="muted num">{env!("CARGO_PKG_VERSION")}</span></div>
        </div>
    }
}

#[component]
fn PinSettings() -> impl IntoView {
    let a = app();
    // Read again whenever a dialog closes, so the texts below are always right.
    let cfg = move || {
        a.modals.track();
        a.pin_set.track();
        lock::config()
    };
    let change = |f: fn(&mut omnitill_core::lock::LockCfg, u32), v: u32| {
        if let Some(mut c) = lock::config() {
            f(&mut c, v);
            lock::store(&c);
            ui::toast("Saved");
        }
    };
    move || {
        let on = a.pin_set.get();
        view! {
            <div class="list-item">
                <span>"PIN lock"<div class="muted">{if on { "On. The screen locks when nobody touches it." } else { "Off. Anyone holding this device can use it." }}</div></span>
                <div class="row gap">
                    {on.then(|| view! { <button type="button" class="btn sm" on:click=|_| lock::lock_now()>"Lock now"</button> })}
                    <button type="button" class="btn sm" on:click=|_| lock::setup_dialog()>{if on { "Change" } else { "Set PIN" }}</button>
                </div>
            </div>
            {on.then(|| {
                let c = lock::config().unwrap_or_default();
                view! {
                    <div class="list-item"><span>"Lock after"</span>
                        <select class="short-select" aria-label="Idle minutes" on:change=move |e| change(|c, v| c.idle = v, event_target_value(&e).parse().unwrap_or(2))>
                            {[(1, "1 minute"), (2, "2 minutes"), (5, "5 minutes"), (15, "15 minutes"), (0, "Never")].map(|(v, l)| view! { <option value=v.to_string() selected=c.idle == v>{l}</option> }).collect_view()}
                        </select>
                    </div>
                    <div class="list-item">
                        <span class="grow">"Scrambled keypad"<div class="muted">"Digits move around every time, so smudges and shoulder surfing reveal less."</div></span>
                        <input type="checkbox" aria-label="Scrambled keypad" checked=c.scramble on:change=move |e| change(|c, v| c.scramble = v == 1, event_target_checked(&e).into())/>
                    </div>
                    <div class="list-item">
                        <span class="grow">"Duress PIN"<div class="muted">{move || if cfg().is_some_and(|c| c.dhash.is_some()) { "Set. Typing it signs this device out and clears cached data." } else { "Not set." }}</div></span>
                        <div class="row gap">
                            <button type="button" class="btn sm" on:click=|_| lock::duress_dialog()>{move || if cfg().is_some_and(|c| c.dhash.is_some()) { "Change" } else { "Set" }}</button>
                            {move || cfg().is_some_and(|c| c.dhash.is_some()).then(|| view! {
                                <button type="button" class="btn sm" on:click=|_| lock::with_pin("Remove duress PIN", "The duress PIN will stop working.", "Remove", || {
                                    if let Some(mut c) = lock::config() { (c.dsalt, c.dhash) = (None, None); lock::store(&c); }
                                })>"Remove"</button>
                            })}
                        </div>
                    </div>
                    <div class="list-item"><span>"Remove PIN"</span>
                        <button type="button" class="btn sm danger" on:click=|_| lock::with_pin("Remove the PIN?", "This device will no longer lock itself.", "Remove", lock::remove)>"Remove"</button>
                    </div>
                }
            })}
        }
    }
}

#[component]
fn Business() -> impl IntoView {
    let b = app().business.get_untracked();
    let t = |s: String| RwSignal::new(s);
    let (name, address, phone, footer) = (t(b.name), t(b.address), t(b.phone), t(b.receipt_footer));
    let (currency, locale, zone) = (t(b.currency), t(b.locale), t(b.timezone));
    let (tax, service, hotel) = (t(b.tax_rate.to_string()), t(b.service_rate.to_string()), RwSignal::new(b.hotel_enabled));
    let (err, busy) = (t(String::new()), RwSignal::new(false));
    let save = move || async move {
        let v = |s: RwSignal<String>| s.get_untracked().trim().to_string();
        let (cur, loc, tz) = (v(currency).to_uppercase(), Some(v(locale)).filter(|l| !l.is_empty()).unwrap_or("en-US".into()), v(zone));
        if tz.is_empty() || cur.len() != 3 || !js::valid_format(&tz, &loc, &cur) {
            return err.set("Check the time zone (like Asia/Jakarta), locale (like id-ID) and 3-letter currency.".into());
        }
        let row = json!({
            "name": v(name), "address": v(address), "phone": v(phone), "receipt_footer": v(footer), "currency": cur, "locale": loc, "timezone": tz,
            "tax_rate": Dec::or_zero(&v(tax)), "service_rate": Dec::or_zero(&v(service)), "hotel_enabled": hotel.get_untracked(),
        });
        match api::update(Query::on("business").eq("id", "1"), row).await {
            Ok(()) => {
                let _ = api::load_catalog().await;
                if app().screen.get_untracked() == Screen::Till {
                    ui::toast("Saved");
                }
            }
            Err(e) => err.set(e.to_string()),
        }
    };
    let pct = |s: RwSignal<String>| view! { <input type="number" min="0" max="100" step="any" inputmode="decimal" required bind:value=s/> };
    view! {
        <form class="card mt" on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(busy, save()) }>
            <h3>"Business"</h3>
            {field("Business name", "", view! { <input required maxlength="60" bind:value=name/> })}
            <div class="grid2">
                {field("Address", "", view! { <input maxlength="200" bind:value=address/> })}
                {field("Phone", "", view! { <input maxlength="40" bind:value=phone/> })}
            </div>
            {field("Receipt footer", "", view! { <input maxlength="160" bind:value=footer/> })}
            <div class="grid2">
                {field("Currency (ISO)", "", view! { <input required maxlength="3" autocapitalize="characters" bind:value=currency/> })}
                {field("Locale", "", view! { <input maxlength="20" bind:value=locale/> })}
            </div>
            {field("Time zone", "", view! { <input required maxlength="40" bind:value=zone/> })}
            <div class="grid2">{field("Tax %", "", pct(tax))}{field("Service charge %", "", pct(service))}</div>
            <label class="row gap check"><input type="checkbox" bind:checked=hotel/><span>"Hotel features (rooms, bookings, room charges)"</span></label>
            {problem(err)}
            <button class="btn primary" class:busy=busy prop:disabled=busy>"Save business settings"</button>
        </form>
    }
}
