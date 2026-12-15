use crate::api;
use crate::js::{day_start, money, time_only, today};
use crate::receipt::{Receipt, receipt_buttons};
use crate::state::app;
use crate::ui::{self, Loader, empty, icon, thead};
use leptos::prelude::*;
use omnitill_core::Dec;
use omnitill_core::date::{add_days, days};
use omnitill_core::model::Sale;
use omnitill_core::rest::Query;
use serde_json::json;

#[component]
pub fn History() -> impl IntoView {
    let a = app();
    let (day, q) = (RwSignal::new(today()), RwSignal::new(String::new()));
    let sales = Loader::<Vec<Sale>>::new();
    Effect::new(move |before: Option<String>| {
        a.sales_tick.track();
        let d = day.get();
        let quiet = before.as_ref() == Some(&d);
        let (from, to) = (day_start(&d), day_start(&add_days(&d, 1)));
        sales.fetch(quiet, async move {
            api::all_rows(Query::on("sales").select("*,sale_items(name,qty,price)").gte("created_at", &from).lt("created_at", &to).order("created_at.desc,id")).await
        });
        d
    });
    let shift = move |n| day.update(|d| *d = add_days(d, n));
    view! {
        <div class="page-h">
            <h1>"Sales"</h1>
            <div class="row gap">
                <button type="button" class="icon-btn" aria-label="Previous day" on:click=move |_| shift(-1)>{icon("back", 20)}</button>
                <input class="date" type="date" aria-label="Day" prop:value=day on:change=move |e| { let v = event_target_value(&e); if days(&v).is_some() { day.set(v) } }/>
                <button type="button" class="icon-btn" aria-label="Next day" on:click=move |_| shift(1)>{icon("arrow", 20)}</button>
            </div>
        </div>
        <div class="toolbar"><input type="search" placeholder="Search receipt, guest, table" aria-label="Search sales" bind:value=q/></div>
        {sales.show("Sales history", move |rows| {
            let rows = StoredValue::new(rows);
            move || {
                let q = q.get().trim().to_lowercase();
                list(rows.with_value(|r| r.iter().filter(|s| q.is_empty() || s.matches(&q)).cloned().collect()))
            }
        })}
    }
}

fn list(rows: Vec<Sale>) -> impl IntoView {
    let paid: Vec<&Sale> = rows.iter().filter(|s| !s.is_void()).collect();
    let (total, n) = (paid.iter().map(|s| s.total).sum::<Dec>(), paid.len());
    view! {
        <div class="stats">
            <div class="stat"><span class="label">"Sales"</span><b class="num">{money(total)}</b></div>
            <div class="stat"><span class="label">"Orders"</span><b class="num">{n}</b></div>
        </div>
        {if rows.is_empty() { empty("No sales", "Nothing recorded for this day.").into_any() } else { view! {
            <div class="card flush scroll-x"><table class="table">
                {thead(&[("Receipt", ""), ("Time", "wide"), ("Type", "wide"), ("Payment", "wide"), ("Total", "r"), ("", "")])}
                <tbody>{rows.into_iter().map(|s| {
                    let kind = if s.table_no.is_empty() { s.channel.label().to_string() } else { format!("{} · {}", s.channel.label(), s.table_no) };
                    view! {
                        <tr>
                            <td><b>{s.no.clone()}</b>{s.is_void().then(|| view! { " "<span class="tag red">"void"</span> })}<div class="phone muted">{format!("{} · {kind} · {}", time_only(&s.created_at), s.method.label())}</div><div class="muted">{s.cashier_name.clone()}</div></td>
                            <td class="num wide">{time_only(&s.created_at)}</td>
                            <td class="wide">{kind.clone()}</td>
                            <td class="wide">{s.method.label()}</td>
                            <td class="r num">{money(s.total)}</td>
                            <td class="r"><button type="button" class="btn sm" on:click=move |_| open(s.clone())>"Open"</button></td>
                        </tr>
                    }
                }).collect_view()}</tbody>
            </table></div>
        }.into_any() }}
    }
}

fn open(s: Sale) {
    ui::open("Receipt", move |d| {
        let node = NodeRef::new();
        let id = s.id.clone();
        let can_void = app().is_manager() && !s.is_void();
        let void = move |_| {
            let id = id.clone();
            ui::ask("Void sale", "Reason (required)", "Void sale", move |why| {
                let id = id.clone();
                ui::run(d.busy, async move {
                    match api::rpc::<()>("void_sale", json!({ "p_id": id, "p_reason": why })).await {
                        Ok(()) => {
                            d.close();
                            ui::toast("Sale voided and stock restored");
                            app().sales_tick.update(|n| *n += 1);
                        }
                        Err(e) => ui::error(e),
                    }
                });
            });
        };
        view! {
            <Receipt sale=s.clone() note=None node/>
            <div class="row end gap wrap">
                {can_void.then(|| view! { <button type="button" class="btn danger" class:busy=d.busy on:click=void>"Void"</button> })}
                {receipt_buttons(d, node, "Close")}
            </div>
        }
        .into_any()
    });
}
