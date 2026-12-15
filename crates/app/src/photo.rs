//! Photos for menu items and rooms. A photo is made small on the device (640 px, WebP) before it is
//! sent, so the original file, with its location and camera data, never leaves the device.

use crate::ui;
use crate::{api, js};
use futures::channel::oneshot;
use js_sys::Promise;
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::{error::Error, text::initials};
use send_wrapper::SendWrapper;
use std::cell::RefCell;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen_futures::JsFuture;
use web_sys::{Blob, File, HtmlCanvasElement, HtmlInputElement, ImageBitmap};

const MAX_SIDE: f64 = 640.0;
const MAX_FILE: f64 = 30.0 * 1024.0 * 1024.0;

async fn pick() -> Option<File> {
    let input: HtmlInputElement = js::doc().create_element("input").ok()?.dyn_into().ok()?;
    input.set_type("file");
    input.set_accept("image/*");
    let (tx, rx) = oneshot::channel();
    let tx = Rc::new(RefCell::new(Some(tx)));
    let done = {
        let (tx, input) = (tx.clone(), input.clone());
        Closure::<dyn FnMut()>::new(move || {
            if let Some(tx) = tx.borrow_mut().take() {
                let _ = tx.send(input.files().and_then(|f| f.get(0)));
            }
        })
    };
    input.add_event_listener_with_callback("change", done.as_ref().unchecked_ref()).ok()?;
    input.add_event_listener_with_callback("cancel", done.as_ref().unchecked_ref()).ok()?;
    input.click();
    rx.await.ok()?
}

async fn to_blob(c: &HtmlCanvasElement, kind: &str, quality: f64) -> Option<Blob> {
    let p = Promise::new(&mut |ok, _| {
        let _ = c.to_blob_with_type_and_encoder_options(&ok, kind, &quality.into());
    });
    JsFuture::from(p).await.ok()?.dyn_into::<Blob>().ok().filter(|b| b.type_() == kind)
}

async fn shrink(file: &File) -> Result<Blob, &'static str> {
    if !file.type_().starts_with("image/") {
        return Err("Choose a photo (JPG, PNG or WebP).");
    }
    if file.size() > MAX_FILE {
        return Err("This photo is too large.");
    }
    const UNREADABLE: &str = "This photo could not be read. Try a JPG or PNG.";
    let reading = js::win().create_image_bitmap_with_blob(file).map_err(|_| UNREADABLE)?;
    let img: ImageBitmap = JsFuture::from(reading).await.map_err(|_| UNREADABLE)?.unchecked_into();
    let (w, h) = (f64::from(img.width()), f64::from(img.height()));
    let k = (MAX_SIDE / w.max(h)).min(1.0);
    let (w, h) = ((w * k).round().max(1.0), (h * k).round().max(1.0));
    let drawn = || -> Option<HtmlCanvasElement> {
        let c: HtmlCanvasElement = js::doc().create_element("canvas").ok()?.dyn_into().ok()?;
        c.set_width(w as u32);
        c.set_height(h as u32);
        let ctx: web_sys::CanvasRenderingContext2d = c.get_context("2d").ok()??.dyn_into().ok()?;
        ctx.draw_image_with_image_bitmap_and_dw_and_dh(&img, 0.0, 0.0, w, h).ok()?;
        Some(c)
    };
    let canvas = drawn();
    img.close();
    const FAILED: &str = "This photo could not be processed.";
    let canvas = canvas.ok_or(FAILED)?;
    match to_blob(&canvas, "image/webp", 0.8).await {
        Some(b) => Ok(b),
        None => to_blob(&canvas, "image/jpeg", 0.82).await.ok_or(FAILED),
    }
}

/// Asks for a photo and makes it small. `None` when the person changed their mind.
pub async fn choose() -> Option<Result<Blob, &'static str>> {
    let f = pick().await?;
    Some(shrink(&f).await)
}

/// A photo, or nothing when there is none or it does not load.
pub fn photo(url: &str, alt: &str, class: &'static str) -> Option<impl IntoView + use<>> {
    let broken = RwSignal::new(false);
    let (found, url, alt) = (!url.is_empty(), url.to_string(), alt.to_string());
    let img = move || {
        (!broken.get()).then(|| {
            view! {
                <img src=url.clone() alt=alt.clone() class=class loading="lazy" decoding="async" referrerpolicy="no-referrer" draggable="false" on:error=move |_| broken.set(true)/>
            }
        })
    };
    found.then_some(img)
}

/// Initials stand in for a missing photo when its neighbours have one, so the grid stays even.
pub fn photo_or_letters(url: &str, label: &str, letters: bool) -> impl IntoView + use<> {
    match photo(url, "", "ph") {
        Some(p) => p.into_any(),
        None if letters => view! { <span class="ph ph-none" aria-hidden="true">{initials(label)}</span> }.into_any(),
        None => ().into_any(),
    }
}

/// What a form does with the photo of one item.
#[derive(Clone, Copy)]
pub struct PhotoState {
    current: StoredValue<String>,
    chosen: RwSignal<Option<SendWrapper<(Blob, String)>>>,
    removed: RwSignal<bool>,
}

impl PhotoState {
    pub fn new(current: &str) -> Self {
        PhotoState { current: StoredValue::new(current.into()), chosen: RwSignal::new(None), removed: RwSignal::new(false) }
    }

    /// Uploads a new photo. Gives the address to save, or `None` when nothing changed.
    pub async fn upload(self, folder: &str, id: &str) -> Result<Option<String>, Error> {
        if let Some(blob) = self.chosen.with_untracked(|c| c.as_ref().map(|c| c.0.clone())) {
            return api::upload(folder, id, blob).await.map(Some);
        }
        Ok((self.removed.get_untracked() && !self.current.with_value(String::is_empty)).then(String::new))
    }

    /// Deletes the old file. Call this only after the new address was saved.
    pub fn tidy_up(self) {
        let old = self.current.get_value();
        if !old.is_empty() {
            spawn_local(async move { api::remove_photo(&old).await });
        }
    }
}

#[component]
pub fn PhotoField(state: PhotoState) -> impl IntoView {
    let (err, busy) = (RwSignal::new(""), RwSignal::new(false));
    let src = move || match state.chosen.with(|c| c.as_ref().map(|c| c.1.clone())) {
        Some(preview) => preview,
        None if state.removed.get() => String::new(),
        None => state.current.get_value(),
    };
    let drop_preview = move || {
        if let Some(Some(c)) = state.chosen.try_get_untracked() {
            let _ = web_sys::Url::revoke_object_url(&c.1);
        }
    };
    on_cleanup(drop_preview);
    let add = move || async move {
        err.set("");
        match choose().await {
            Some(Ok(b)) => {
                let Ok(url) = web_sys::Url::create_object_url_with_blob(&b) else { return };
                drop_preview();
                state.chosen.set(Some(SendWrapper::new((b, url))));
            }
            Some(Err(e)) => err.set(e),
            None => {}
        }
    };
    view! {
        <div class="field">
            <span>"Photo"</span>
            <div class="img-field">
                {move || match src() {
                    s if s.is_empty() => view! { <div class="prev none">"No photo"</div> }.into_any(),
                    s => view! { <img class="prev" src=s alt=""/> }.into_any(),
                }}
                <div class="col gap">
                    <button type="button" class="btn sm" class:busy=busy on:click=move |_| ui::run(busy, add())>{move || if src().is_empty() { "Add photo" } else { "Change photo" }}</button>
                    {move || (!src().is_empty()).then(|| view! {
                        <button type="button" class="btn sm" on:click=move |_| { drop_preview(); state.chosen.set(None); state.removed.set(true) }>"Remove"</button>
                    })}
                </div>
                <small class="form-err">{move || err.get()}</small>
            </div>
        </div>
    }
}
