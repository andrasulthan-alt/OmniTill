use crate::api;
use crate::js::{date_time, money, num};
use crate::state::app;
use crate::ui::{self, Loader, choices, empty, field, icon, problem, thead};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::Dec;
use omnitill_core::model::{Ingredient, StockMove};
use omnitill_core::rest::Query;
use serde_json::{Value, json};

#[component]
pub fn Stock() -> impl IntoView {
    let a = app();
    let (q, low, hidden, ready) = (RwSignal::new(String::new()), RwSignal::new(false), RwSignal::new(false), RwSignal::new(false));
    Effect::new(move |_| {
        a.stock_tick.track();
        spawn_local(async move {
            if let Err(e) = api::load_ingredients().await {
                ui::error(e);
            }
            ready.set(true);
        });
    });
    let any_hidden = Memo::new(move |_| a.ingredients.with(|l| l.iter().any(|i| !i.active)));
    let body = move || {
        let all = a.ingredients.get();
        if all.is_empty() {
            return if ready.get() {
                empty("No ingredients", "Add ingredients, then link them to menu items as recipes so stock goes down with each sale.").into_any()
            } else {
                view! { <p class="mono">"Loading"</p> }.into_any()
            };
        }
        let show_hidden = hidden.get() && any_hidden.get();
        let low_n = all.iter().filter(|i| i.active && i.is_low()).count();
        let q = q.get().trim().to_lowercase();
        let list: Vec<_> = all.into_iter().filter(|i| i.active != show_hidden && i.name.to_lowercase().contains(&q) && (!low.get() || i.is_low())).collect();
        view! {
            {(low_n > 0).then(|| view! { <div class="banner warn"><span>{format!("{low_n} ingredient{} at or below the minimum.", if low_n == 1 { " is" } else { "s are" })}</span></div> })}
            {if list.is_empty() { empty("Nothing here", "No ingredient matches.").into_any() } else { view! {
                <div class="card flush scroll-x"><table class="table">
                    {thead(&[("Ingredient", ""), ("In stock", "r"), ("Minimum", "r wide"), ("Cost / unit", "r wide"), ("", "")])}
                    <tbody>{list.into_iter().map(row).collect_view()}</tbody>
                </table></div>
            }.into_any() }}
        }
        .into_any()
    };
    view! {
        <div class="page-h">
            <h1>"Stock"</h1>
            <button type="button" class="btn primary" on:click=|_| edit(None)>{icon("plus", 18)}"New ingredient"</button>
        </div>
        <div class="toolbar">
            <input type="search" placeholder="Search ingredients" aria-label="Search ingredients" bind:value=q/>
            <button type="button" class="chip" aria-pressed=move || low.get().to_string() on:click=move |_| low.update(|l| *l = !*l)>"Low stock only"</button>
            {move || any_hidden.get().then(|| view! { <button type="button" class="chip" aria-pressed=move || hidden.get().to_string() on:click=move |_| hidden.update(|l| *l = !*l)>"Hidden"</button> })}
        </div>
        {body}
    }
}

fn row(i: Ingredient) -> impl IntoView {
    let (adj, hist, ed, show) = (i.clone(), i.clone(), i.clone(), i.id.clone());
    let name = i.name.clone();
    view! {
        <tr>
            <td><b>{i.name.clone()}</b>{i.is_low().then(|| view! { " "<span class="tag red dot">{if i.stock.is_negative() { "negative" } else { "low" }}</span> })}</td>
            <td class="r num">{format!("{} {}", num(i.stock), i.unit)}</td>
            <td class="r num muted wide">{num(i.min_stock)}</td>
            <td class="r num muted wide">{unit_cost(i.unit_cost)}</td>
            <td class="r"><div class="actions">
                {if i.active { view! {
                    <button type="button" class="btn sm" on:click=move |_| adjust(adj.clone())>"Adjust"</button>
                    <button type="button" class="icon-btn" aria-label=format!("History of {name}") title="History" on:click=move |_| history(hist.clone())>{icon("list", 18)}</button>
                    <button type="button" class="icon-btn" aria-label=format!("Edit {name}") on:click=move |_| edit(Some(ed.clone()))>{icon("edit", 18)}</button>
                }.into_any() } else { view! {
                    <button type="button" class="btn sm" on:click=move |_| { let id = show.clone(); spawn_local(async move { set_active(&id, true).await }) }>"Use again"</button>
                }.into_any() }}
            </div></td>
        </tr>
    }
}

/// A gram can cost less than one whole rupiah, so small costs show their decimals.
fn unit_cost(v: Dec) -> String {
    if v.round(0) == v { money(v) } else { num(v) }
}

async fn set_active(id: &str, active: bool) {
    match api::update(Query::on("ingredients").eq("id", id), json!({ "active": active })).await {
        Ok(()) => {
            let _ = api::load_ingredients().await;
            ui::toast(if active { "Ingredient is back" } else { "Ingredient hidden" });
        }
        Err(e) => ui::error(e),
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Purchase,
    Waste,
    Adjust,
}

fn adjust(i: Ingredient) {
    ui::open("Adjust stock", move |d| {
        let kind = RwSignal::new(Kind::Purchase);
        let [qty, cost, note, err] = std::array::from_fn(|_| RwSignal::new(String::new()));
        let (id, unit, now) = (i.id.clone(), i.unit.clone(), format!("{}: {} {} now", i.name, num(i.stock), i.unit));
        let save = move || {
            let id = id.clone();
            async move {
                let Some(n) = Dec::parse(&qty.get_untracked()).filter(|n| !n.is_negative()) else { return err.set("Type a quantity.".into()) };
                let (k, new_cost) = match kind.get_untracked() {
                    Kind::Purchase => ("purchase", Dec::parse(&cost.get_untracked())),
                    Kind::Waste => ("waste", None),
                    Kind::Adjust => ("adjust", None),
                };
                match api::rpc::<Value>("stock_adjust", json!({ "p_ingredient": id, "p_kind": k, "p_qty": n, "p_note": note.get_untracked().trim(), "p_unit_cost": new_cost }))
                    .await
                {
                    Ok(_) => {
                        let _ = api::load_ingredients().await;
                        d.close();
                        ui::toast("Stock updated");
                    }
                    Err(e) => err.set(e.to_string()),
                }
            }
        };
        let counted = move || kind.get() == Kind::Adjust;
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                <p class="muted num">{now}</p>
                <div class="mb">{choices("What happened", "seg", vec![(Kind::Purchase, "Delivery".into()), (Kind::Waste, "Waste".into()), (Kind::Adjust, "Stock count".into())], move || kind.get(), move |k| kind.set(k))}</div>
                <label class="field">
                    <span>{move || format!("{} ({unit})", if counted() { "Counted quantity" } else { "Quantity" })}</span>
                    <input type="number" min="0" step="any" inputmode="decimal" required bind:value=qty/>
                    {move || counted().then(|| view! { <small>"Stock is set to this number. The difference is recorded."</small> })}
                </label>
                {move || (kind.get() == Kind::Purchase).then(|| field("New cost per unit", "", view! { <input type="number" min="0" step="any" inputmode="decimal" placeholder="optional" bind:value=cost/> }))}
                {field("Note", "", view! { <input maxlength="200" placeholder="optional" bind:value=note/> })}
                {problem(err)}
                <div class="row end gap">{ui::buttons(d, "Save")}</div>
            </form>
        }
        .into_any()
    });
}

fn history(i: Ingredient) {
    ui::open_wide(format!("History · {}", i.name), move |_| {
        let l = Loader::<Vec<StockMove>>::new();
        let id = i.id.clone();
        l.fetch(false, async move { api::rows(Query::on("stock_moves").select("*").eq("ingredient_id", &id).order("created_at.desc").page(100, 0)).await });
        l.show("Stock history", |rows| {
            if rows.is_empty() {
                return view! { <div class="empty">"No movements yet."</div> }.into_any();
            }
            view! {
                <div class="scroll-x"><table class="table">
                    {thead(&[("When", ""), ("Type", ""), ("Change", "r"), ("Balance", "r"), ("Note", "")])}
                    <tbody>{rows.into_iter().map(|r| view! {
                        <tr>
                            <td class="num">{date_time(&r.created_at)}</td>
                            <td><span class="tag">{r.kind}</span></td>
                            <td class="r num">{format!("{}{}", if r.qty.is_positive() { "+" } else { "" }, num(r.qty))}</td>
                            <td class="r num">{num(r.balance_after)}</td>
                            <td class="muted">{r.note}</td>
                        </tr>
                    }).collect_view()}</tbody>
                </table></div>
            }
            .into_any()
        })
        .into_any()
    });
}

fn edit(i: Option<Ingredient>) {
    ui::open(if i.is_some() { "Edit ingredient" } else { "New ingredient" }, move |d| {
        let is_new = i.is_none();
        let i = i.clone().unwrap_or_else(|| Ingredient { unit: "pcs".into(), ..Default::default() });
        let text = |s: String| RwSignal::new(s);
        let (name, unit, stock) = (text(i.name.clone()), text(i.unit.clone()), text(i.stock.to_string()));
        let (min, cost, err) = (text(i.min_stock.to_string()), text(i.unit_cost.to_string()), text(String::new()));
        let (id, hide) = (i.id.clone(), i.id.clone());
        let save = move || {
            let id = id.clone();
            async move {
                let n = |s: RwSignal<String>| Dec::or_zero(&s.get_untracked());
                let mut row = json!({ "name": name.get_untracked().trim(), "unit": unit.get_untracked().trim(), "min_stock": n(min), "unit_cost": n(cost) });
                let done = if is_new {
                    row["stock"] = json!(n(stock));
                    api::insert("ingredients", row).await.map(|_| ())
                } else {
                    api::update(Query::on("ingredients").eq("id", &id), row).await
                };
                match done {
                    Ok(()) => {
                        let _ = api::load_ingredients().await;
                        d.close();
                        ui::toast("Saved");
                    }
                    Err(e) => err.set(e.to_string()),
                }
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                {field("Name", "", view! { <input required maxlength="80" bind:value=name/> })}
                <div class="grid2">
                    {field("Unit", "", view! { <input required maxlength="12" bind:value=unit/> })}
                    {field(if is_new { "Opening stock" } else { "Stock (use Adjust to change)" }, "", view! { <input type="number" step="any" inputmode="decimal" disabled=!is_new bind:value=stock/> })}
                </div>
                <div class="grid2">
                    {field("Minimum", "", view! { <input type="number" min="0" step="any" inputmode="decimal" bind:value=min/> })}
                    {field("Cost per unit", "", view! { <input type="number" min="0" step="any" inputmode="decimal" bind:value=cost/> })}
                </div>
                {problem(err)}
                <div class="row end gap">
                    {(!is_new).then(|| view! {
                        <button type="button" class="btn danger" on:click=move |_| { let id = hide.clone(); ui::run(d.busy, async move { set_active(&id, false).await; d.close() }) }>"Hide"</button>
                    })}
                    {ui::buttons(d, "Save")}
                </div>
            </form>
        }
        .into_any()
    });
}
