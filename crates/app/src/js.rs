//! The browser, wrapped so the rest of the app never touches raw JavaScript values.

use crate::state::app;
use js_sys::{Array, Function, Object, Reflect, Uint8Array};
use leptos::prelude::*;
use omnitill_core::{Dec, calc, date, text};
use std::cell::RefCell;
use std::collections::HashMap;
use wasm_bindgen::prelude::*;

pub fn win() -> web_sys::Window {
    web_sys::window().expect("runs in a browser")
}
pub fn doc() -> web_sys::Document {
    win().document().expect("runs in a page")
}
pub fn now() -> f64 {
    js_sys::Date::now()
}

// ---- storage ---------------------------------------------------------------

pub fn load(key: &str) -> Option<String> {
    win().local_storage().ok()??.get_item(key).ok()?
}
/// False when the browser blocks storage (a private window, or a full disk).
pub fn save(key: &str, value: &str) -> bool {
    matches!(win().local_storage(), Ok(Some(s)) if s.set_item(key, value).is_ok())
}
pub fn forget(key: &str) {
    if let Ok(Some(s)) = win().local_storage() {
        let _ = s.remove_item(key);
    }
}
/// True the first time it is called for this key in this tab.
pub fn first_time(key: &str) -> bool {
    match win().session_storage() {
        Ok(Some(s)) => s.get_item(key).ok().flatten().is_none() && s.set_item(key, "1").is_ok(),
        _ => false,
    }
}
pub fn forget_first_time(key: &str) {
    if let Ok(Some(s)) = win().session_storage() {
        let _ = s.remove_item(key);
    }
}

// ---- random ----------------------------------------------------------------

pub fn random<const N: usize>() -> [u8; N] {
    let mut b = [0; N];
    win().crypto().expect("crypto").get_random_values_with_u8_array(&mut b).expect("random numbers");
    b
}
pub fn random_u32() -> u32 {
    u32::from_le_bytes(random())
}
pub fn uuid() -> String {
    text::uuid_v4(random())
}

// ---- money and dates in the language and time zone of the business ----------

#[wasm_bindgen]
extern "C" {
    type NumberFormat;
    #[wasm_bindgen(constructor, js_namespace = Intl, catch)]
    fn new(locale: &str, options: &JsValue) -> Result<NumberFormat, JsValue>;
    #[wasm_bindgen(method)]
    fn format(this: &NumberFormat, v: f64) -> String;

    type DateTimeFormat;
    #[wasm_bindgen(constructor, js_namespace = Intl, catch)]
    fn new(locale: &str, options: &JsValue) -> Result<DateTimeFormat, JsValue>;
    #[wasm_bindgen(method, catch)]
    fn format(this: &DateTimeFormat, v: f64) -> Result<String, JsValue>;
}

thread_local! {
    static NUMBERS: RefCell<HashMap<String, NumberFormat>> = RefCell::default();
    static DATES: RefCell<HashMap<String, DateTimeFormat>> = RefCell::default();
}

fn options(pairs: &[(&str, JsValue)]) -> JsValue {
    let o = Object::new();
    for (k, v) in pairs {
        let _ = Reflect::set(&o, &(*k).into(), v);
    }
    o.into()
}

fn number(key: String, locale: &str, opts: &[(&str, JsValue)], v: Dec) -> String {
    NUMBERS.with_borrow_mut(|m| {
        if !m.contains_key(&key) {
            // Browsers before 2020 do not know the short currency sign and refuse everything because of it.
            let older: Vec<_> = opts.iter().filter(|o| o.0 != "currencyDisplay").cloned().collect();
            let (opts, older) = (options(opts), options(&older));
            let made = NumberFormat::new(locale, &opts).or_else(|_| NumberFormat::new(locale, &older)).or_else(|_| NumberFormat::new("en-US", &older));
            let Ok(f) = made else { return v.to_string() };
            m.insert(key.clone(), f);
        }
        m[&key].format(v.to_f64())
    })
}

pub fn money(v: Dec) -> String {
    let (currency, locale) = app().business.with(|b| (b.currency.clone(), b.locale.clone()));
    let digits = calc::scale_for(&currency);
    let opts = [
        ("style", "currency".into()),
        ("currency", currency.as_str().into()),
        ("currencyDisplay", "narrowSymbol".into()),
        ("minimumFractionDigits", digits.into()),
        ("maximumFractionDigits", digits.into()),
    ];
    number(format!("{locale}|{currency}"), &locale, &opts, v)
}

pub fn num(v: Dec) -> String {
    let locale = app().business.with(|b| b.locale.clone());
    number(locale.clone(), &locale, &[("maximumFractionDigits", 2.into())], v)
}

/// Whether the browser knows this time zone, language and currency.
pub fn valid_format(tz: &str, locale: &str, currency: &str) -> bool {
    DateTimeFormat::new("en", &options(&[("timeZone", tz.into())])).is_ok()
        && NumberFormat::new(locale, &options(&[("style", "currency".into()), ("currency", currency.into())])).is_ok()
}

fn when(ms: f64, locale: &str, tz: &str, name: &str, opts: &[(&str, JsValue)]) -> Option<String> {
    let key = format!("{name}|{tz}");
    DATES.with_borrow_mut(|m| {
        if !m.contains_key(&key) {
            let mut all = opts.to_vec();
            all.push(("timeZone", tz.into()));
            m.insert(key.clone(), DateTimeFormat::new(locale, &options(&all)).ok()?);
        }
        m[&key].format(ms).ok()
    })
}

fn zone() -> String {
    app().business.with(|b| b.timezone.clone())
}

/// `YYYY-MM-DD HH:MM:SS` on the wall clock of the business.
fn local_stamp(ms: f64) -> String {
    let two = || JsValue::from("2-digit");
    let opts = [("year", "numeric".into()), ("month", two()), ("day", two()), ("hour", two()), ("minute", two()), ("second", two()), ("hourCycle", "h23".into())];
    when(ms, "sv-SE", &zone(), "stamp", &opts).unwrap_or_else(|| date::iso_utc(ms as i64).replace('T', " "))
}

pub fn today() -> String {
    local_stamp(now()).chars().take(10).collect()
}

/// The moment a business day starts, as the database wants it.
pub fn day_start(iso: &str) -> String {
    date::day_start_ms(iso, |ms| local_stamp(ms as f64)).map_or_else(|| format!("{iso}T00:00:00Z"), date::iso_utc)
}

fn parse(v: &str) -> Option<f64> {
    let ms = js_sys::Date::parse(v);
    (!ms.is_nan()).then_some(ms)
}

/// `2026-12-15 10:24:05` in the time zone of the business, the form spreadsheets understand.
pub fn stamp(v: &str) -> String {
    parse(v).map_or_else(|| v.into(), local_stamp)
}
/// 15 Dec 2026, 10:24
pub fn date_time(v: &str) -> String {
    let opts = [("dateStyle", "medium".into()), ("timeStyle", "short".into())];
    parse(v).and_then(|ms| when(ms, "en-GB", &zone(), "full", &opts)).unwrap_or_else(|| v.into())
}
pub fn time_only(v: &str) -> String {
    parse(v).and_then(|ms| when(ms, "en-GB", &zone(), "time", &[("timeStyle", "short".into())])).unwrap_or_else(|| v.into())
}
pub fn date_only(v: &str) -> String {
    parse(v).and_then(|ms| when(ms, "en-GB", &zone(), "date", &[("dateStyle", "medium".into())])).unwrap_or_else(|| v.into())
}
/// `15 Dec` for a plain calendar date.
pub fn day_month(iso: &str) -> String {
    let opts = [("day", "2-digit".into()), ("month", "short".into())];
    parse(&format!("{iso}T00:00:00Z")).and_then(|ms| when(ms, "en-GB", "UTC", "day", &opts)).unwrap_or_else(|| iso.into())
}

// ---- the Android shell, printing, saving files --------------------------------

/// Calls a function the Android app offers to the page. `None` in a normal browser.
pub fn android(name: &str, args: &[&str]) -> Option<JsValue> {
    let bridge = Reflect::get(&win(), &"OmniTillAndroid".into()).ok().filter(|b| b.is_truthy())?;
    let f: Function = Reflect::get(&bridge, &name.into()).ok()?.dyn_into().ok()?;
    f.apply(&bridge, &args.iter().map(|a| JsValue::from_str(a)).collect::<Array>()).ok()
}
pub fn in_android() -> bool {
    Reflect::get(&win(), &"OmniTillAndroid".into()).is_ok_and(|b| b.is_truthy())
}

pub fn print(node: &web_sys::Element) {
    let Some(area) = doc().get_element_by_id("print-area") else { return };
    area.set_text_content(None);
    if let Ok(copy) = node.clone_node_with_deep(true) {
        let _ = area.append_child(&copy);
    }
    if android("printPage", &[]).is_none() {
        let _ = win().print();
    }
}

pub fn save_file(name: &str, mime: &str, content: &str) -> bool {
    if in_android() {
        return android("saveFile", &[name, mime, content]).is_some_and(|ok| ok.is_truthy());
    }
    let make = || -> Result<(), JsValue> {
        let opts = web_sys::BlobPropertyBag::new();
        opts.set_type(mime);
        let blob = web_sys::Blob::new_with_str_sequence_and_options(&Array::of1(&content.into()), &opts)?;
        let url = web_sys::Url::create_object_url_with_blob(&blob)?;
        let a: web_sys::HtmlAnchorElement = doc().create_element("a")?.dyn_into()?;
        a.set_href(&url);
        a.set_download(name);
        a.click();
        gloo_timers::callback::Timeout::new(1000, move || {
            let _ = web_sys::Url::revoke_object_url(&url);
        })
        .forget();
        Ok(())
    };
    make().is_ok()
}

// ---- small things ---------------------------------------------------------------

pub async fn sleep(ms: u32) {
    gloo_timers::future::TimeoutFuture::new(ms).await;
}

thread_local!(static SOON: RefCell<HashMap<&'static str, gloo_timers::callback::Timeout>> = RefCell::default());

/// Runs `f` once things have been quiet for `ms`. A later call with the same name replaces the earlier one.
pub fn soon(name: &'static str, ms: u32, f: impl FnOnce() + 'static) {
    let t = gloo_timers::callback::Timeout::new(ms, f);
    SOON.with_borrow_mut(|m| m.insert(name, t));
}

pub fn visible() -> bool {
    doc().visibility_state() == web_sys::VisibilityState::Visible
}

/// A finger rather than a mouse: do not pop up the keyboard unasked.
pub fn touch() -> bool {
    win().match_media("(pointer: coarse)").ok().flatten().is_some_and(|m| m.matches())
}

pub fn go(route: &str) {
    let _ = win().location().set_hash(&format!("/{route}"));
}

/// Listens for as long as the page is open.
pub fn listen(target: &web_sys::EventTarget, event: &str, f: impl FnMut(web_sys::Event) + 'static) {
    let c = Closure::<dyn FnMut(web_sys::Event)>::new(f);
    let _ = target.add_event_listener_with_callback(event, c.as_ref().unchecked_ref());
    c.forget();
}

/// Slow on purpose: this is what makes guessing a PIN from its stored hash expensive.
pub async fn pbkdf2(pin: &str, salt_hex: &str) -> Result<String, JsValue> {
    use omnitill_core::lock::{ITERATIONS, from_hex, to_hex};
    let subtle = win().crypto()?.subtle();
    let raw = Uint8Array::from(pin.as_bytes());
    let key = subtle.import_key_with_str("raw", &raw, "PBKDF2", false, &Array::of1(&"deriveBits".into()))?;
    let key: web_sys::CryptoKey = wasm_bindgen_futures::JsFuture::from(key).await?.dyn_into()?;
    let salt = Uint8Array::from(from_hex(salt_hex).as_slice());
    let params = web_sys::Pbkdf2Params::new_with_str("PBKDF2", "SHA-256", ITERATIONS, &salt);
    let bits = wasm_bindgen_futures::JsFuture::from(subtle.derive_bits_with_object(&params, &key, 256)?).await?;
    Ok(to_hex(&Uint8Array::new(&bits).to_vec()))
}
