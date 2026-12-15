//! The device PIN. It guards a signed-in till that is left alone; the account itself is guarded by
//! the password. The PIN never leaves this device and is not stored, only a salted hash of it.

use crate::state::app;
use crate::{js, ui};
use futures::channel::oneshot;
use leptos::prelude::*;
use leptos::{ev, task::spawn_local};
use omnitill_core::lock::{LockCfg, Outcome, same_hash, shuffled_digits, to_hex, valid_pin};
use omnitill_core::text::plural;
use std::cell::{Cell, RefCell};

const KEY: &str = "ot.lock";

thread_local! {
    static ANSWER: RefCell<Option<oneshot::Sender<bool>>> = const { RefCell::new(None) };
    static LAST_TOUCH: Cell<f64> = const { Cell::new(0.0) };
}

pub fn config() -> Option<LockCfg> {
    serde_json::from_str(&js::load(KEY)?).ok().filter(|c: &LockCfg| !c.hash.is_empty())
}
pub fn store(c: &LockCfg) -> bool {
    let ok = js::save(KEY, &serde_json::to_string(c).unwrap_or_default());
    app().pin_set.set(config().is_some());
    ok
}
pub fn remove() {
    js::forget(KEY);
    app().pin_set.set(false);
}

async fn hash(pin: &str) -> Option<(String, String)> {
    let salt = to_hex(&js::random::<16>());
    let h = js::pbkdf2(pin, &salt).await.ok()?;
    Some((salt, h))
}

async fn matches(pin: &str, salt: &str, hash: &str) -> bool {
    js::pbkdf2(pin, salt).await.is_ok_and(|h| same_hash(&h, hash))
}

/// Checks the PIN in a settings dialog. Does not count as a try on the lock screen.
pub async fn is_pin(pin: &str) -> bool {
    match config() {
        Some(c) => matches(pin, &c.salt, &c.hash).await,
        None => false,
    }
}

async fn attempt(pin: &str) -> Outcome {
    let Some(c) = config() else { return Outcome::Open };
    let now = js::now();
    let wait = c.wait_secs(now);
    if wait > 0 {
        return Outcome::Wrong { left: 0, wait_secs: wait };
    }
    let ok = matches(pin, &c.salt, &c.hash).await;
    let duress = match (&c.dsalt, &c.dhash) {
        (Some(s), Some(h)) if !ok => matches(pin, s, h).await,
        _ => false,
    };
    // Read it again: another tab may have counted a try meanwhile.
    let mut c = config().unwrap_or(c);
    let out = c.attempt(ok, duress, js::now());
    store(&c);
    out
}

/// Shows the lock screen. True when the right PIN was typed, false when this device must sign out.
pub async fn ask_pin() -> bool {
    let (tx, rx) = oneshot::channel();
    ANSWER.set(Some(tx));
    if let Some(el) = js::doc().active_element() {
        let _ = wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(el).map(|e| e.blur());
    }
    app().locked.set(true);
    let ok = rx.await.unwrap_or(false);
    app().locked.set(false);
    touched();
    ok
}

pub fn lock_now() {
    let a = app();
    if a.locked.get_untracked() || config().is_none() || a.profile.with_untracked(Option::is_none) {
        return;
    }
    spawn_local(async {
        if !ask_pin().await {
            crate::auth::panic().await;
        }
    });
}

// ---- locking when nobody is there ---------------------------------------------------------

fn touched() {
    LAST_TOUCH.set(js::now());
}

/// Compares clock times instead of running one long timer: phones pause timers while the screen is off.
fn check_idle() {
    if config().is_some_and(|c| c.idle_expired(LAST_TOUCH.get(), js::now())) {
        lock_now();
    }
}

pub fn watch() {
    touched();
    app().pin_set.set(config().is_some());
    let doc = js::doc();
    for event in ["pointerdown", "keydown", "wheel"] {
        js::listen(&doc, event, |_| {
            // The first touch after a long pause must not count as "someone was here all along".
            check_idle();
            touched();
        });
    }
    js::listen(&doc, "visibilitychange", |_| {
        if js::visible() {
            check_idle();
        }
    });
    gloo_timers::callback::Interval::new(5000, check_idle).forget();
}

// ---- the lock screen ---------------------------------------------------------------------------

#[component]
pub fn Lock() -> impl IntoView {
    move || app().locked.get().then(|| view! { <LockScreen/> })
}

#[component]
fn LockScreen() -> impl IntoView {
    let (pin, msg, busy) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(false));
    // Seconds until the next try.
    let wait = RwSignal::new(config().map_or(0, |c| c.wait_secs(js::now())));
    let digits = move || if config().is_none_or(|c| c.scramble) { shuffled_digits(js::random_u32) } else { vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 0] };
    let keys = RwSignal::new(digits());

    let tick = gloo_timers::callback::Interval::new(1000, move || {
        let left = config().map_or(0, |c| c.wait_secs(js::now()));
        crate::state::put(wait, left);
    });
    let tick = StoredValue::new_local(tick);
    on_cleanup(move || tick.dispose());

    let finish = |ok: bool| {
        if let Some(tx) = ANSWER.take() {
            let _ = tx.send(ok);
        }
    };
    let add = move |d: char| {
        if !busy.get_untracked() && pin.with_untracked(String::len) < 8 {
            pin.update(|p| p.push(d));
        }
    };
    let back = move || {
        pin.update(|p| {
            p.pop();
        })
    };
    let submit = move || {
        if pin.with_untracked(String::len) < 4 || busy.get_untracked() {
            return;
        }
        let typed = pin.get_untracked();
        ui::run(busy, async move {
            let out = attempt(&typed).await;
            pin.set(String::new());
            match out {
                Outcome::Open => finish(true),
                Outcome::Wipe => finish(false),
                Outcome::Wrong { left, wait_secs } => {
                    wait.set(wait_secs);
                    msg.set(if left > 0 { format!("Wrong PIN. {} before a delay.", plural(left.into(), "try", "tries")) } else { "Wrong PIN.".into() });
                    keys.set(digits());
                }
            }
        });
    };
    let on_key = window_event_listener(ev::keydown, move |e| {
        let k = e.key();
        match k.as_str() {
            "Backspace" => back(),
            "Enter" => {
                e.prevent_default();
                submit();
            }
            _ => {
                if let (1, Some(c)) = (k.len(), k.chars().next().filter(char::is_ascii_digit)) {
                    add(c);
                }
            }
        }
    });
    on_cleanup(move || on_key.remove());

    let key = move |d: u8| {
        let c = char::from(b'0' + d);
        view! { <button type="button" class="key" aria-label=c.to_string() on:click=move |_| add(c)>{c}</button> }
    };
    let name = app().name();
    view! {
        <div id="lock" role="dialog" aria-modal="true" aria-label="Locked">
            <div class="lock-card">
                <div class="lock-mark">{ui::icon("lock", 22)}</div>
                <h1 class="dot">"LOCKED"</h1>
                <p class="muted">{if name.is_empty() { "Enter PIN".into() } else { format!("Enter PIN, {name}") }}</p>
                <div class="pin-dots" aria-hidden="true">
                    {move || { let n = pin.with(String::len); (0..n.max(4)).map(|i| view! { <i class:on=i < n></i> }).collect_view() }}
                </div>
                <p class="lock-msg" role="status">
                    {move || if wait.get() > 0 { format!("{} Wait {} s.", msg.get(), wait.get()) } else { msg.get() }}
                </p>
                <div class="keypad">
                    {move || keys.with(|k| k[..9].iter().map(|d| key(*d)).collect_view())}
                    <button type="button" class="key ghost" aria-label="Delete" on:click=move |_| back()>{ui::icon("back", 20)}</button>
                    {move || key(keys.with(|k| k[9]))}
                    <button type="button" class="key go" aria-label="Unlock" class:busy=busy on:click=move |_| submit()>{ui::icon("check", 20)}</button>
                </div>
                <button type="button" class="link" on:click=move |_| finish(false)>"Forgot the PIN? Sign out"</button>
            </div>
        </div>
    }
}

// ---- dialogs ---------------------------------------------------------------------------------------

fn pin_input(id: &'static str, sig: RwSignal<String>, required: bool) -> impl IntoView {
    view! { <input id=id type="password" inputmode="numeric" autocomplete="off" pattern="[0-9]*" minlength="4" maxlength="8" placeholder="4 to 8 digits" required=required bind:value=sig/> }
}

/// Create or change the PIN. Changing asks for the current one first.
pub fn setup_dialog() {
    ui::open("Device PIN", move |d| {
        let had = config().is_some();
        let [old, a, b, du, err] = std::array::from_fn(|_| RwSignal::new(String::new()));
        let save = move || async move {
            let (a, du) = (a.get_untracked(), du.get_untracked());
            if !valid_pin(&a) {
                return err.set("PIN must be 4 to 8 digits.".into());
            }
            if a != b.get_untracked() {
                return err.set("The two PINs do not match.".into());
            }
            if !du.is_empty() && (!valid_pin(&du) || du == a) {
                return err.set("Duress PIN must be 4 to 8 digits and different from the PIN.".into());
            }
            if had && !is_pin(&old.get_untracked()).await {
                return err.set("The current PIN is not right.".into());
            }
            let before = config().unwrap_or(LockCfg { idle: 2, scramble: true, ..Default::default() });
            let Some((salt, hash_)) = hash(&a).await else { return err.set("This browser cannot protect a PIN here. Open the app over https.".into()) };
            let mut c = LockCfg { salt, hash: hash_, idle: before.idle, scramble: before.scramble, uid: Some(app().uid()), ..Default::default() };
            if du.is_empty() {
                // Leaving it empty keeps an earlier duress PIN, unless the new PIN is the same number.
                if let (Some(s), Some(h)) = (before.dsalt, before.dhash) {
                    if matches(&a, &s, &h).await {
                        return err.set("That is your duress PIN. Choose a different one.".into());
                    }
                    (c.dsalt, c.dhash) = (Some(s), Some(h));
                }
            } else if let Some((s, h)) = hash(&du).await {
                (c.dsalt, c.dhash) = (Some(s), Some(h));
            }
            if !store(&c) {
                return err.set("Storage is blocked in this browser.".into());
            }
            d.close();
            ui::toast("PIN saved");
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                {had.then(|| ui::field("Current PIN", "", pin_input("pin-old", old, true)))}
                {ui::field("New PIN", "", pin_input("pin-a", a, true))}
                {ui::field("Repeat PIN", "", pin_input("pin-b", b, true))}
                {ui::field("Duress PIN (optional)", "Typing this on the lock screen signs the device out and clears its cached data, with no warning shown. Use it if you are forced to unlock.", pin_input("pin-d", du, false))}
                {ui::problem(err)}
                <div class="row end gap">{ui::buttons(d, "Save PIN")}</div>
            </form>
        }
        .into_any()
    });
}

/// Asks for the current PIN, then does `then`. For switching protection off.
pub fn with_pin(title: &'static str, text: &'static str, ok: &'static str, then: fn()) {
    ui::open(title, move |d| {
        let (pin, err) = (RwSignal::new(String::new()), RwSignal::new(String::new()));
        let check = move || async move {
            if is_pin(&pin.get_untracked()).await {
                d.close();
                then();
            } else {
                err.set("The current PIN is not right.".into());
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); ui::run(d.busy, check()) }>
                <p class="muted">{text}</p>
                {ui::field("Current PIN", "", pin_input("pin-old", pin, true))}
                {ui::problem(err)}
                <div class="row end gap">{ui::buttons(d, ok)}</div>
            </form>
        }
        .into_any()
    });
}

pub fn duress_dialog() {
    ui::open("Duress PIN", move |d| {
        let (old, pin, err) = (RwSignal::new(String::new()), RwSignal::new(String::new()), RwSignal::new(String::new()));
        let save = move || async move {
            let p = pin.get_untracked();
            if !valid_pin(&p) {
                return err.set("Use 4 to 8 digits.".into());
            }
            if p == old.get_untracked() {
                return err.set("It must differ from your normal PIN.".into());
            }
            if !is_pin(&old.get_untracked()).await {
                return err.set("The current PIN is not right.".into());
            }
            if let (Some(mut c), Some((s, h))) = (config(), hash(&p).await) {
                (c.dsalt, c.dhash) = (Some(s), Some(h));
                store(&c);
                d.close();
                ui::toast("Duress PIN saved");
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); ui::run(d.busy, save()) }>
                <p class="muted">"If someone forces you to unlock the till, type this PIN instead. It signs the device out and clears its cached data, without any warning on screen."</p>
                {ui::field("Current PIN", "", pin_input("pin-old", old, true))}
                {ui::field("Duress PIN", "", pin_input("pin-d", pin, true))}
                {ui::problem(err)}
                <div class="row end gap">{ui::buttons(d, "Save")}</div>
            </form>
        }
        .into_any()
    });
}
