//! The frame around every screen: navigation, sync status, routes.

use crate::state::app;
use crate::ui::{self, Dialog, Logo, icon};
use crate::{db, js, live, lock, views};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::date::iso_utc;
use omnitill_core::model::Role;
use omnitill_core::queue::Waiting;

struct Route {
    id: &'static str,
    label: &'static str,
    icon: &'static str,
    /// The lowest role that may open it.
    from: Role,
    /// Behind "More" on a phone.
    more: bool,
}

const ROUTES: [Route; 8] = [
    Route { id: "sell", label: "Sell", icon: "sale", from: Role::Cashier, more: false },
    Route { id: "hotel", label: "Hotel", icon: "bed", from: Role::Cashier, more: false },
    Route { id: "stock", label: "Stock", icon: "box", from: Role::Manager, more: false },
    Route { id: "reports", label: "Reports", icon: "chart", from: Role::Manager, more: false },
    Route { id: "menu", label: "Menu", icon: "menu", from: Role::Manager, more: true },
    Route { id: "history", label: "Sales", icon: "receipt", from: Role::Cashier, more: true },
    Route { id: "staff", label: "Staff", icon: "users", from: Role::Admin, more: true },
    Route { id: "settings", label: "Settings", icon: "gear", from: Role::Cashier, more: true },
];

fn allowed(r: &Route) -> bool {
    let role = app().role();
    let ok = match r.from {
        Role::Admin => role == Role::Admin,
        Role::Manager => role.is_manager(),
        _ => role != Role::Pending,
    };
    ok && (r.id != "hotel" || app().business.with(|b| b.hotel_enabled))
}

pub fn read_route() {
    let hash = js::win().location().hash().unwrap_or_default();
    crate::state::put(app().route, hash.trim_start_matches(['#', '/']).split('/').next().unwrap_or_default().to_string());
}

#[component]
pub fn Shell() -> impl IntoView {
    let a = app();
    let shown = Memo::new(move |_| {
        let want = a.route.get();
        if want == "more" || ROUTES.iter().any(|r| r.id == want && allowed(r)) { want } else { "sell".into() }
    });
    Effect::new(move |_| {
        shown.track();
        a.cart_open.set(false);
        js::win().scroll_to_with_x_and_y(0.0, 0.0);
    });
    let current = move |id: &'static str| move || shown.with(|s| s == id).then_some("page");
    view! {
        <div class="shell">
            <nav class="nav" aria-label="Main">
                {ROUTES.iter().map(|r| view! {
                    {move || allowed(r).then(|| view! {
                        <a href=format!("#/{}", r.id) class:sec=r.more aria-current=current(r.id)>{icon(r.icon, 22)}<span>{r.label}</span></a>
                    })}
                }).collect_view()}
                <a href="#/more" class="more-only" aria-current=current("more")>{icon("list", 22)}<span>"More"</span></a>
            </nav>
            <div class="col-main">
                <header class="top">
                    <Logo/>
                    <span class="grow"></span>
                    <Status/>
                    {move || a.pin_set.get().then(|| view! {
                        <button type="button" class="icon-btn" aria-label="Lock now" on:click=|_| lock::lock_now()>{icon("lock", 20)}</button>
                    })}
                </header>
                <main id="view">
                    {move || match shown.get().as_str() {
                        "hotel" => view! { <views::hotel::Hotel/> }.into_any(),
                        "stock" => view! { <views::stock::Stock/> }.into_any(),
                        "reports" => view! { <views::reports::Reports/> }.into_any(),
                        "menu" => view! { <views::menu::Menu/> }.into_any(),
                        "history" => view! { <views::history::History/> }.into_any(),
                        "staff" => view! { <views::staff::Staff/> }.into_any(),
                        "settings" => view! { <views::settings::Settings/> }.into_any(),
                        "more" => view! { <More/> }.into_any(),
                        _ => view! { <views::sell::Sell/> }.into_any(),
                    }}
                </main>
            </div>
        </div>
    }
}

#[component]
fn More() -> impl IntoView {
    view! {
        <div class="page-h"><h1>"More"</h1></div>
        <div class="card flush">
            {move || ROUTES.iter().filter(|r| r.more && allowed(r)).map(|r| view! {
                <a class="list-item" href=format!("#/{}", r.id)><span class="row gap">{icon(r.icon, 20)}{r.label}</span>{icon("arrow", 18)}</a>
            }).collect_view()}
        </div>
    }
}

// ---- sync status --------------------------------------------------------------------------------

#[component]
fn Status() -> impl IntoView {
    let a = app();
    let text = move || {
        let (w, online) = (a.waiting.get(), a.online.get());
        match (w.rejected, online, w.mine) {
            (1.., _, _) => format!("{} need attention", w.rejected),
            (_, false, 0) => "Offline".into(),
            (_, false, n) => format!("Offline · {n} queued"),
            (_, true, 0) => "Online".into(),
            (_, true, n) => format!("Syncing {n}"),
        }
    };
    let off = move || !a.online.get() || a.waiting.with(|w| w.rejected > 0);
    view! { <button type="button" class="status" class:off=off aria-label=move || format!("Sync status: {}", text()) on:click=|_| ui::open("Sync", sync_panel)><i></i>{text}</button> }
}

fn sync_panel(d: Dialog) -> AnyView {
    let a = app();
    let refused = RwSignal::new(Vec::<Waiting>::new());
    let reload = move || {
        spawn_local(async move {
            let uid = app().uid();
            live::count().await;
            refused.set(db::sales().await.into_iter().filter(|w| w.rejected.is_some() && w.belongs_to(&uid)).collect());
        })
    };
    reload();
    let sync = move || async move {
        live::flush().await;
        if let Err(e) = live::refresh().await {
            ui::error(e);
        }
        reload();
    };
    let last = move || match a.last_sync.get() {
        0.0 => "—".into(),
        ms => js::date_time(&iso_utc(ms as i64)),
    };
    view! {
        <div class="list-item"><span>"Connection"</span><span class="tag dot" class:red=move || !a.online.get()>{move || if a.online.get() { "Online" } else { "Offline" }}</span></div>
        <div class="list-item"><span>"Waiting to send"</span><b class="num">{move || a.waiting.get().mine}</b></div>
        {move || (a.waiting.get().others > 0).then(|| view! {
            <div class="list-item">
                <span>"From another account"<div class="muted">"Sent when that person signs in on this device."</div></span>
                <b class="num">{a.waiting.get().others}</b>
            </div>
        })}
        <div class="list-item"><span>"Last sync"</span><span class="muted">{last}</span></div>
        {move || refused.with(|r| !r.is_empty()).then(|| view! { <div class="sep"></div><h3 class="label">"Refused by the server"</h3> })}
        <For each=move || refused.get() key=|w| w.id.clone() let:w>
            {
                let (id, gone) = (w.id.clone(), w.id.clone());
                view! {
                    <div class="card mt">
                        <div class="row between"><b>{w.no}</b><span class="muted num">{js::date_time(&iso_utc(w.created as i64))}</span></div>
                        <p class="form-err">{w.rejected}</p>
                        <div class="row gap">
                            <button type="button" class="btn sm" on:click=move |_| { let id = id.clone(); ui::run(d.busy, async move { live::retry(&id).await; reload() }) }>"Try again"</button>
                            <button type="button" class="btn sm danger" on:click=move |_| {
                                let id = gone.clone();
                                ui::confirm("Discard this sale?", "The sale will be removed from this device and never reach the database.", "Discard", move || {
                                    let id = id.clone();
                                    spawn_local(async move { let _ = db::remove_sale(&id).await; reload() });
                                });
                            }>"Discard"</button>
                        </div>
                    </div>
                }
            }
        </For>
        <div class="row end"><button type="button" class="btn" class:busy=d.busy prop:disabled=d.busy on:click=move |_| ui::run(d.busy, sync())>{icon("refresh", 16)}"Sync now"</button></div>
    }
    .into_any()
}
