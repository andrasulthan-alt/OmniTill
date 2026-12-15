//! Keeps devices in step: sends waiting sales, listens for changes, and looks again now and then.

use crate::api::{self, Res};
use crate::state::{Screen, app};
use crate::{db, js, ui};
use futures::channel::mpsc;
use futures::future::{LocalBoxFuture, Shared, select};
use futures::{FutureExt, StreamExt, pin_mut};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::error::Error;
use omnitill_core::model::CheckoutResult;
use omnitill_core::queue::{self, Waiting};
use omnitill_core::realtime::{self, Event};
use omnitill_core::{date, text};
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use wasm_bindgen::prelude::*;
use web_sys::WebSocket;

thread_local! {
    static FLUSH: RefCell<Option<Shared<LocalBoxFuture<'static, ()>>>> = const { RefCell::new(None) };
    static ANSWERS: RefCell<HashMap<String, CheckoutResult>> = RefCell::default();
    static SOCKET: RefCell<Option<WebSocket>> = const { RefCell::new(None) };
    static TIMER: RefCell<Option<gloo_timers::callback::Interval>> = const { RefCell::new(None) };
    /// Goes up on every start and stop; a connection from an earlier sign-in sees that and ends.
    static ROUND: Cell<u32> = const { Cell::new(0) };
}

// ---- sales ------------------------------------------------------------------------------

pub async fn count() {
    let a = app();
    let c = queue::counts(&db::sales().await, &a.uid());
    if a.session.with_untracked(Option::is_some) {
        crate::state::put(a.waiting, c);
    }
}

async fn flush_now() {
    let a = app();
    for mut w in queue::to_send(db::sales().await, &a.uid()) {
        if !w.belongs_to(&a.uid()) {
            break; // someone else signed in meanwhile
        }
        match api::rpc::<CheckoutResult>("checkout", json!({ "p": w.payload })).await {
            Ok(r) => {
                ANSWERS.with_borrow_mut(|m| m.insert(w.id.clone(), r));
                let _ = db::remove_sale(&w.id).await;
                a.last_sync.set(js::now());
                a.sales_tick.update(|n| *n += 1);
            }
            // No answer, or signed out: keep it and try later.
            Err(Error::Offline(_) | Error::SignedOut) => break,
            // The server said no. Keep it where a person can see it; a paid sale is never thrown away.
            Err(e) => {
                w.rejected = Some(e.to_string());
                w.tries += 1;
                let _ = db::put_sale(&w).await;
                ui::error(format!("Sale {} could not be saved on the server: {e}", w.no));
            }
        }
    }
    count().await;
}

/// Sends what is waiting. Calls made while one is running share it.
pub async fn flush() {
    let job = async {
        flush_now().await;
        FLUSH.set(None);
    };
    FLUSH.with_borrow_mut(|f| f.get_or_insert_with(|| job.boxed_local().shared()).clone()).await;
}

pub enum Sent {
    Saved(CheckoutResult),
    /// On this device, will be sent later.
    Waiting,
    Refused(String),
}

/// Writes the sale to this device first, then tries to send it.
pub async fn sell(mut sale: Value) -> Result<(String, Sent), String> {
    let a = app();
    let created = js::now();
    let row_id = js::uuid();
    let no = text::receipt_no(&js::today(), js::random());
    sale["id"] = json!(row_id);
    sale["no"] = json!(no);
    sale["sold_at"] = json!(date::iso_utc(created as i64));
    sale["shift_id"] = json!(a.shift.with_untracked(|s| s.as_ref().map(|s| s.id.clone())));
    a.business.with_untracked(|b| {
        sale["tax_rate"] = json!(b.tax_rate);
        sale["service_rate"] = json!(b.service_rate);
    });
    let w = Waiting { id: row_id.clone(), no: no.clone(), created, payload: sale, user_id: Some(a.uid()), rejected: None, tries: 0 };
    db::put_sale(&w).await.map_err(|_| "This device could not store the sale. Free some space or leave private browsing, then try again.".to_string())?;
    count().await;

    // The customer is waiting. After a few seconds print the receipt anyway and keep sending in the background.
    let sending = async {
        flush().await;
        if a.online.get_untracked() && !ANSWERS.with_borrow(|m| m.contains_key(&row_id)) {
            flush().await; // the first one may have started before this sale was stored
        }
    };
    let patience = js::sleep(6000);
    pin_mut!(sending, patience);
    if let futures::future::Either::Right(_) = select(sending, patience).await {
        spawn_local(flush());
    }

    let answer = ANSWERS.with_borrow_mut(|m| m.remove(&row_id));
    let state = match answer {
        Some(r) => Sent::Saved(r),
        None => match db::sales().await.into_iter().find(|r| r.id == row_id).and_then(|r| r.rejected) {
            Some(why) => Sent::Refused(why),
            None => Sent::Waiting,
        },
    };
    Ok((no, state))
}

pub async fn retry(id: &str) {
    if let Some(mut w) = db::sales().await.into_iter().find(|w| w.id == id) {
        w.rejected = None;
        let _ = db::put_sale(&w).await;
        flush().await;
    }
}

// ---- staying up to date ---------------------------------------------------------------------

/// Reads everything again, including this person's role: access taken away by an admin ends here.
pub async fn refresh() -> Res<()> {
    let a = app();
    let p = api::load_profile().await?;
    if a.screen.get_untracked() == Screen::Till && !p.is_some_and(|p| p.may_enter()) {
        stop();
        a.modals.set(vec![]);
        a.screen.set(Screen::Pending);
        return Ok(());
    }
    api::load_catalog().await
}

fn active() -> bool {
    ROUND.get() % 2 == 1
}

pub fn start() {
    stop();
    ROUND.set(ROUND.get() + 1);
    let round = ROUND.get();
    spawn_local(listen(round));
    let t = gloo_timers::callback::Interval::new(30_000, || {
        if js::visible() {
            spawn_local(catch_up());
        }
    });
    TIMER.set(Some(t));
}

pub fn stop() {
    if active() {
        ROUND.set(ROUND.get() + 1);
    }
    TIMER.set(None);
    if let Some(ws) = SOCKET.take() {
        let _ = ws.close();
    }
}

/// Sends waiting sales, then looks for changes.
pub async fn catch_up() {
    if active() {
        flush().await;
        let _ = refresh().await;
    }
}

pub fn came_online() {
    spawn_local(catch_up());
}

fn changed(table: &str) {
    match table {
        "bookings" => js::soon("bookings", 400, || spawn_local(async { drop(api::load_bookings().await) })),
        "sales" => js::soon("sales", 800, || app().sales_tick.update(|n| *n += 1)),
        "ingredients" => js::soon("stock", 800, || app().stock_tick.update(|n| *n += 1)),
        _ => js::soon("catalog", 400, || spawn_local(async { drop(refresh().await) })),
    }
}

enum Wire {
    Open,
    Text(String),
    Closed,
}

async fn listen(round: u32) {
    let mut wait = 2;
    while ROUND.get() == round {
        let began = js::now();
        connection(round).await;
        // A connection that lasted was fine; start again with a short pause.
        wait = if js::now() - began > 60_000.0 { 2 } else { (wait * 2).min(60) };
        js::sleep(wait * 1000).await;
    }
}

async fn connection(round: u32) {
    let Ok(mut token) = api::token().await else { return };
    let url = app().conn.with_untracked(|c| format!("{}/realtime/v1/websocket?apikey={}&vsn=1.0.0", c.url.replacen("http", "ws", 1), c.key));
    let Ok(ws) = WebSocket::new(&url) else { return };
    let (tx, mut rx) = mpsc::unbounded();
    let sender = |make: fn(web_sys::Event) -> Option<Wire>| {
        let tx = tx.clone();
        Closure::<dyn FnMut(web_sys::Event)>::new(move |e| {
            if let Some(w) = make(e) {
                let _ = tx.unbounded_send(w);
            }
        })
    };
    let open = sender(|_| Some(Wire::Open));
    let close = sender(|_| Some(Wire::Closed));
    let text = sender(|e| e.dyn_into::<web_sys::MessageEvent>().ok()?.data().as_string().map(Wire::Text));
    ws.set_onopen(Some(open.as_ref().unchecked_ref()));
    ws.set_onclose(Some(close.as_ref().unchecked_ref()));
    ws.set_onmessage(Some(text.as_ref().unchecked_ref()));
    if ROUND.get() == round {
        SOCKET.set(Some(ws.clone()));
    }

    let (mut beat, mut last_beat) = (1, js::now());
    while ROUND.get() == round {
        let left = (25_000.0 - (js::now() - last_beat)).max(0.0) as u32;
        match select(rx.next(), js::sleep(left).boxed_local()).await {
            futures::future::Either::Left((Some(Wire::Open), _)) => {
                let _ = ws.send_with_str(&realtime::join(&token));
                // Changes may have been missed while there was no connection.
                changed("everything");
            }
            futures::future::Either::Left((Some(Wire::Text(t)), _)) => match realtime::read(&t) {
                Event::Changed(table) => changed(&table),
                Event::Closed => break,
                Event::Other => {}
            },
            futures::future::Either::Left(_) => break,
            futures::future::Either::Right(_) => {
                beat += 1;
                last_beat = js::now();
                let _ = ws.send_with_str(&realtime::heartbeat(beat));
                match api::token().await {
                    Ok(t) if t != token => {
                        beat += 1;
                        let _ = ws.send_with_str(&realtime::new_token(&t, beat));
                        token = t;
                    }
                    Ok(_) => {}
                    Err(_) => break,
                }
            }
        }
    }
    ws.set_onopen(None);
    ws.set_onclose(None);
    ws.set_onmessage(None);
    let _ = ws.close();
}
