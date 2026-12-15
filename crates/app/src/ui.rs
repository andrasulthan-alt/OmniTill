//! Pieces shared by every screen: icons, dialogs, messages, form fields.

use crate::js;
use crate::state::app;
use leptos::prelude::*;
use leptos::{ev, html, task::spawn_local};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::future::Future;
use std::sync::Arc;
use wasm_bindgen::JsCast;

// ---- icons: thin lines, round ends, no emoji anywhere ----------------------------------

pub fn icon(name: &str, size: u32) -> impl IntoView + use<> {
    let d = match name {
        "sale" => "M5 7h14l-1.2 9.2a2 2 0 0 1-2 1.8H8.2a2 2 0 0 1-2-1.8L5 7Zm0 0L4.4 4H2M9 21a.9.9 0 1 0 0-.01M16 21a.9.9 0 1 0 0-.01",
        "bed" => "M3 18V6M3 14h18v4M21 14v-2a3 3 0 0 0-3-3h-7v5M7.5 11.5a1.5 1.5 0 1 0 0-.01",
        "menu" => "M4 6h16M4 12h16M4 18h10",
        "chart" => "M4 20V4M4 20h16M8 16v-4M12 16V8M16 16v-6",
        "users" => "M9 11a3.5 3.5 0 1 0 0-7 3.5 3.5 0 0 0 0 7ZM2.5 20a6.5 6.5 0 0 1 13 0M16 4.5a3.5 3.5 0 0 1 0 6.5M18.5 14.2A6.5 6.5 0 0 1 21.5 20",
        "gear" => {
            "M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6ZM19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.9.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.9.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.9-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.9V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z"
        }
        "lock" => "M6 11h12v9H6v-9ZM8.5 11V8a3.5 3.5 0 0 1 7 0v3",
        "plus" => "M12 5v14M5 12h14",
        "minus" => "M5 12h14",
        "x" => "M6 6l12 12M18 6 6 18",
        "check" => "M5 12.5 10 17.5 19 7",
        "print" => "M7 9V4h10v5M7 17H5a1 1 0 0 1-1-1v-5a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v5a1 1 0 0 1-1 1h-2M7 14h10v6H7v-6Z",
        "arrow" => "M5 12h14M13 6l6 6-6 6",
        "back" => "M19 12H5M11 6l-6 6 6 6",
        "trash" => "M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13",
        "receipt" => "M6 3h12v18l-3-2-3 2-3-2-3 2V3ZM9 8h6M9 12h6",
        "refresh" => "M20 11a8 8 0 0 0-14.5-4M4 4v4h4M4 13a8 8 0 0 0 14.5 4M20 20v-4h-4",
        "logout" => "M10 4H5v16h5M15 8l4 4-4 4M19 12H9",
        "edit" => "M4 20h4L19 9l-4-4L4 16v4ZM13 7l4 4",
        "list" => "M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01",
        _ => "M3.5 7.5 12 3l8.5 4.5v9L12 21l-8.5-4.5v-9ZM3.5 7.5 12 12l8.5-4.5M12 12v9",
    };
    view! {
        <svg class="ico" viewBox="0 0 24 24" width=size height=size fill="none" stroke="currentColor" stroke-width="1.5"
            stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
            <path d=d></path>
        </svg>
    }
}

#[component]
pub fn Logo() -> impl IntoView {
    let (a, b) = crate::config::LOGO;
    view! { <span class="brand">{a}<i>{b}</i></span> }
}

// ---- short messages --------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct Toast {
    id: u32,
    text: String,
    bad: bool,
}

fn next_id() -> u32 {
    thread_local!(static N: Cell<u32> = const { Cell::new(0) });
    N.set(N.get() + 1);
    N.get()
}

fn push(text: String, bad: bool) {
    let t = Toast { id: next_id(), text, bad };
    let (id, list) = (t.id, app().toasts);
    list.update(|l| {
        l.retain(|x| x.text != t.text);
        l.push(t);
    });
    spawn_local(async move {
        js::sleep(if bad { 6000 } else { 3200 }).await;
        list.update(|l| l.retain(|x| x.id != id));
    });
}
pub fn toast(text: impl Into<String>) {
    push(text.into(), false);
}
pub fn error(text: impl std::fmt::Display) {
    push(text.to_string(), true);
}

#[component]
pub fn Toasts() -> impl IntoView {
    view! {
        <div id="toasts" aria-live="polite">
            <For each=move || app().toasts.get() key=|t| t.id let:t>
                <div class="toast" class:error=t.bad role=if t.bad { "alert" } else { "status" }>{t.text}</div>
            </For>
        </div>
    }
}

// ---- dialogs ------------------------------------------------------------------------------------

type BodyFn = Arc<dyn Fn(Dialog) -> AnyView + Send + Sync>;

#[derive(Clone)]
pub struct Modal {
    title: String,
    wide: bool,
    dialog: Dialog,
    body: BodyFn,
}

/// A handle to an open dialog. While `busy` it cannot be closed by accident.
#[derive(Clone, Copy)]
pub struct Dialog {
    id: u32,
    pub busy: RwSignal<bool>,
}

thread_local! {
    /// What had the focus before each dialog opened.
    static CAME_FROM: RefCell<HashMap<u32, web_sys::HtmlElement>> = RefCell::default();
    /// Owns the dialogs' signals. Without it, a dialog opened from a button in another dialog
    /// would lose its signal the moment that first dialog closes.
    static OWNER: Owner = Owner::new();
}

impl Dialog {
    pub fn close(self) {
        app().modals.update(|m| m.retain(|x| x.dialog.id != self.id));
        if let Some(el) = CAME_FROM.with_borrow_mut(|m| m.remove(&self.id)) {
            // Wait until the page behind can take the focus again.
            js::soon("focus", 0, move || drop(el.focus()));
        }
    }
}

pub fn open(title: impl Into<String>, body: impl Fn(Dialog) -> AnyView + Send + Sync + 'static) {
    show(title.into(), false, body);
}
pub fn open_wide(title: impl Into<String>, body: impl Fn(Dialog) -> AnyView + Send + Sync + 'static) {
    show(title.into(), true, body);
}
fn show(title: String, wide: bool, body: impl Fn(Dialog) -> AnyView + Send + Sync + 'static) {
    let dialog = Dialog { id: next_id(), busy: OWNER.with(|o| o.with(|| RwSignal::new(false))) };
    if let Some(el) = js::doc().active_element().and_then(|e| e.dyn_into().ok()) {
        CAME_FROM.with_borrow_mut(|m| m.insert(dialog.id, el));
    }
    app().modals.update(|m| m.push(Modal { title, wide, dialog, body: Arc::new(body) }));
}

/// Closes the dialog on top. Returns false when there is none.
pub fn close_top() -> bool {
    let Some(d) = app().modals.with_untracked(|m| m.last().map(|m| m.dialog)) else { return false };
    if !d.busy.get_untracked() {
        d.close();
    }
    true
}

#[component]
pub fn Modals() -> impl IntoView {
    view! {
        <For each=move || app().modals.get() key=|m| m.dialog.id let:m>
            <ModalView m/>
        </For>
    }
}

#[component]
fn ModalView(m: Modal) -> impl IntoView {
    let (d, label) = (m.dialog, m.title.clone());
    let close = move || {
        if !d.busy.get_untracked() {
            d.close();
        }
    };
    let (back, boxed) = (NodeRef::<html::Div>::new(), NodeRef::<html::Div>::new());
    Effect::new(move |_| {
        let Some(el) = boxed.get() else { return };
        let first = if js::touch() {
            None
        } else {
            el.query_selector(".modal-body input:not([disabled]),.modal-body select,.modal-body textarea,.modal-body button.primary").ok().flatten()
        };
        let _ = first.and_then(|f| f.dyn_into::<web_sys::HtmlElement>().ok()).unwrap_or_else(|| el.unchecked_into()).focus();
    });
    let covered = move || app().modals.with(|l| l.last().is_some_and(|t| t.dialog.id != d.id));
    view! {
        <div class="backdrop" node_ref=back prop:inert=covered
            on:mousedown=move |e| if e.target().is_some() && e.target().as_ref() == back.get_untracked().as_deref().map(|b| b.as_ref()) { close() }>
            <div class="modal" class:wide=m.wide role="dialog" aria-modal="true" aria-label=label tabindex="-1" node_ref=boxed>
                <header>
                    <h2>{m.title}</h2>
                    <button type="button" class="icon-btn" aria-label="Close" on:click=move |_| close()>{icon("x", 20)}</button>
                </header>
                <div class="modal-body">{(m.body)(d)}</div>
            </div>
        </div>
    }
}

/// Runs `job` unless one is already running, so a double tap does nothing the second time.
pub fn run(busy: RwSignal<bool>, job: impl Future<Output = ()> + 'static) {
    if busy.get_untracked() {
        return;
    }
    busy.set(true);
    spawn_local(async move {
        job.await;
        busy.set(false);
    });
}

/// Asks before doing something that cannot be undone.
pub fn confirm(title: &str, text: impl Into<String>, ok: &'static str, then: impl Fn() + Send + Sync + 'static) {
    let (text, then) = (text.into(), Arc::new(then));
    open(title, move |d| {
        let then = then.clone();
        view! {
            <p class="muted">{text.clone()}</p>
            <div class="row end gap">
                <button type="button" class="btn" on:click=move |_| d.close()>"Cancel"</button>
                <button type="button" class="btn danger" on:click=move |_| { d.close(); then() }>{ok}</button>
            </div>
        }
        .into_any()
    });
}

/// Asks for one line of text, for example why a sale is voided.
pub fn ask(title: &str, label: &'static str, ok: &'static str, then: impl Fn(String) + Send + Sync + 'static) {
    let then = Arc::new(then);
    open(title, move |d| {
        let text = RwSignal::new(String::new());
        let then = then.clone();
        view! {
            <form on:submit=move |e| {
                e.prevent_default();
                let t = text.get_untracked().trim().to_string();
                if !t.is_empty() {
                    d.close();
                    then(t);
                }
            }>
                {field(label, "", view! { <input type="text" required maxlength="200" bind:value=text/> })}
                <div class="row end gap">
                    <button type="button" class="btn" on:click=move |_| d.close()>"Cancel"</button>
                    <button class="btn primary">{ok}</button>
                </div>
            </form>
        }
        .into_any()
    });
}

// ---- forms ----------------------------------------------------------------------------------------

pub fn field(label: impl Into<String>, hint: &'static str, input: impl IntoView + 'static) -> impl IntoView {
    view! {
        <label class="field">
            <span>{label.into()}</span>
            {input.into_view()}
            {(!hint.is_empty()).then(|| view! { <small>{hint}</small> })}
        </label>
    }
}

/// The red line under a form.
pub fn problem(err: RwSignal<String>) -> impl IntoView {
    view! { <p class="form-err" role="alert">{move || err.get()}</p> }
}

/// Cancel and save at the bottom of a form dialog.
pub fn buttons(d: Dialog, save: &'static str) -> impl IntoView {
    view! {
        <button type="button" class="btn" on:click=move |_| if !d.busy.get_untracked() { d.close() }>"Cancel"</button>
        <button class="btn primary" class:busy=d.busy prop:disabled=d.busy>{save}</button>
    }
}

/// A row of choices of which one is on.
pub fn choices<T: Copy + PartialEq + Send + Sync + 'static>(
    label: &'static str,
    class: &'static str,
    options: Vec<(T, String)>,
    current: impl Fn() -> T + Copy + Send + Sync + 'static,
    pick: impl Fn(T) + Copy + 'static,
) -> impl IntoView {
    view! {
        <div class=class role="group" aria-label=label>
            {options.into_iter().map(|(v, l)| view! {
                <button type="button" aria-pressed=move || (current() == v).to_string() on:click=move |_| pick(v)>{l}</button>
            }).collect_view()}
        </div>
    }
}

pub fn empty(head: &'static str, text: impl Into<String>) -> impl IntoView {
    view! { <div class="empty"><div class="dot">{head}</div>{text.into()}</div> }
}

/// Table headings with their class: `r` sits on the right, `wide` is left out on a phone.
pub fn thead(cols: &'static [(&'static str, &'static str)]) -> impl IntoView {
    view! { <thead><tr>{cols.iter().map(|(c, class)| view! { <th class=*class>{*c}</th> }).collect_view()}</tr></thead> }
}

/// Something fetched from the server for one screen.
#[derive(Clone)]
pub enum Load<T> {
    Wait,
    Fail(omnitill_core::error::Error),
    Ready(T),
}

/// Fetches for a screen and ignores answers that arrive after a newer question was asked.
pub struct Loader<T: Send + Sync + 'static> {
    pub data: RwSignal<Load<T>>,
    turn: RwSignal<u32>,
}
impl<T: Send + Sync + 'static> Clone for Loader<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T: Send + Sync + 'static> Copy for Loader<T> {}

impl<T: Clone + Send + Sync + 'static> Loader<T> {
    pub fn new() -> Self {
        Loader { data: RwSignal::new(Load::Wait), turn: RwSignal::new(0) }
    }
    /// `quiet` keeps the old rows on screen while the new ones are on their way.
    pub fn fetch(self, quiet: bool, job: impl Future<Output = crate::api::Res<T>> + 'static) {
        let Some(turn) = self.turn.try_update_untracked(|t| {
            *t += 1;
            *t
        }) else {
            return;
        };
        let keep = quiet && self.data.with_untracked(|d| matches!(d, Load::Ready(_)));
        if !keep {
            self.data.set(Load::Wait);
        }
        spawn_local(async move {
            let out = job.await;
            if self.turn.try_get_untracked() != Some(turn) {
                return;
            }
            match out {
                Ok(v) => self.data.set(Load::Ready(v)),
                Err(_) if keep => {}
                Err(e) => self.data.set(Load::Fail(e)),
            }
        });
    }
    /// Shows the rows, or why they are missing.
    pub fn show<V: IntoView + 'static>(self, what: &'static str, f: impl Fn(T) -> V + Copy + Send + Sync + 'static) -> impl IntoView {
        move || match self.data.get() {
            Load::Wait => view! { <p class="mono">"Loading"</p> }.into_any(),
            Load::Fail(e) if e.is_offline() => empty("Offline", format!("{what} needs a connection. Try again when you are online.")).into_any(),
            Load::Fail(e) => empty("Error", e.to_string()).into_any(),
            Load::Ready(v) => f(v).into_any(),
        }
    }
}

/// Escape closes the dialog on top.
pub fn listen_for_escape() {
    window_event_listener(ev::keydown, |e| {
        if e.key() == "Escape" && !app().locked.get_untracked() {
            close_top();
        }
    });
}
