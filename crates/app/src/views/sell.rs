use crate::js::{self, money};
use crate::photo::photo_or_letters;
use crate::receipt::{Receipt, ShiftSlip, receipt_buttons};
use crate::state::app;
use crate::ui::{self, Dialog, choices, empty, field, icon, problem};
use crate::{api, live};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::calc::{DiscountKind, Totals, quick_cash};
use omnitill_core::model::*;
use omnitill_core::text::plural;
use omnitill_core::{Dec, date};
use serde_json::json;

fn totals() -> Totals {
    let a = app();
    a.cart.with(|c| a.products.with(|p| a.business.with(|b| c.totals(p, b))))
}
fn count() -> i64 {
    app().cart.with(|c| c.count())
}

#[component]
pub fn Sell() -> impl IntoView {
    let a = app();
    let area = RwSignal::new(if a.cart.with_untracked(|c| c.channel == Channel::Room) { Area::Hotel } else { Area::Cafe });
    let cat = RwSignal::new(None::<String>);
    let q = RwSignal::new(String::new());
    if a.online.get_untracked() {
        spawn_local(async { drop(api::load_bookings().await) });
    }

    let cats = Memo::new(move |_| {
        let mut l: Vec<Category> = a.categories.with(|c| c.iter().filter(|c| c.area == area.get()).cloned().collect());
        l.sort_by_key(|c| c.sort);
        l
    });
    // A category can disappear while it is selected.
    let chosen = Memo::new(move |_| cat.get().filter(|id| cats.with(|c| c.iter().any(|c| &c.id == id))));
    let items = Memo::new(move |_| {
        let (q, chosen) = (q.get().trim().to_lowercase(), chosen.get());
        let mut l: Vec<Product> = a.products.with(|p| {
            p.iter()
                .filter(|p| p.active && chosen.as_ref().is_none_or(|c| *c == p.category_id) && cats.with(|c| c.iter().any(|c| c.id == p.category_id)))
                .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
                .cloned()
                .collect()
        });
        l.sort_by(|a, b| b.popular.cmp(&a.popular).then(a.sort.cmp(&b.sort)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        l
    });

    let grid = move || {
        items.with(|l| {
            if l.is_empty() {
                let why = if a.products.with(Vec::is_empty) { "The menu is empty. A manager can add items under Menu." } else { "Nothing matches." };
                return empty("No items", why).into_any();
            }
            let photos = l.iter().any(|p| !p.image_url.is_empty());
            view! { <div class="products">{l.iter().map(|p| card(p, photos)).collect_view()}</div> }.into_any()
        })
    };

    view! {
        <div class="page-h">
            <h1>"Sell"</h1>
            {move || a.business.with(|b| b.hotel_enabled).then(|| choices("Area", "seg", [Area::Cafe, Area::Hotel].map(|x| (x, x.label().to_string())).to_vec(),
                move || area.get(), move |x| { area.set(x); cat.set(None) }))}
        </div>
        <ShiftBar/>
        <div class="pos">
            <section>
                <input type="search" placeholder="Search menu" aria-label="Search menu" bind:value=q/>
                <div class="tabs" role="group" aria-label="Categories">
                    <button type="button" class="chip" aria-pressed=move || chosen.with(Option::is_none).to_string() on:click=move |_| cat.set(None)>"All"</button>
                    {move || cats.get().into_iter().map(|c| {
                        let (id, pick) = (c.id.clone(), c.id);
                        view! {
                            <button type="button" class="chip" aria-pressed=move || chosen.with(|x| x.as_ref() == Some(&id)).to_string() on:click=move |_| cat.set(Some(pick.clone()))>{c.name}</button>
                        }
                    }).collect_view()}
                </div>
                {grid}
            </section>
            <Order/>
        </div>
        <button type="button" class="cart-fab" class:empty-cart=move || count() == 0 || a.cart_open.get() on:click=move |_| a.cart_open.set(true)>
            <span>{move || plural(count(), "item", "items")}</span><b class="num">{move || money(totals().total)}</b>
        </button>
    }
}

fn card(p: &Product, photos: bool) -> impl IntoView + use<> {
    let a = app();
    let (id, add) = (p.id.clone(), p.id.clone());
    let price = p.price;
    let qty = move || a.cart.with(|c| c.qty_of(&id));
    let on_click = move |_| {
        if a.cart.try_update(|c| c.add(&add)) == Some(false) {
            ui::error("This order has the most lines one sale can hold. Take payment, then start another.");
        }
    };
    view! {
        <button type="button" class="product" class:has-img=photos aria-label=format!("Add {}, {}", p.name, money(price)) on:click=on_click>
            {photo_or_letters(&p.image_url, &p.name, photos)}
            <b>{p.name.clone()}{p.popular.then(|| view! { <span class="red">" •"</span> })}</b>
            <span class="row between">
                <span class="price num">{move || money(price)}</span>
                {move || Some(qty()).filter(|q| *q > 0).map(|q| view! { <span class="qty num">{q}</span> })}
            </span>
        </button>
    }
}

// ---- the order ------------------------------------------------------------------------------------

#[component]
fn Order() -> impl IntoView {
    let a = app();
    let channels = move || {
        let mut l = vec![Channel::DineIn, Channel::Takeaway];
        if a.business.with(|b| b.hotel_enabled) {
            l.push(Channel::Room);
        }
        l.into_iter().map(|c| (c, c.label().to_string())).collect::<Vec<_>>()
    };
    let channel = Memo::new(move |_| a.cart.with(|c| c.channel));
    let set_channel = move |ch| {
        a.cart.update(|c| {
            c.channel = ch;
            if ch != Channel::Room {
                c.booking = None;
            }
        })
    };
    let extra = move || match channel.get() {
        Channel::Takeaway => ().into_any(),
        Channel::DineIn => field(
            "Table",
            "",
            view! {
                <input maxlength="20" placeholder="e.g. 5" prop:value=move || a.cart.with(|c| c.table.clone())
                    on:input=move |e| { let v = event_target_value(&e); a.cart.update(|c| c.table = v) }/>
            },
        )
        .into_any(),
        Channel::Room => field(
            "Guest in room",
            "",
            view! {
                <select on:change=move |e| { let v = event_target_value(&e); a.cart.update(|c| c.booking = (!v.is_empty()).then_some(v)) }>
                    {move || {
                        let guests: Vec<Booking> = a.bookings.with(|b| b.iter().filter(|b| b.in_house()).cloned().collect());
                        let first = if guests.is_empty() { "No guest is checked in" } else { "Choose a room" };
                        let chosen = a.cart.with(|c| c.booking.clone());
                        view! {
                            <option value="" selected=chosen.is_none()>{first}</option>
                            {guests.into_iter().map(|b| view! {
                                <option value=b.id.clone() selected=chosen.as_ref() == Some(&b.id)>{format!("Room {} · {}", b.room_no(), b.guest_name)}</option>
                            }).collect_view()}
                        }
                    }}
                </select>
            },
        )
        .into_any(),
    };
    // Re-drawn only when lines, prices or amounts change, not while the table number is typed.
    let lines = Memo::new(move |_| a.cart.with(|c| a.products.with(|p| c.priced(p).into_iter().map(|(p, q)| (p.id.clone(), p.name.clone(), p.price, q)).collect::<Vec<_>>())));
    let some = Memo::new(move |_| count() > 0);
    let typed = RwSignal::new(a.cart.with_untracked(|c| if c.discount.is_zero() { String::new() } else { c.discount.to_string() }));
    Effect::new(move |_| {
        if a.cart.with(|c| c.discount.is_zero()) && !Dec::or_zero(&typed.get_untracked()).is_zero() {
            typed.set(String::new());
        }
    });
    let step = move |id: String, by: i64| a.cart.update(|c| c.change(&id, by));

    view! {
        <aside class="cart" class:open=a.cart_open aria-label="Order">
            <div class="row between">
                <h3 class="label">"Order"</h3>
                <button type="button" class="icon-btn cart-close" aria-label="Close order" on:click=move |_| a.cart_open.set(false)>{icon("x", 20)}</button>
            </div>
            {move || choices("Order type", "seg", channels(), move || channel.get(), set_channel)}
            {extra}
            <div class="cart-lines">
                {move || if some.get() {
                    lines.get().into_iter().map(|(id, name, price, qty)| {
                        let (less, more) = (id.clone(), id);
                        view! {
                            <div class="line">
                                <div><div class="nm">{name}</div><div class="sub num">{format!("{} × {qty}", money(price))}</div></div>
                                <span class="stepper">
                                    <button type="button" aria-label="Less" on:click=move |_| step(less.clone(), -1)>{icon("minus", 16)}</button>
                                    <span class="num">{qty}</span>
                                    <button type="button" aria-label="More" on:click=move |_| step(more.clone(), 1)>{icon("plus", 16)}</button>
                                </span>
                            </div>
                        }
                    }).collect_view().into_any()
                } else {
                    view! { <div class="empty">"Tap items to add them."</div> }.into_any()
                }}
            </div>
            <div class="row gap discount" class:hide=move || !some.get()>
                <input type="number" min="0" step="any" inputmode="decimal" placeholder="Discount" aria-label="Discount" prop:value=typed
                    on:input=move |e| { typed.set(event_target_value(&e)); let v = Dec::or_zero(&typed.get_untracked()).max(Dec::ZERO); a.cart.update(|c| c.discount = v) }/>
                {move || choices("Discount in", "seg", vec![(DiscountKind::Amount, a.business.with(|b| b.currency.clone())), (DiscountKind::Percent, "%".into())],
                    move || a.cart.with(|c| c.discount_kind), move |k| a.cart.update(|c| c.discount_kind = k))}
            </div>
            <Sums/>
            <div class="row gap mt">
                <button type="button" class="btn" prop:disabled=move || !some.get() on:click=move |_| a.cart.update(|c| c.clear())>"Clear"</button>
                <button type="button" class="btn primary grow" prop:disabled=move || !some.get() on:click=move |_| pay()>"Pay "<b class="num">{move || money(totals().total)}</b></button>
            </div>
        </aside>
    }
}

#[component]
fn Sums() -> impl IntoView {
    let a = app();
    let row = |l: String, v: String| view! { <div class="sum"><span>{l}</span><span class="num">{v}</span></div> };
    move || {
        let t = totals();
        let (service, tax) = a.business.with(|b| (b.service_rate, b.tax_rate));
        view! {
            {row("Subtotal".into(), money(t.subtotal))}
            {t.discount.is_positive().then(|| row("Discount".into(), format!("-{}", money(t.discount))))}
            {t.service.is_positive().then(|| row(format!("Service {service}%"), money(t.service)))}
            {t.tax.is_positive().then(|| row(format!("Tax {tax}%"), money(t.tax)))}
            <div class="sum total"><span>"Total"</span><b class="num">{money(t.total)}</b></div>
        }
    }
}

// ---- payment -----------------------------------------------------------------------------------------

fn pay() {
    let a = app();
    let (room, booking) = a.cart.with_untracked(|c| (c.channel == Channel::Room, c.booking.clone()));
    if room && booking.is_none() {
        return ui::error("Choose which room to charge");
    }
    if a.online.get_untracked() && a.shift.with_untracked(Option::is_none) {
        return ui::error("Open your shift first");
    }
    ui::open("Payment", move |d| view! { <Pay d room/> }.into_any());
}

#[component]
fn Pay(d: Dialog, room: bool) -> impl IntoView {
    let a = app();
    let method = RwSignal::new(if room { Method::RoomCharge } else { Method::Cash });
    let received = RwSignal::new(totals().total.to_string());
    let err = RwSignal::new(String::new());
    let due = Memo::new(move |_| totals().total);
    let cash = move || Dec::or_zero(&received.get());
    let short = move || method.get() == Method::Cash && cash() < due.get();
    let methods = if room { Method::ROOM.to_vec() } else { Method::DIRECT.to_vec() };

    let go = move || async move {
        if count() == 0 || short() {
            return;
        }
        let (t, method) = (totals(), method.get_untracked());
        let paid = match method {
            Method::Cash => cash(),
            Method::RoomCharge => Dec::ZERO,
            _ => t.total,
        };
        let cart = a.cart.get_untracked();
        let guest = a.bookings.with_untracked(|b| b.iter().find(|b| Some(&b.id) == cart.booking.as_ref()).map(|b| b.guest_name.clone()).unwrap_or_default());
        let (body, items) = a.products.with_untracked(|p| {
            let items = cart.priced(p).into_iter().map(|(p, qty)| SaleItem { name: p.name.clone(), price: p.price, qty }).collect();
            (a.business.with_untracked(|b| cart.sale(p, &guest, b, method, paid)), items)
        });
        let (no, sent) = match live::sell(body).await {
            Ok(x) => x,
            Err(e) => return err.set(e),
        };
        let mut sale = Sale {
            no,
            created_at: date::iso_utc(js::now() as i64),
            cashier_name: a.name(),
            channel: cart.channel,
            table_no: if cart.channel == Channel::DineIn { cart.table.trim().into() } else { String::new() },
            guest_name: if room { guest } else { String::new() },
            subtotal: t.subtotal,
            discount: t.discount,
            service: t.service,
            tax: t.tax,
            total: t.total,
            method,
            paid,
            change: if method == Method::Cash { paid - t.total } else { Dec::ZERO },
            status: "paid".into(),
            sale_items: items,
            ..Default::default()
        };
        let note = match sent {
            live::Sent::Saved(r) => {
                (sale.no, sale.total, sale.paid, sale.change) = (r.no, r.total, r.paid, r.change);
                None
            }
            live::Sent::Waiting => Some("Saved on this device. It will upload when you are online.".to_string()),
            live::Sent::Refused(why) => Some(format!("NOT SAVED ON SERVER: {why}")),
        };
        a.cart.update(|c| c.clear());
        a.cart_open.set(false);
        d.close();
        ui::open("Receipt", move |d| {
            let node = NodeRef::new();
            view! {
                <Receipt sale=sale.clone() note=note.clone() node/>
                <div class="row end gap">{receipt_buttons(d, node, "New order")}</div>
            }
            .into_any()
        });
    };

    view! {
        <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, go()) }>
            <div class="stat mb"><span class="label">"Total due"</span><b class="num">{move || money(due.get())}</b></div>
            {choices("Payment method", "pay-methods", methods.into_iter().map(|m| (m, m.label().to_string())).collect(), move || method.get(), move |m| method.set(m))}
            <div class:hide=move || method.get() != Method::Cash>
                {field("Cash received", "", view! { <input type="number" min="0" step="any" inputmode="decimal" aria-label="Cash received" bind:value=received/> })}
                <div class="quick">
                    {move || quick_cash(due.get(), &a.business.with(|b| b.currency.clone())).into_iter().map(|v| view! {
                        <button type="button" class="chip" on:click=move |_| received.set(v.to_string())>{if v == due.get() { "Exact".to_string() } else { money(v) }}</button>
                    }).collect_view()}
                </div>
                <div class="sum"><span>"Change"</span><b class="num">{move || money((cash() - due.get()).max(Dec::ZERO))}</b></div>
            </div>
            <p class="muted" class:hide=move || method.get() != Method::RoomCharge>"This is added to the guest’s room bill and paid at check-out."</p>
            {problem(err)}
            <button class="btn primary block" class:busy=d.busy prop:disabled=move || d.busy.get() || short()>"Confirm payment"</button>
        </form>
    }
}

// ---- shifts ----------------------------------------------------------------------------------------------

#[component]
fn ShiftBar() -> impl IntoView {
    let a = app();
    let (cash, busy) = (RwSignal::new("0".to_string()), RwSignal::new(false));
    let open = move || async move {
        match api::rpc::<serde_json::Value>("open_shift", json!({ "p_opening": Dec::or_zero(&cash.get_untracked()) })).await {
            Ok(_) => {
                let _ = api::load_shift().await;
                ui::toast("Shift opened");
            }
            Err(e) => ui::error(e),
        }
    };
    move || match (a.shift.get(), a.online.get()) {
        (Some(s), _) => view! {
            <div class="shift-bar">
                <span class="mono">{format!("Shift open since {}", shift_start(&s.opened_at))}</span>
                <button type="button" class="btn sm" on:click=move |_| close_shift()>"Close shift"</button>
            </div>
        }
        .into_any(),
        (None, true) => view! {
            <form class="banner warn" on:submit=move |e| { e.prevent_default(); ui::run(busy, open()) }>
                <span>"No open shift. Count the cash in the drawer and open one to track today’s takings."</span>
                <span class="row gap">
                    <input class="short" type="number" min="0" step="any" inputmode="decimal" aria-label="Opening cash" bind:value=cash/>
                    <button class="btn primary sm" class:busy=busy>"Open shift"</button>
                </span>
            </form>
        }
        .into_any(),
        (None, false) => ().into_any(),
    }
}

/// Only the time for a shift opened today, the date as well for one that was forgotten.
fn shift_start(at: &str) -> String {
    if js::date_only(at) == js::date_only(&date::iso_utc(js::now() as i64)) { js::time_only(at) } else { js::date_time(at) }
}

fn close_shift() {
    ui::open("Close shift", |d| {
        let a = app();
        let [counted, note, err] = std::array::from_fn(|_| RwSignal::new(String::new()));
        let go = move || async move {
            live::flush().await;
            let left = a.waiting.get_untracked();
            if left.mine + left.rejected > 0 {
                return err.set(format!(
                    "{} not on the server yet. Open the sync status at the top first, or the cash will not add up.",
                    plural((left.mine + left.rejected) as i64, "sale is", "sales are")
                ));
            }
            let Some(cash) = Dec::parse(&counted.get_untracked()) else { return err.set("Type the cash you counted.".into()) };
            match api::rpc::<ShiftSummary>("close_shift", json!({ "p_counted": cash, "p_note": note.get_untracked().trim() })).await {
                Ok(s) => {
                    let _ = api::load_shift().await;
                    d.close();
                    let note = note.get_untracked().trim().to_string();
                    ui::open("Shift closed", move |d| {
                        let node = NodeRef::new();
                        view! { <ShiftSlip s=s.clone() note=note.clone() node/><div class="row end gap">{receipt_buttons(d, node, "Done")}</div> }.into_any()
                    });
                }
                Err(e) => err.set(e.to_string()),
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, go()) }>
                <p class="muted">"Count all the cash in the drawer, including what was there at the start. The difference is shown after you close."</p>
                {field("Counted cash", "", view! { <input type="number" min="0" step="any" inputmode="decimal" required bind:value=counted/> })}
                {field("Note", "", view! { <input maxlength="200" placeholder="optional" bind:value=note/> })}
                {problem(err)}
                <div class="row end gap">{ui::buttons(d, "Close shift")}</div>
            </form>
        }
        .into_any()
    });
}
