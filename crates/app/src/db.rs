//! What the device remembers (IndexedDB): a copy of the menu for selling offline, and the sales
//! that still have to be sent. Names and layout are those of version 1, so nothing is lost on update.

use futures::channel::oneshot;
use js_sys::JSON;
use omnitill_core::queue::Waiting;
use serde::{Serialize, de::DeserializeOwned};
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use web_sys::{IdbDatabase, IdbObjectStore, IdbRequest, IdbTransactionMode as Mode};

const NAME: &str = "omnitill";
const KV: &str = "kv";
const OUTBOX: &str = "outbox";

type Res<T> = Result<T, JsValue>;

thread_local!(static DB: RefCell<Option<IdbDatabase>> = const { RefCell::new(None) });

/// Two callbacks of which exactly one will be called.
struct Either {
    good: Closure<dyn FnMut()>,
    bad: Closure<dyn FnMut()>,
    done: oneshot::Receiver<bool>,
}

fn either() -> Either {
    let (tx, done) = oneshot::channel();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let end = |ok: bool| {
        let tx = tx.clone();
        Closure::<dyn FnMut()>::new(move || {
            if let Some(tx) = tx.borrow_mut().take() {
                let _ = tx.send(ok);
            }
        })
    };
    Either { good: end(true), bad: end(false), done }
}

async fn finish(req: &IdbRequest) -> Res<JsValue> {
    let e = either();
    req.set_onsuccess(Some(e.good.as_ref().unchecked_ref()));
    req.set_onerror(Some(e.bad.as_ref().unchecked_ref()));
    let ok = e.done.await.unwrap_or(false);
    req.set_onsuccess(None);
    req.set_onerror(None);
    if ok { req.result() } else { Err("the device storage failed".into()) }
}

async fn open() -> Res<IdbDatabase> {
    if let Some(db) = DB.with_borrow(Clone::clone) {
        return Ok(db);
    }
    let factory = crate::js::win().indexed_db()?.ok_or("no device storage")?;
    let req = factory.open_with_u32(NAME, 1)?;
    let upgrade = {
        let req = req.clone();
        Closure::<dyn FnMut()>::new(move || {
            let Ok(db) = req.result().and_then(|r| r.dyn_into::<IdbDatabase>()) else { return };
            let names = db.object_store_names();
            if !names.contains(KV) {
                let _ = db.create_object_store(KV);
            }
            if !names.contains(OUTBOX) {
                let opts = web_sys::IdbObjectStoreParameters::new();
                opts.set_key_path(&"id".into());
                let _ = db.create_object_store_with_optional_parameters(OUTBOX, &opts);
            }
        })
    };
    req.set_onupgradeneeded(Some(upgrade.as_ref().unchecked_ref()));
    let db: IdbDatabase = finish(&req).await?.dyn_into()?;
    req.set_onupgradeneeded(None);
    // The browser may close the connection by itself; open a new one next time.
    let closed = Closure::<dyn FnMut()>::new(|| DB.set(None));
    db.set_onclose(Some(closed.as_ref().unchecked_ref()));
    closed.forget();
    DB.set(Some(db.clone()));
    Ok(db)
}

async fn read(store: &str, f: impl FnOnce(&IdbObjectStore) -> Res<IdbRequest>) -> Res<JsValue> {
    let req = f(&open().await?.transaction_with_str(store)?.object_store(store)?)?;
    finish(&req).await
}

/// Waits until the whole change is safely on disk, not just accepted.
async fn write(store: &str, f: impl FnOnce(&IdbObjectStore) -> Res<IdbRequest>) -> Res<()> {
    let tx = open().await?.transaction_with_str_and_mode(store, Mode::Readwrite)?;
    let e = either();
    tx.set_oncomplete(Some(e.good.as_ref().unchecked_ref()));
    tx.set_onerror(Some(e.bad.as_ref().unchecked_ref()));
    tx.set_onabort(Some(e.bad.as_ref().unchecked_ref()));
    f(&tx.object_store(store)?)?;
    let ok = e.done.await.unwrap_or(false);
    tx.set_oncomplete(None);
    tx.set_onerror(None);
    tx.set_onabort(None);
    if ok { Ok(()) } else { Err("the device storage is full or blocked".into()) }
}

fn to_js(v: &impl Serialize) -> Res<JsValue> {
    JSON::parse(&serde_json::to_string(v).map_err(|e| JsValue::from(e.to_string()))?)
}
fn from_js<T: DeserializeOwned>(v: &JsValue) -> Option<T> {
    serde_json::from_str(&JSON::stringify(v).ok()?.as_string()?).ok()
}

pub async fn get<T: DeserializeOwned>(key: &str) -> Option<T> {
    from_js(&read(KV, |s| s.get(&key.into())).await.ok()?)
}
pub async fn put(key: &str, v: &impl Serialize) {
    if let Ok(v) = to_js(v) {
        let _ = write(KV, |s| s.put_with_key(&v, &key.into())).await;
    }
}
/// Clears the copied menu, rooms and bookings. Never touches sales that still have to be sent.
pub async fn clear_copies() {
    let _ = write(KV, IdbObjectStore::clear).await;
}

pub async fn sales() -> Vec<Waiting> {
    let Ok(v) = read(OUTBOX, IdbObjectStore::get_all).await else { return vec![] };
    // One at a time, so a single damaged row cannot hide the others.
    js_sys::Array::from(&v).iter().filter_map(|r| from_js(&r)).collect()
}
pub async fn put_sale(w: &Waiting) -> Res<()> {
    let v = to_js(w)?;
    write(OUTBOX, |s| s.put(&v)).await
}
pub async fn remove_sale(id: &str) -> Res<()> {
    write(OUTBOX, |s| s.delete(&id.into())).await
}
