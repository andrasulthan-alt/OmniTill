use crate::api;
use crate::js::{self, day_month, day_start, money, num, today};
use crate::state::app;
use crate::ui::{self, Loader, choices, empty, field, icon, problem, thead};
use leptos::prelude::*;
use omnitill_core::Dec;
use omnitill_core::date::{add_days, days, month_start};
use omnitill_core::model::{Expense, Report, ReportRow, Sale};
use omnitill_core::rest::Query;
use omnitill_core::text::{csv, plural};
use serde_json::json;

#[derive(Clone, Copy, PartialEq)]
enum Range {
    Today,
    Week,
    Days30,
    Month,
    Custom,
}

impl Range {
    fn dates(self) -> (String, String) {
        let t = today();
        let from = match self {
            Range::Week => add_days(&t, -6),
            Range::Days30 => add_days(&t, -29),
            Range::Month => month_start(&t),
            _ => t.clone(),
        };
        (from, t)
    }
}

type Data = (Report, Vec<Expense>);

#[component]
pub fn Reports() -> impl IntoView {
    let a = app();
    let range = RwSignal::new(Range::Today);
    let dates = RwSignal::new(Range::Today.dates());
    let again = RwSignal::new(0u32);
    let data = Loader::<Data>::new();
    let good = move |(f, t): &(String, String)| days(f).is_some() && days(t).is_some() && f <= t;
    Effect::new(move |before: Option<(String, String)>| {
        a.sales_tick.track();
        again.track();
        let d = dates.get();
        if good(&d) {
            let (from, to) = d.clone();
            data.fetch(before.as_ref() == Some(&d), async move {
                futures::try_join!(
                    api::rpc::<Report>("report_summary", json!({ "p_from": from, "p_to": to })),
                    api::all_rows::<Expense>(Query::on("expenses").select("*").gte("spent_on", &from).lte("spent_on", &to).order("spent_on.desc,id")),
                )
            });
        }
        d
    });
    let busy = RwSignal::new(false);
    let pick = move |r: Range| {
        range.set(r);
        dates.set(r.dates());
    };
    let date = move |label: &'static str, get: fn(&(String, String)) -> &String, set: fn(&mut (String, String), String)| {
        view! {
            <input class="date" type="date" aria-label=label prop:value=move || dates.with(|d| get(d).clone())
                on:change=move |e| { range.set(Range::Custom); dates.update(|d| set(d, event_target_value(&e))) }/>
        }
    };
    view! {
        <div class="page-h">
            <h1>"Reports"</h1>
            <div class="row gap">
                <button type="button" class="btn" on:click=move |_| add_expense(again)>"Add expense"</button>
                <button type="button" class="btn" class:busy=busy on:click=move |_| if dates.with_untracked(good) { ui::run(busy, export(dates.get_untracked())) }>"Export CSV"</button>
            </div>
        </div>
        <div class="toolbar">
            {choices("Range", "seg", vec![(Range::Today, "Today".into()), (Range::Week, "7 days".into()), (Range::Days30, "30 days".into()), (Range::Month, "This month".into())], move || range.get(), pick)}
            {date("From", |d| &d.0, |d, v| d.0 = v)}
            {date("To", |d| &d.1, |d, v| d.1 = v)}
        </div>
        {move || if dates.with(good) {
            data.show("Reports", move |(r, e)| report(r, e, again)).into_any()
        } else {
            view! { <p class="form-err">"Choose a valid date range."</p> }.into_any()
        }}
    }
}

fn report(r: Report, expenses: Vec<Expense>, again: RwSignal<u32>) -> impl IntoView {
    let stat = |l: &'static str, v: String, bad: bool| view! { <div class="stat"><span class="label">{l}</span><b class="num" class:red=bad>{v}</b></div> };
    let max = r.by_day.iter().map(|d| d.total).max().unwrap_or_default();
    view! {
        <div class="stats">
            {stat("Revenue", money(r.revenue), false)}
            {stat("Orders", num(Dec::int(r.totals.orders)), false)}
            {stat("Average order", money(r.totals.total.divided_by(r.totals.orders)), false)}
            {stat("Cost of goods", money(r.cogs), false)}
            {stat("Expenses", money(r.expenses), false)}
            {stat("Profit", money(r.profit), r.profit.is_negative())}
        </div>
        {(!r.room_revenue.is_zero()).then(|| view! { <p class="muted">{format!("Revenue includes {} from room nights (checked out in this period).", money(r.room_revenue))}</p> })}
        {(r.low_stock > 0).then(|| view! {
            <div class="banner warn"><span>{format!("{} low on stock.", plural(r.low_stock, "ingredient", "ingredients"))}</span><a class="btn sm" href="#/stock">"Open stock"</a></div>
        })}
        <div class="card">
            <h3>"Sales by day"</h3>
            {if r.by_day.is_empty() { view! { <p class="muted">"No sales in this period."</p> }.into_any() } else { view! {
                <div class="bars" role="img" aria-label="Sales by day">
                    {r.by_day.iter().map(|d| view! {
                        <div><i title=format!("{}: {}", d.day, money(d.total)) style:height=format!("calc((100% - 20px) * {:.3})", share(d.total, max).max(2.0) / 100.0)></i><small>{day_month(&d.day)}</small></div>
                    }).collect_view()}
                </div>
            }.into_any() }}
        </div>
        <div class="grid2 cards">
            <div class="card"><h3>"Top items"</h3>{bars(r.top_products, |r| r.name.clone(), |r| r.qty, |r| format!("{} sold", num(r.qty)))}</div>
            <div class="card">
                <h3>"Payment methods"</h3>{bars(r.by_method, |r| r.method.label().into(), |r| r.total, |r| money(r.total))}
                <div class="sep"></div>
                <h3>"Order types"</h3>{bars(r.by_channel, |r| r.channel.label().into(), |r| r.total, |r| money(r.total))}
            </div>
        </div>
        <h3 class="label mb">"Expenses"</h3>
        {expense_table(expenses, again)}
    }
}

fn share(v: Dec, max: Dec) -> f64 {
    if max.is_positive() { (v.to_f64() / max.to_f64() * 100.0).max(0.0) } else { 0.0 }
}

fn bars(rows: Vec<ReportRow>, label: fn(&ReportRow) -> String, value: fn(&ReportRow) -> Dec, text: fn(&ReportRow) -> String) -> impl IntoView {
    if rows.is_empty() {
        return view! { <p class="muted">"No data"</p> }.into_any();
    }
    let max = rows.iter().map(value).max().unwrap_or_default();
    rows.iter()
        .map(|r| {
            view! {
                <div class="col bar">
                    <div class="row between"><span>{label(r)}</span><b class="num">{text(r)}</b></div>
                    <div class="hbar"><i style:width=format!("{:.1}%", share(value(r), max))></i></div>
                </div>
            }
        })
        .collect_view()
        .into_any()
}

fn expense_table(rows: Vec<Expense>, again: RwSignal<u32>) -> impl IntoView {
    if rows.is_empty() {
        return empty("None", "No expenses recorded in this period.").into_any();
    }
    view! {
        <div class="card flush scroll-x"><table class="table">
            {thead(&[("Date", ""), ("Category", ""), ("Note", "wide"), ("Amount", "r"), ("", "")])}
            <tbody>{rows.into_iter().map(|x| {
                let (id, what) = (x.id.clone(), format!("{}: {}", x.category, money(x.amount)));
                let remove = move |_| {
                    let id = id.clone();
                    ui::confirm("Delete expense?", what.clone(), "Delete", move || {
                        let q = Query::on("expenses").eq("id", &id);
                        leptos::task::spawn_local(async move {
                            match api::delete(q).await {
                                Ok(()) => again.update(|n| *n += 1),
                                Err(e) => ui::error(e),
                            }
                        });
                    });
                };
                view! {
                    <tr>
                        <td class="num">{day_month(&x.spent_on)}</td><td>{x.category}<div class="phone muted">{x.note.clone()}</div></td><td class="muted wide">{x.note}</td><td class="r num">{money(x.amount)}</td>
                        <td class="r"><button type="button" class="icon-btn" aria-label="Delete expense" on:click=remove>{icon("trash", 18)}</button></td>
                    </tr>
                }
            }).collect_view()}</tbody>
        </table></div>
    }
    .into_any()
}

fn add_expense(again: RwSignal<u32>) {
    ui::open("Add expense", move |d| {
        let text = |s: &str| RwSignal::new(s.to_string());
        let (date, cat, amount, note, err) = (text(&today()), text("Supplies"), text(""), text(""), text(""));
        let save = move || async move {
            let Some(n) = Dec::parse(&amount.get_untracked()).filter(|n| n.is_positive()) else { return err.set("Type an amount above zero.".into()) };
            match api::insert("expenses", json!({ "spent_on": date.get_untracked(), "category": cat.get_untracked().trim(), "amount": n, "note": note.get_untracked().trim() }))
                .await
            {
                Ok(_) => {
                    d.close();
                    ui::toast("Expense saved");
                    again.update(|n| *n += 1);
                }
                Err(e) => err.set(e.to_string()),
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                <div class="grid2">
                    {field("Date", "", view! { <input type="date" required bind:value=date/> })}
                    {field("Amount", "", view! { <input type="number" min="0" step="any" inputmode="decimal" required bind:value=amount/> })}
                </div>
                {field("Category", "", view! { <input required maxlength="40" list="exp-cats" bind:value=cat/> })}
                <datalist id="exp-cats">
                    {["Supplies", "Rent", "Salaries", "Utilities", "Maintenance", "Marketing", "Other"].map(|x| view! { <option value=x></option> }).collect_view()}
                </datalist>
                {field("Note", "", view! { <input maxlength="200" bind:value=note/> })}
                {problem(err)}
                <div class="row end gap">{ui::buttons(d, "Save")}</div>
            </form>
        }
        .into_any()
    });
}

async fn export((from, to): (String, String)) {
    let q = Query::on("sales").select("*,sale_items(name,qty,price)").gte("created_at", &day_start(&from)).lt("created_at", &day_start(&add_days(&to, 1))).order("created_at,id");
    let rows: Vec<Sale> = match api::all_rows(q).await {
        Ok(r) => r,
        Err(e) => return ui::error(e),
    };
    let head = ["receipt", "date_time", "type", "table", "guest", "payment", "subtotal", "discount", "service", "tax", "total", "status", "cashier", "items"];
    let n = rows.len();
    let lines = rows.into_iter().map(|s| {
        let items = s.sale_items.iter().map(|i| format!("{}x {}", i.qty, i.name)).collect::<Vec<_>>().join("; ");
        let money = [s.subtotal, s.discount, s.service, s.tax, s.total].map(|d| d.to_string());
        [s.no, js::stamp(&s.created_at), s.channel.label().into(), s.table_no, s.guest_name, s.method.label().into()]
            .into_iter()
            .chain(money)
            .chain([s.status, s.cashier_name, items])
            .collect()
    });
    // The mark in front tells Excel the file is UTF-8.
    let text = format!("\u{feff}{}", csv(std::iter::once(head.map(String::from).to_vec()).chain(lines)));
    if js::save_file(&format!("omnitill-sales-{from}_{to}.csv"), "text/csv", &text) {
        ui::toast(format!("{} exported", plural(n as i64, "sale", "sales")));
    } else {
        ui::error("The file could not be saved on this device.");
    }
}
