//! Talks to Supabase: sign-in, tables, database functions and photo storage.

use crate::state::{App, app, put};
use crate::{db, js};
use futures::FutureExt;
use futures::future::{LocalBoxFuture, Shared};
use leptos::prelude::*;
use omnitill_core::error::Error;
use omnitill_core::model::*;
use omnitill_core::rest::{self, Query};
use omnitill_core::session::Session;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use std::cell::RefCell;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;

pub type Res<T> = Result<T, Error>;

const SESSION: &str = "ot-auth";
/// A weak signal can keep a request hanging for minutes. Give up and call it offline.
const TIMEOUT_MS: u32 = 15_000;
const UPLOAD_TIMEOUT_MS: u32 = 60_000;
const BUCKET: &str = "images";

enum Body {
    None,
    Json(Value),
    Photo(web_sys::Blob),
}

async fn send(method: &str, path: &str, token: Option<&str>, prefer: &str, body: Body) -> Res<String> {
    let a = app();
    let (url, key) = a.conn.with_untracked(|c| (format!("{}{path}", c.url), c.key.clone()));
    let ms = if matches!(body, Body::Photo(_)) { UPLOAD_TIMEOUT_MS } else { TIMEOUT_MS };
    let go = async {
        let stop = web_sys::AbortController::new()?;
        let timer = gloo_timers::callback::Timeout::new(ms, {
            let stop = stop.clone();
            move || stop.abort()
        });
        let h = web_sys::Headers::new()?;
        h.set("apikey", &key)?;
        if let Some(t) = token {
            h.set("authorization", &format!("Bearer {t}"))?;
        }
        if !prefer.is_empty() {
            h.set("prefer", prefer)?;
        }
        let init = web_sys::RequestInit::new();
        init.set_method(method);
        init.set_signal(Some(&stop.signal()));
        match &body {
            Body::None => {}
            Body::Json(v) => {
                h.set("content-type", "application/json")?;
                init.set_body(&v.to_string().into());
            }
            Body::Photo(b) => {
                h.set("content-type", &b.type_())?;
                h.set("cache-control", "max-age=31536000")?;
                init.set_body(b);
            }
        }
        init.set_headers(&h);
        let res: web_sys::Response = JsFuture::from(js::win().fetch_with_str_and_init(&url, &init)).await?.dyn_into()?;
        let text = JsFuture::from(res.text()?).await?.as_string().unwrap_or_default();
        drop(timer);
        Ok::<_, JsValue>((res.status(), text))
    };
    let out = match go.await {
        Ok((200..=299, text)) => Ok(text),
        Ok((status, text)) => Err(Error::from_response(status, &text)),
        Err(_) => Err(Error::Offline("no answer".into())),
    };
    put(a.online, !matches!(out, Err(Error::Offline(_))));
    out
}

// ---- sign-in -------------------------------------------------------------------

fn stored() -> Option<Session> {
    serde_json::from_str(&js::load(SESSION)?).ok()
}

/// The sign-in kept on this device, if there is one.
pub fn restore() -> bool {
    let s = stored().filter(|s| app().conn.with_untracked(|c| c.issued(&s.access_token)));
    let found = s.is_some();
    app().session.set(s);
    found
}

fn adopt(s: Session) -> Session {
    js::save(SESSION, &serde_json::to_string(&s).unwrap_or_default());
    app().session.set(Some(s.clone()));
    s
}

fn read_session(body: &str) -> Option<Session> {
    Session::from_answer(body, js::now() / 1000.0)
}

pub async fn sign_in(email: &str, password: &str) -> Res<()> {
    let body = json!({ "email": email.trim(), "password": password });
    let text = send("POST", "/auth/v1/token?grant_type=password", None, "", Body::Json(body)).await?;
    read_session(&text).map(adopt).map(|_| ()).ok_or_else(|| Error::refused("The server sent an answer the app does not understand."))
}

/// False when the email has to be confirmed first.
pub async fn sign_up(email: &str, password: &str, name: &str) -> Res<bool> {
    let body = json!({ "email": email.trim(), "password": password, "data": { "full_name": name.trim() } });
    let text = send("POST", "/auth/v1/signup", None, "", Body::Json(body)).await?;
    Ok(read_session(&text).map(adopt).is_some())
}

/// Signs this device out. Works offline: the sign-in is removed here whatever the server says.
pub async fn sign_out() {
    let token = app().session.with_untracked(|s| s.as_ref().map(|s| s.access_token.clone()));
    js::forget(SESSION);
    app().session.set(None);
    if let Some(t) = token {
        let _ = send("POST", "/auth/v1/logout?scope=local", Some(&t), "", Body::None).await;
    }
}

type Renewal = Shared<LocalBoxFuture<'static, Res<String>>>;
thread_local!(static RENEWAL: RefCell<Option<Renewal>> = const { RefCell::new(None) });

async fn renew_now(old: Session) -> Res<String> {
    // Another tab may have renewed it already; a renewal code works only once.
    let newer = || stored().filter(|s| s.refresh_token != old.refresh_token && s.user.id == old.user.id);
    if let Some(s) = newer().filter(|s| !s.needs_refresh(js::now() / 1000.0)) {
        return Ok(adopt(s).access_token);
    }
    let body = json!({ "refresh_token": old.refresh_token });
    let answer = send("POST", "/auth/v1/token?grant_type=refresh_token", None, "", Body::Json(body)).await;
    // Signed out while the answer was on its way: do not bring the sign-in back.
    if app().session.with_untracked(|s| s.as_ref().is_none_or(|s| s.user.id != old.user.id)) {
        return Err(Error::SignedOut);
    }
    match answer {
        Ok(text) => read_session(&text).map(|s| adopt(s).access_token).ok_or_else(|| Error::Offline("unreadable answer".into())),
        Err(e) if e.is_offline() => Err(e),
        Err(_) => newer().map(|s| adopt(s).access_token).ok_or(Error::SignedOut),
    }
}

/// One renewal at a time, however many requests are waiting for it.
async fn renew(old: Session) -> Res<String> {
    let uid = old.user.id.clone();
    let job = async {
        let out = renew_now(old).await;
        RENEWAL.set(None);
        out
    };
    let out = RENEWAL.with_borrow_mut(|r| r.get_or_insert_with(|| job.boxed_local().shared()).clone()).await;
    if out == Err(Error::SignedOut) && app().session.with_untracked(|s| s.as_ref().is_some_and(|s| s.user.id == uid)) {
        js::forget(SESSION);
        crate::auth::signed_out("You were signed out. Sign in again.");
    }
    out
}

/// A sign-in token that is good for at least another minute.
pub async fn token() -> Res<String> {
    let s = app().session.get_untracked().ok_or(Error::SignedOut)?;
    if s.needs_refresh(js::now() / 1000.0) { renew(s).await } else { Ok(s.access_token) }
}

async fn authed(method: &str, path: &str, prefer: &str, body: Body) -> Res<String> {
    let again = match &body {
        Body::None => Body::None,
        Body::Json(v) => Body::Json(v.clone()),
        Body::Photo(b) => Body::Photo(b.clone()),
    };
    match send(method, path, Some(&token().await?), prefer, body).await {
        Err(Error::SignedOut) => {
            let s = app().session.get_untracked().ok_or(Error::SignedOut)?;
            let t = renew(s).await?;
            send(method, path, Some(&t), prefer, again).await
        }
        other => other,
    }
}

fn read<T: DeserializeOwned>(text: &str) -> Res<T> {
    serde_json::from_str(text).map_err(|e| Error::refused(format!("The server sent something unexpected ({e}).")))
}

// ---- tables and functions ------------------------------------------------------------

pub async fn rows<T: DeserializeOwned>(q: Query) -> Res<Vec<T>> {
    read(&authed("GET", q.path(), "", Body::None).await?)
}
pub async fn first<T: DeserializeOwned>(q: Query) -> Res<Option<T>> {
    Ok(rows::<T>(q.page(1, 0)).await?.into_iter().next())
}
/// Every matching row. The server sends at most 1000 at a time, so this asks page by page.
pub async fn all_rows<T: DeserializeOwned>(q: Query) -> Res<Vec<T>> {
    const PAGE: usize = 500;
    let mut out = vec![];
    loop {
        let page: Vec<T> = rows(q.clone().page(PAGE, out.len())).await?;
        let last = page.len() < PAGE;
        out.extend(page);
        if last {
            return Ok(out);
        }
    }
}

/// Security rules hide rows instead of raising an error, so "nothing changed" means "not allowed".
fn must_touch(text: &str) -> Res<()> {
    match read::<Vec<Value>>(text)?.is_empty() {
        true => Err(Error::refused("Nothing was changed. Your role may not allow this.")),
        false => Ok(()),
    }
}
const ECHO: &str = "return=representation";

pub async fn update(q: Query, v: Value) -> Res<()> {
    must_touch(&authed("PATCH", q.select("id").path(), ECHO, Body::Json(v)).await?)
}
pub async fn insert(table: &str, v: Value) -> Res<String> {
    let text = authed("POST", Query::on(table).select("id").path(), ECHO, Body::Json(v)).await?;
    Ok(read::<Vec<Value>>(&text)?.first().and_then(|r| r["id"].as_str()).unwrap_or_default().into())
}
pub async fn upsert(table: &str, v: Value) -> Res<()> {
    authed("POST", Query::on(table).path(), "resolution=merge-duplicates,return=minimal", Body::Json(v)).await.map(|_| ())
}
pub async fn delete(q: Query) -> Res<()> {
    authed("DELETE", q.path(), "return=minimal", Body::None).await.map(|_| ())
}
pub async fn rpc<T: DeserializeOwned>(name: &str, args: Value) -> Res<T> {
    let text = authed("POST", &format!("/rest/v1/rpc/{name}"), "", Body::Json(args)).await?;
    read(if text.is_empty() { "null" } else { &text })
}

// ---- photos ------------------------------------------------------------------------------

pub async fn upload(folder: &str, id: &str, photo: web_sys::Blob) -> Res<String> {
    let ext = if photo.type_() == "image/webp" { "webp" } else { "jpg" };
    let path = format!("{folder}/{id}-{}.{ext}", js::now() as u64);
    authed("POST", &format!("/storage/v1/object/{BUCKET}/{path}"), "", Body::Photo(photo)).await.map_err(|e| match e {
        Error::Refused { message, .. } if message.contains("row-level security") => Error::refused("Only a manager can change photos."),
        e => e,
    })?;
    Ok(format!("{}/storage/v1/object/public/{BUCKET}/{path}", app().conn.with_untracked(|c| c.url.clone())))
}

/// Deletes an old photo. If that fails, a small unused file stays behind and nothing else happens.
pub async fn remove_photo(url: &str) {
    if let Some((_, path)) = url.split_once(&format!("/storage/v1/object/public/{BUCKET}/")) {
        let _ = authed("DELETE", &format!("/storage/v1/object/{BUCKET}"), "", Body::Json(json!({ "prefixes": [rest::decode(path)] }))).await;
    }
}

// ---- the copy of the menu and rooms ----------------------------------------------------------

fn cache_key(a: &App, name: &str) -> String {
    format!("catalog:{}:{name}", a.uid())
}

pub async fn load_profile() -> Res<Option<Profile>> {
    let a = app();
    let key = cache_key(&a, "profile");
    let p = match first::<Profile>(Query::on("profiles").select("*").eq("id", &a.uid())).await {
        Ok(p) => {
            if let Some(p) = &p {
                db::put(&key, p).await;
            }
            p
        }
        Err(e) if e.is_offline() => Some(db::get(&key).await.ok_or(e)?),
        Err(e) => return Err(e),
    };
    if a.session.with_untracked(Option::is_some) {
        put(a.profile, p.clone());
    }
    Ok(p)
}

fn bookings_query() -> Query {
    Query::on("bookings").select("*,rooms(number)").any_of("status", &["reserved", "checked_in"]).order("check_in,id")
}

fn show(a: &App, c: Catalog) {
    if let Some(b) = c.business {
        put(a.business, b);
    }
    put(a.categories, c.categories);
    put(a.products, c.products);
    put(a.rooms, c.rooms);
    put(a.bookings, c.bookings);
    tidy_cart(a);
}

fn tidy_cart(a: &App) {
    let mut cart = a.cart.get_untracked();
    let gone = a.products.with_untracked(|p| a.bookings.with_untracked(|b| cart.tidy(p, b)));
    put(a.cart, cart);
    if gone > 0 {
        crate::ui::toast("An item in the order is no longer on the menu and was taken out.");
    }
}

/// Fetches everything this person may see. Without a connection it uses the copy on the device.
pub async fn load_catalog() -> Res<()> {
    let a = app();
    let key = cache_key(&a, "catalog");
    let fetched = futures::try_join!(
        first::<Business>(Query::on("business").select("*").eq("id", "1")),
        all_rows::<Category>(Query::on("categories").select("*").order("sort,id")),
        all_rows::<Product>(Query::on("products").select("*").order("sort,name,id")),
        all_rows::<Room>(Query::on("rooms").select("*").order("number,id")),
        all_rows::<Booking>(bookings_query()),
    );
    let catalog = match fetched {
        Ok((business, categories, products, rooms, bookings)) => {
            let c = Catalog { business, categories, products, rooms, bookings };
            db::put(&key, &c).await;
            a.last_sync.set(js::now());
            c
        }
        Err(e) if e.is_offline() => match db::get(&key).await {
            Some(c) => c,
            None => return Err(e),
        },
        Err(e) => return Err(e),
    };
    if a.session.with_untracked(Option::is_some) {
        show(&a, catalog);
    }
    let _ = load_shift().await;
    Ok(())
}

pub async fn load_shift() -> Res<()> {
    let a = app();
    let key = cache_key(&a, "shift");
    let s = match first::<Shift>(Query::on("shifts").select("*").eq("user_id", &a.uid()).is_null("closed_at")).await {
        Ok(s) => {
            db::put(&key, &s).await;
            s
        }
        Err(e) if e.is_offline() => db::get::<Option<Shift>>(&key).await.flatten(),
        Err(e) => return Err(e),
    };
    put(a.shift, s);
    Ok(())
}

pub async fn load_ingredients() -> Res<()> {
    put(app().ingredients, all_rows(Query::on("ingredients").select("*").order("name,id")).await?);
    Ok(())
}
pub async fn load_bookings() -> Res<()> {
    put(app().bookings, all_rows(bookings_query()).await?);
    tidy_cart(&app());
    Ok(())
}
pub async fn load_rooms() -> Res<()> {
    put(app().rooms, all_rows(Query::on("rooms").select("*").order("number,id")).await?);
    Ok(())
}
