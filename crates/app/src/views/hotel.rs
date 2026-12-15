use crate::js::{self, day_month, money};
use crate::photo::{choose, photo, photo_or_letters};
use crate::state::app;
use crate::ui::{self, Dialog, choices, empty, field, icon, problem, thead};
use crate::{api, js::today};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::Dec;
use omnitill_core::date::{add_days, nights};
use omnitill_core::error::Error;
use omnitill_core::model::*;
use omnitill_core::rest::Query;
use omnitill_core::text::plural;
use serde_json::{Value, json};

#[component]
pub fn Hotel() -> impl IntoView {
    let a = app();
    if a.online.get_untracked() {
        spawn_local(async { drop(futures::join!(api::load_bookings(), api::load_rooms())) });
    }
    let grid = move || {
        let rooms: Vec<Room> = a.rooms.with(|r| r.iter().filter(|r| r.active).cloned().collect());
        if rooms.is_empty() {
            return empty("No rooms", if a.is_manager() { "Add rooms with the Rooms button." } else { "A manager needs to add rooms." }).into_any();
        }
        let (photos, day) = (rooms.iter().any(|r| !r.image_url.is_empty()), today());
        view! { <div class="rooms">{rooms.into_iter().map(|r| room_card(r, photos, &day)).collect_view()}</div> }.into_any()
    };
    let list = move || {
        let mut l = a.bookings.get();
        if l.is_empty() {
            return empty("No bookings", "Reservations and guests in the house appear here.").into_any();
        }
        l.sort_by(|a, b| a.check_in.cmp(&b.check_in));
        view! {
            <div class="card flush scroll-x"><table class="table">
                {thead(&[("Room", ""), ("Guest", ""), ("Dates", "wide"), ("Status", "wide"), ("", "")])}
                <tbody>{l.into_iter().map(|b| {
                    let n = nights(&b.check_in, &b.check_out);
                    view! {
                        <tr>
                            <td><b>{b.room_no().to_string()}</b></td>
                            <td>{b.guest_name.clone()}<div class="phone muted num">{format!("{} → {} · {}", day_month(&b.check_in), day_month(&b.check_out), if b.in_house() { "in house" } else { "reserved" })}</div>{(!b.guest_phone.is_empty()).then(|| view! { <div class="muted num">{b.guest_phone.clone()}</div> })}</td>
                            <td class="num wide">{format!("{} → {} · {n}n", day_month(&b.check_in), day_month(&b.check_out))}</td>
                            <td class="wide"><span class="tag dot" class:solid=b.in_house()>{if b.in_house() { "In house" } else { "Reserved" }}</span></td>
                            <td class="r"><button type="button" class="btn sm" on:click=move |_| booking_dialog(b.clone())>"Open"</button></td>
                        </tr>
                    }
                }).collect_view()}</tbody>
            </table></div>
        }
        .into_any()
    };
    view! {
        <div class="page-h">
            <h1>"Hotel"</h1>
            <div class="row gap">
                {move || a.is_manager().then(|| view! { <button type="button" class="btn" on:click=|_| manage_rooms()>"Rooms"</button> })}
                <button type="button" class="btn primary" on:click=|_| new_booking(None)>{icon("plus", 18)}"New booking"</button>
            </div>
        </div>
        {grid}
        <div class="sep"></div>
        <h3 class="label mb">"Reservations and stays"</h3>
        {list}
    }
}

fn room_card(r: Room, photos: bool, day: &str) -> impl IntoView + use<> {
    let state = app().bookings.with(|b| room_state(&r.id, b, day));
    let (who, what, late) = match &state {
        RoomState::Occupied { stay, late: true } => (Some(stay.guest_name.clone()), format!("Was due out {}", day_month(&stay.check_out)), true),
        RoomState::Occupied { stay, .. } if stay.check_out == day => (Some(stay.guest_name.clone()), "Leaves today".into(), false),
        RoomState::Occupied { stay, .. } => (Some(stay.guest_name.clone()), format!("Until {}", day_month(&stay.check_out)), false),
        RoomState::Arriving(b) if b.check_in.as_str() < day => (Some(b.guest_name.clone()), format!("Expected {}", day_month(&b.check_in)), true),
        RoomState::Arriving(b) => (Some(b.guest_name.clone()), "Arriving today".into(), false),
        RoomState::Vacant(Some(b)) => (None, format!("Next {}", day_month(&b.check_in)), false),
        RoomState::Vacant(None) => (None, format!("{} / night", money(r.rate)), false),
    };
    let (room, label) = (r.clone(), format!("Room {}", r.number));
    view! {
        <button type="button" class="room" class:occupied=matches!(state, RoomState::Occupied { .. }) class:maintenance=r.housekeeping == Housekeeping::Maintenance
            class:has-img=photos aria-label=label on:click=move |_| room_dialog(room.clone())>
            {photo_or_letters(&r.image_url, &r.kind, photos)}
            <div class="row between"><span class="no">{r.number}</span><span class="mono">{r.kind}</span></div>
            <div class="col">
                {match who { Some(w) => view! { <b>{w}</b> }.into_any(), None => view! { <span class="muted">"Vacant"</span> }.into_any() }}
                <span class="mono" class:red=late>{what}</span>
            </div>
            <span class="tag" class:red=r.housekeeping != Housekeeping::Clean>{r.housekeeping.label()}</span>
        </button>
    }
}

fn charge_to(b: &Booking) {
    app().cart.update(|c| {
        c.channel = Channel::Room;
        c.booking = Some(b.id.clone());
    });
    js::go("sell");
}

fn room_dialog(room: Room) {
    ui::open(format!("Room {}", room.number), move |d| {
        let state = app().bookings.with_untracked(|b| room_state(&room.id, b, &today()));
        let guest = |b: Booking, inside: bool| {
            let (open, charge) = (b.clone(), b.clone());
            view! {
                <h3 class="label">{if inside { "Current guest" } else { "Arriving" }}</h3>
                <p><b>{b.guest_name.clone()}</b>{format!(" · {} → {}", day_month(&b.check_in), day_month(&b.check_out))}</p>
                <div class="row gap wrap">
                    <button type="button" class="btn primary" on:click=move |_| { d.close(); booking_dialog(open.clone()) }>{if inside { "Bill and check out" } else { "Check in" }}</button>
                    {inside.then(|| view! { <button type="button" class="btn" on:click=move |_| { d.close(); charge_to(&charge) }>"Charge to room"</button> })}
                </div>
            }
            .into_any()
        };
        let now = match state {
            RoomState::Occupied { stay, .. } => guest(stay, true),
            RoomState::Arriving(b) => guest(b, false),
            RoomState::Vacant(next) => {
                let id = room.id.clone();
                let free = room.housekeeping != Housekeeping::Maintenance;
                view! {
                    <p class="muted">{next.map_or("No guest right now.".into(), |b| format!("Next reservation: {}, {}.", b.guest_name, day_month(&b.check_in)))}</p>
                    {free.then(|| view! { <button type="button" class="btn primary" on:click=move |_| { d.close(); new_booking(Some(id.clone())) }>"Book this room"</button> })}
                }
                .into_any()
            }
        };
        let (id, number) = (room.id.clone(), room.number.clone());
        let marks = Housekeeping::ALL
            .into_iter()
            .filter(|k| *k != room.housekeeping && (*k != Housekeeping::Maintenance || app().is_manager()))
            .map(|k| {
                let (id, number) = (id.clone(), number.clone());
                let set = move || {
                    let (id, number) = (id.clone(), number.clone());
                    async move {
                        match api::rpc::<Value>("room_set_housekeeping", json!({ "p_room": id, "p_state": k.id() })).await {
                            Ok(_) => {
                                let _ = api::load_rooms().await;
                                d.close();
                                ui::toast(format!("Room {number} marked {}", k.id()));
                            }
                            Err(e) => ui::error(e),
                        }
                    }
                };
                view! { <button type="button" class="btn sm" on:click=move |_| ui::run(d.busy, set())>{format!("Mark {}", k.id())}</button> }
            })
            .collect_view();
        view! {
            {photo(&room.image_url, &format!("Room {}", room.number), "room-photo")}
            <div class="row gap wrap">
                <span class="tag">{room.kind.clone()}</span>
                <span class="tag">{format!("Sleeps {}", room.capacity)}</span>
                <span class="tag">{format!("{} / night", money(room.rate))}</span>
                <span class="tag" class:red=room.housekeeping != Housekeeping::Clean>{room.housekeeping.label()}</span>
            </div>
            <div class="sep"></div>
            {now}
            <div class="sep"></div>
            <h3 class="label mb">"Housekeeping"</h3>
            <div class="row gap wrap">{marks}</div>
        }
        .into_any()
    });
}

// ---- one booking ----------------------------------------------------------------------------------------

fn booking_dialog(b: Booking) {
    ui::open_wide(format!("Room {} · {}", b.room_no(), b.guest_name), move |d| {
        let bill = ui::Loader::<Folio>::new();
        let id = b.id.clone();
        bill.fetch(false, async move { api::rpc("booking_folio", json!({ "p_id": id })).await });
        let b = StoredValue::new(b.clone());
        view! {
            {move || b.with_value(|b| view! {
                <div class="row gap wrap mb">
                    <span class="tag">{format!("{} → {}", day_month(&b.check_in), day_month(&b.check_out))}</span>
                    <span class="tag">{plural(b.guests, "guest", "guests")}</span>
                    {(!b.guest_phone.is_empty()).then(|| view! { <span class="tag num">{b.guest_phone.clone()}</span> })}
                    {app().is_manager().then(|| { let b = b.clone(); view! { <button type="button" class="btn sm" on:click=move |_| { d.close(); edit_booking(b.clone()) }>"Change booking"</button> } })}
                </div>
                {(!b.note.is_empty()).then(|| view! { <p class="muted">{b.note.clone()}</p> })}
            })}
            {bill.show("The bill", move |f| folio_view(d, b.get_value(), f))}
        }
        .into_any()
    });
}

fn folio_view(d: Dialog, b: Booking, f: Folio) -> impl IntoView {
    let line = |a: String, c: String| view! { <div class="sum"><span>{a}</span><b class="num">{c}</b></div> };
    let actions = if b.in_house() {
        let (charge, out, folio) = (b.clone(), b.clone(), f.clone());
        view! {
            <button type="button" class="btn" on:click=move |_| { d.close(); charge_to(&charge) }>"Charge to room"</button>
            <button type="button" class="btn primary" on:click=move |_| { d.close(); check_out(out.clone(), folio.clone()) }>"Check out"</button>
        }
        .into_any()
    } else {
        let (cancel, inn) = (b.id.clone(), b.id.clone());
        let check_in = move || {
            let id = inn.clone();
            async move {
                match api::rpc::<Value>("booking_check_in", json!({ "p_id": id })).await {
                    Ok(_) => {
                        let _ = api::load_bookings().await;
                        d.close();
                        ui::toast("Checked in");
                    }
                    Err(e) => ui::error(e),
                }
            }
        };
        let ask_why = move |_| {
            let id = cancel.clone();
            ui::ask("Cancel reservation", "Reason", "Cancel booking", move |why| {
                let id = id.clone();
                ui::run(d.busy, async move {
                    match api::rpc::<Value>("booking_cancel", json!({ "p_id": id, "p_reason": why })).await {
                        Ok(_) => {
                            let _ = api::load_bookings().await;
                            d.close();
                            ui::toast("Reservation cancelled");
                        }
                        Err(e) => ui::error(e),
                    }
                });
            });
        };
        view! {
            <button type="button" class="btn danger" on:click=ask_why>"Cancel booking"</button>
            <button type="button" class="btn primary" class:busy=d.busy prop:disabled=d.busy on:click=move |_| ui::run(d.busy, check_in())>"Check in"</button>
        }
        .into_any()
    };
    view! {
        <div class="card">
            {line(format!("Room, {} × {}", plural(f.nights, "night", "nights"), money(f.rate)), money(f.room_total))}
            {f.charges.iter().map(|c| line(format!("Charge {}", c.no), money(c.total))).collect_view()}
            {f.deposit.is_positive().then(|| line("Deposit paid".into(), format!("-{}", money(f.deposit))))}
            <div class="sum total"><span>"Balance due"</span><b class="num">{money(f.due)}</b></div>
        </div>
        <div class="row end gap wrap">{actions}</div>
    }
}

fn check_out(b: Booking, f: Folio) {
    ui::open("Check out", move |d| {
        let (due, id) = (f.due, b.id.clone());
        let owes = due.is_positive();
        let method = RwSignal::new(Method::Cash);
        let received = RwSignal::new(due.max(Dec::ZERO).to_string());
        let err = RwSignal::new(String::new());
        let cash = move || Dec::or_zero(&received.get());
        let short = move || owes && method.get() == Method::Cash && cash() < due;
        let go = move || {
            let id = id.clone();
            async move {
                // The bill is settled with what is owed. Change goes back to the guest and is not income.
                match api::rpc::<Value>("booking_check_out", json!({ "p_id": id, "p_method": method.get_untracked(), "p_paid": due.max(Dec::ZERO) })).await {
                    Ok(_) => {
                        let change = if owes && method.get_untracked() == Method::Cash { cash() - due } else { Dec::ZERO };
                        let _ = futures::join!(api::load_bookings(), api::load_rooms());
                        d.close();
                        ui::toast(match (due.is_negative(), change.is_positive()) {
                            (true, _) => format!("Checked out. Refund {}", money(-due)),
                            (_, true) => format!("Checked out. Change {}", money(change)),
                            _ => "Checked out".into(),
                        });
                    }
                    Err(e) => err.set(e.to_string()),
                }
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, go()) }>
                <div class="stat mb"><span class="label">{if due.is_negative() { "Refund to guest" } else { "Balance due" }}</span><b class="num">{money(due.abs())}</b></div>
                {(!due.is_zero()).then(|| choices("Payment method", "pay-methods", Method::DIRECT.map(|m| (m, m.label().to_string())).to_vec(), move || method.get(), move |m| method.set(m)))}
                <div class:hide=move || !owes || method.get() != Method::Cash>
                    {field("Cash received", "", view! { <input type="number" min="0" step="any" inputmode="decimal" bind:value=received/> })}
                    <div class="sum"><span>"Change"</span><b class="num">{move || money((cash() - due).max(Dec::ZERO))}</b></div>
                </div>
                {problem(err)}
                <button class="btn primary block" class:busy=d.busy prop:disabled=move || d.busy.get() || short()>{if owes { "Take payment and check out" } else { "Check out" }}</button>
            </form>
        }
        .into_any()
    });
}

// ---- new and changed bookings --------------------------------------------------------------------------------

fn new_booking(room: Option<String>) {
    booking_form(None, room);
}
fn edit_booking(b: Booking) {
    booking_form(Some(b), None);
}

fn booking_form(old: Option<Booking>, room_id: Option<String>) {
    let title = if old.is_some() { "Change booking" } else { "New booking" };
    ui::open(title, move |d| {
        let (is_new, old) = (old.is_none(), old.clone());
        let o = old.clone().unwrap_or_else(|| {
            let day = today();
            Booking { room_id: room_id.clone().unwrap_or_default(), guests: 1, check_out: add_days(&day, 1), check_in: day, ..Default::default() }
        });
        let text = |s: &str| RwSignal::new(s.to_string());
        let (room, guest, phone, note) = (text(&o.room_id), text(&o.guest_name), text(&o.guest_phone), text(&o.note));
        let (guests, from, to) = (text(&o.guests.to_string()), text(&o.check_in), text(&o.check_out));
        let (rate, deposit, err) = (text(&if is_new { String::new() } else { o.rate.to_string() }), text(&o.deposit.to_string()), text(""));
        let touched = RwSignal::new(!is_new);
        let keep = o.room_id.clone();
        let rooms: Vec<Room> =
            app().rooms.with_untracked(|r| r.iter().filter(|r| r.id == keep && !is_new || r.active && r.housekeeping != Housekeeping::Maintenance).cloned().collect());
        // The rate follows the room until someone types a different one.
        Effect::new(move |_| {
            let id = room.get();
            if let Some(r) = app().rooms.with_untracked(|r| r.iter().find(|r| r.id == id).map(|r| r.rate))
                && !touched.get_untracked()
            {
                rate.set(r.to_string());
            }
        });
        let stay = move || nights(&from.get(), &to.get());
        let id = o.id.clone();
        let save = move || {
            let id = id.clone();
            async move {
                if nights(&from.get_untracked(), &to.get_untracked()) < 1 {
                    return err.set("Check-out must be after check-in.".into());
                }
                let (count, rate, deposit) =
                    (guests.get_untracked().trim().parse::<i64>().unwrap_or(1).max(1), Dec::or_zero(&rate.get_untracked()), Dec::or_zero(&deposit.get_untracked()));
                let trim = |s: RwSignal<String>| s.get_untracked().trim().to_string();
                let done = if is_new {
                    api::rpc::<Value>(
                        "booking_create",
                        json!({
                            "p_room": room.get_untracked(), "p_guest": trim(guest), "p_phone": trim(phone), "p_guests": count,
                            "p_check_in": from.get_untracked(), "p_check_out": to.get_untracked(), "p_rate": rate, "p_deposit": deposit, "p_note": trim(note),
                        }),
                    )
                    .await
                    .map(|_| ())
                } else {
                    let fits = app().rooms.with_untracked(|r| r.iter().find(|r| r.id == room.get_untracked()).is_none_or(|r| count <= r.capacity));
                    if !fits {
                        return err.set("That is more guests than the room sleeps.".into());
                    }
                    api::update(
                        Query::on("bookings").eq("id", &id),
                        json!({
                            "room_id": room.get_untracked(), "guest_name": trim(guest), "guest_phone": trim(phone), "guests": count,
                            "check_in": from.get_untracked(), "check_out": to.get_untracked(), "rate": rate, "deposit": deposit, "note": trim(note),
                        }),
                    )
                    .await
                };
                match done {
                    Ok(()) => {
                        let _ = api::load_bookings().await;
                        d.close();
                        ui::toast(if is_new { "Booking created" } else { "Booking changed" });
                    }
                    Err(e) => err.set(e.to_string()),
                }
            }
        };
        let num = |sig: RwSignal<String>, min: &'static str| view! { <input type="number" min=min step="any" inputmode="decimal" required bind:value=sig/> };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                {field("Room", "", view! {
                    <select required on:change=move |e| room.set(event_target_value(&e))>
                        <option value="">"Choose a room"</option>
                        {rooms.into_iter().map(|r| view! {
                            <option value=r.id.clone() selected=r.id == room.get_untracked()>{format!("{} · {} · sleeps {}", r.number, r.kind, r.capacity)}</option>
                        }).collect_view()}
                    </select>
                })}
                {field("Guest name", "", view! { <input required maxlength="80" autocomplete="off" bind:value=guest/> })}
                <div class="grid2">
                    {field("Phone", "", view! { <input type="tel" maxlength="40" autocomplete="off" bind:value=phone/> })}
                    {field("Guests", "", view! { <input type="number" min="1" step="1" inputmode="numeric" required bind:value=guests/> })}
                </div>
                <div class="grid2">
                    {field("Check-in", "", view! { <input type="date" required bind:value=from/> })}
                    {field("Check-out", "", view! { <input type="date" required bind:value=to/> })}
                </div>
                <div class="grid2">
                    {field("Rate per night", "", view! { <input type="number" min="0" step="any" inputmode="decimal" required prop:value=rate on:input=move |e| { touched.set(true); rate.set(event_target_value(&e)) }/> })}
                    {field("Deposit", "", num(deposit, "0"))}
                </div>
                {field("Note", "", view! { <input maxlength="300" bind:value=note/> })}
                <p class="muted num">{move || match stay() {
                    n if n > 0 => format!("{} · {}", plural(n, "night", "nights"), money(Dec::or_zero(&rate.get()).times(n))),
                    _ => String::new(),
                }}</p>
                {problem(err)}
                <div class="row end gap">{ui::buttons(d, if is_new { "Create booking" } else { "Save" })}</div>
            </form>
        }
        .into_any()
    });
}

// ---- rooms -----------------------------------------------------------------------------------------------------

fn manage_rooms() {
    ui::open_wide("Rooms", |d| {
        let text = |s: &str| RwSignal::new(s.to_string());
        let (number, kind, rate, sleeps) = (text(""), text("Standard"), text(""), text("2"));
        let err = text("");
        let add = move || async move {
            let kind_ = kind.get_untracked().trim().to_string();
            let row = json!({
                "number": number.get_untracked().trim(), "type": if kind_.is_empty() { "Standard".into() } else { kind_ },
                "rate": Dec::or_zero(&rate.get_untracked()), "capacity": sleeps.get_untracked().trim().parse::<i64>().unwrap_or(2).max(1),
            });
            match api::insert("rooms", row).await {
                Ok(_) => {
                    let _ = api::load_rooms().await;
                    number.set(String::new());
                }
                Err(e) => err.set(e.to_string()),
            }
        };
        view! {
            {move || app().rooms.get().into_iter().map(|r| room_row(d, r)).collect_view()}
            <div class="sep"></div>
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, add()) }>
                <h3 class="label mb">"Add a room"</h3>
                <div class="grid2">
                    {field("Number", "", view! { <input required maxlength="10" placeholder="Number" bind:value=number/> })}
                    {field("Type", "", view! { <input maxlength="30" bind:value=kind/> })}
                </div>
                <div class="grid2">
                    {field("Rate per night", "", view! { <input type="number" min="0" step="any" inputmode="decimal" required placeholder="Rate" bind:value=rate/> })}
                    {field("Sleeps", "", view! { <input type="number" min="1" step="1" inputmode="numeric" required bind:value=sleeps/> })}
                </div>
                {problem(err)}
                <button class="btn primary" class:busy=d.busy prop:disabled=d.busy>"Add room"</button>
            </form>
        }
        .into_any()
    });
}

async fn change_room(id: &str, v: Value) -> Result<(), Error> {
    api::update(Query::on("rooms").eq("id", id), v).await?;
    api::load_rooms().await
}

fn room_row(d: Dialog, r: Room) -> impl IntoView {
    let r = StoredValue::new(r);
    let set_photo = move || async move {
        let blob = match choose().await {
            None => return,
            Some(Err(e)) => return ui::error(e),
            Some(Ok(b)) => b,
        };
        let r = r.get_value();
        let done = async {
            let url = api::upload("rooms", &r.id, blob).await?;
            change_room(&r.id, json!({ "image_url": url })).await
        };
        match done.await {
            Ok(()) => {
                api::remove_photo(&r.image_url).await;
                ui::toast("Photo saved");
            }
            Err(e) => ui::error(e),
        }
    };
    let drop_photo = move || async move {
        let r = r.get_value();
        match change_room(&r.id, json!({ "image_url": "" })).await {
            Ok(()) => api::remove_photo(&r.image_url).await,
            Err(e) => ui::error(e),
        }
    };
    let toggle = move || async move {
        let r = r.get_value();
        if let Err(e) = change_room(&r.id, json!({ "active": !r.active })).await {
            ui::error(e);
        }
    };
    let v = r.get_value();
    let has = !v.image_url.is_empty();
    view! {
        <div class="list-item">
            <span class="row gap">
                {photo(&v.image_url, "", "mini")}
                <span><b>{v.number}</b>{format!(" · {} · {}", v.kind, money(v.rate))}{(!v.active).then(|| view! { " "<span class="tag">"hidden"</span> })}</span>
            </span>
            <span class="row gap wrap">
                <button type="button" class="btn sm" on:click=move |_| edit_room(r.get_value())>"Edit"</button>
                <button type="button" class="btn sm" on:click=move |_| ui::run(d.busy, set_photo())>{if has { "Change photo" } else { "Add photo" }}</button>
                {has.then(|| view! { <button type="button" class="btn sm" on:click=move |_| ui::run(d.busy, drop_photo())>"Remove photo"</button> })}
                <button type="button" class="btn sm" on:click=move |_| ui::run(d.busy, toggle())>{if v.active { "Hide" } else { "Show" }}</button>
            </span>
        </div>
    }
}

fn edit_room(r: Room) {
    ui::open(format!("Room {}", r.number), move |d| {
        let text = |s: &str| RwSignal::new(s.to_string());
        let (number, kind, rate, sleeps, err) = (text(&r.number), text(&r.kind), text(&r.rate.to_string()), text(&r.capacity.to_string()), text(""));
        let id = r.id.clone();
        let save = move || {
            let id = id.clone();
            async move {
                let row = json!({
                    "number": number.get_untracked().trim(), "type": kind.get_untracked().trim(),
                    "rate": Dec::or_zero(&rate.get_untracked()), "capacity": sleeps.get_untracked().trim().parse::<i64>().unwrap_or(1).max(1),
                });
                match change_room(&id, row).await {
                    Ok(()) => {
                        d.close();
                        ui::toast("Saved");
                    }
                    Err(e) => err.set(e.to_string()),
                }
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                <div class="grid2">
                    {field("Number", "", view! { <input required maxlength="10" bind:value=number/> })}
                    {field("Type", "", view! { <input required maxlength="30" bind:value=kind/> })}
                </div>
                <div class="grid2">
                    {field("Rate per night", "", view! { <input type="number" min="0" step="any" inputmode="decimal" required bind:value=rate/> })}
                    {field("Sleeps", "", view! { <input type="number" min="1" step="1" inputmode="numeric" required bind:value=sleeps/> })}
                </div>
                {problem(err)}
                <div class="row end gap">{ui::buttons(d, "Save")}</div>
            </form>
        }
        .into_any()
    });
}
