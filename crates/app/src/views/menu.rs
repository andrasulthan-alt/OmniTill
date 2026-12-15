use crate::api;
use crate::js::money;
use crate::photo::{PhotoField, PhotoState, photo};
use crate::state::app;
use crate::ui::{self, Load, Loader, empty, field, icon, problem, thead};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::Dec;
use omnitill_core::error::Error;
use omnitill_core::model::{Area, Category, Product, RecipeRow};
use omnitill_core::rest::Query;
use omnitill_core::text::category_id;
use serde_json::{Value, json};
use std::collections::BTreeMap;

#[component]
pub fn Menu() -> impl IntoView {
    let a = app();
    let cat = RwSignal::new(None::<String>);
    let q = RwSignal::new(String::new());
    spawn_local(async { drop(api::load_ingredients().await) });
    let cats = Memo::new(move |_| {
        let mut l = a.categories.get();
        l.sort_by_key(|c| (c.area == Area::Hotel, c.sort));
        l
    });
    let chosen = Memo::new(move |_| cat.get().filter(|id| cats.with(|c| c.iter().any(|c| &c.id == id))));
    let table = move || {
        let (chosen, q) = (chosen.get(), q.get().trim().to_lowercase());
        let list: Vec<Product> =
            a.products.with(|p| p.iter().filter(|p| chosen.as_ref().is_none_or(|c| *c == p.category_id) && p.name.to_lowercase().contains(&q)).cloned().collect());
        if list.is_empty() {
            return empty("Empty", "No items here yet.").into_any();
        }
        view! {
            <div class="card flush scroll-x"><table class="table">
                {thead(&[("Item", ""), ("Category", "wide"), ("Price", "r"), ("Status", "wide"), ("", "")])}
                <tbody>{list.into_iter().map(|p| {
                    let name = cats.with(|c| c.iter().find(|c| c.id == p.category_id).map(|c| c.name.clone()).unwrap_or_default());
                    let edit = p.clone();
                    view! {
                        <tr>
                            <td><span class="row gap">{photo(&p.image_url, "", "mini")}<span>
                                <b>{p.name}{p.popular.then(|| view! { <span class="red">" •"</span> })}</b>
                                <div class="phone muted">{if p.active { name.clone() } else { format!("{name} · hidden") }}</div>
                            </span></span></td>
                            <td class="muted wide">{name}</td>
                            <td class="r num">{money(p.price)}</td>
                            <td class="wide"><span class="tag dot" class:red=!p.active>{if p.active { "On menu" } else { "Hidden" }}</span></td>
                            <td class="r"><button type="button" class="btn sm" on:click=move |_| edit_product(Some(edit.clone()), None)>"Edit"</button></td>
                        </tr>
                    }
                }).collect_view()}</tbody>
            </table></div>
        }
        .into_any()
    };
    view! {
        <div class="page-h">
            <h1>"Menu"</h1>
            <div class="row gap">
                <button type="button" class="btn" on:click=|_| edit_category(None)>"New category"</button>
                <button type="button" class="btn primary" on:click=move |_| edit_product(None, chosen.get_untracked())>{icon("plus", 18)}"New item"</button>
            </div>
        </div>
        <div class="toolbar"><input type="search" placeholder="Search menu" aria-label="Search menu" bind:value=q/></div>
        <div class="tabs">
            <button type="button" class="chip" aria-pressed=move || chosen.with(Option::is_none).to_string() on:click=move |_| cat.set(None)>"All"</button>
            {move || cats.get().into_iter().map(|c| {
                let (id, pick) = (c.id.clone(), c.id);
                view! { <button type="button" class="chip" aria-pressed=move || chosen.with(|x| x.as_ref() == Some(&id)).to_string() on:click=move |_| cat.set(Some(pick.clone()))>{c.name}</button> }
            }).collect_view()}
        </div>
        {move || chosen.get().map(|id| view! {
            <p><button type="button" class="btn sm" on:click=move |_| edit_category(cats.with_untracked(|c| c.iter().find(|c| c.id == id).cloned()))>"Edit this category"</button></p>
        })}
        {table}
    }
}

fn edit_category(c: Option<Category>) {
    ui::open(if c.is_some() { "Edit category" } else { "New category" }, move |d| {
        let is_new = c.is_none();
        let c = c.clone().unwrap_or_default();
        let (name, area, sort, err) = (RwSignal::new(c.name.clone()), RwSignal::new(c.area), RwSignal::new(c.sort.to_string()), RwSignal::new(String::new()));
        let finish = move |r: Result<(), Error>, said: &'static str| async move {
            match r {
                Ok(()) => {
                    let _ = api::load_catalog().await;
                    d.close();
                    ui::toast(said);
                }
                Err(e) if e.code() == "23503" => err.set("This category still has items. Move them to another category first.".into()),
                Err(e) => err.set(e.to_string()),
            }
        };
        let (id, del) = (c.id.clone(), c.id.clone());
        let save = move || {
            let id = id.clone();
            async move {
                let name = name.get_untracked().trim().to_string();
                let mut row = json!({ "name": name, "area": area.get_untracked(), "sort": sort.get_untracked().trim().parse::<i64>().unwrap_or(0) });
                let done = if is_new {
                    let new_id = app().categories.with_untracked(|c| category_id(&name, &c.iter().map(|c| c.id.as_str()).collect::<Vec<_>>()));
                    row["id"] = json!(new_id);
                    api::insert("categories", row).await.map(|_| ())
                } else {
                    api::update(Query::on("categories").eq("id", &id), row).await
                };
                finish(done, "Saved").await;
            }
        };
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                {field("Name", "", view! { <input required maxlength="40" bind:value=name/> })}
                <div class="grid2">
                    {field("Area", "", view! {
                        <select on:change=move |e| area.set(if event_target_value(&e) == "hotel" { Area::Hotel } else { Area::Cafe })>
                            <option value="cafe" selected=c.area == Area::Cafe>{Area::Cafe.label()}</option>
                            <option value="hotel" selected=c.area == Area::Hotel>{Area::Hotel.label()}</option>
                        </select>
                    })}
                    {field("Order", "", view! { <input type="number" step="1" bind:value=sort/> })}
                </div>
                {problem(err)}
                <div class="row end gap">
                    {(!is_new).then(|| view! {
                        <button type="button" class="btn danger" on:click=move |_| { let q = Query::on("categories").eq("id", &del); ui::run(d.busy, async move { finish(api::delete(q).await, "Category deleted").await }) }>"Delete"</button>
                    })}
                    {ui::buttons(d, "Save")}
                </div>
            </form>
        }
        .into_any()
    });
}

#[derive(Clone)]
struct RecipeLine {
    key: u32,
    ingredient: RwSignal<String>,
    qty: RwSignal<String>,
}

fn edit_product(p: Option<Product>, in_category: Option<String>) {
    if app().categories.with_untracked(Vec::is_empty) {
        return ui::error("Create a category first");
    }
    ui::open_wide(if p.is_some() { "Edit item" } else { "New item" }, move |d| {
        let a = app();
        let is_new = p.is_none();
        let p = p.clone().unwrap_or_else(|| Product {
            category_id: in_category.clone().unwrap_or_else(|| a.categories.with_untracked(|c| c[0].id.clone())),
            active: true,
            ..Default::default()
        });
        let (name, cat, err) = (RwSignal::new(p.name.clone()), RwSignal::new(p.category_id.clone()), RwSignal::new(String::new()));
        let price = RwSignal::new(if is_new { String::new() } else { p.price.to_string() });
        let (popular, active) = (RwSignal::new(p.popular), RwSignal::new(p.active));
        let pic = PhotoState::new(&p.image_url);

        // The recipe is saved only if it was read, so a lost connection can never empty it.
        let recipe = RwSignal::new(Vec::<RecipeLine>::new());
        let read = Loader::<Vec<RecipeRow>>::new();
        let line = move |id: String, qty: String| {
            let key = recipe.with_untracked(|r| r.iter().map(|l| l.key + 1).max().unwrap_or(0));
            recipe.update(|r| r.push(RecipeLine { key, ingredient: RwSignal::new(id), qty: RwSignal::new(qty) }));
        };
        let id = p.id.clone();
        read.fetch(false, async move { if is_new { Ok(vec![]) } else { api::rows(Query::on("recipes").select("ingredient_id,qty").eq("product_id", &id)).await } });
        Effect::new(move |_| {
            if let Load::Ready(rows) = read.data.get() {
                rows.into_iter().for_each(|r| line(r.ingredient_id, r.qty.to_string()));
            }
        });

        let id = p.id.clone();
        let save = move || {
            let mut id = id.clone();
            async move {
                let Some(price) = Dec::parse(&price.get_untracked()).filter(|p| !p.is_negative()) else { return err.set("Type a price.".into()) };
                let mut wanted = BTreeMap::<String, Dec>::new();
                for l in recipe.get_untracked() {
                    let (i, q) = (l.ingredient.get_untracked(), Dec::or_zero(&l.qty.get_untracked()));
                    if !i.is_empty() && q.is_positive() {
                        *wanted.entry(i).or_default() += q;
                    }
                }
                let have_recipe = read.data.with_untracked(|d| matches!(d, Load::Ready(_)));
                let done = async {
                    let mut row = json!({ "name": name.get_untracked().trim(), "category_id": cat.get_untracked(), "price": price, "popular": popular.get_untracked(), "active": active.get_untracked() });
                    if is_new && id.is_empty() {
                        id = api::insert("products", row).await?;
                        if let Some(url) = pic.upload("products", &id).await? {
                            api::update(Query::on("products").eq("id", &id), json!({ "image_url": url })).await?;
                        }
                    } else {
                        let url = pic.upload("products", &id).await?;
                        let changed = url.is_some();
                        if let Some(url) = url {
                            row["image_url"] = json!(url);
                        }
                        api::update(Query::on("products").eq("id", &id), row).await?;
                        if changed {
                            pic.tidy_up();
                        }
                    }
                    if have_recipe {
                        let rows: Vec<Value> = wanted.iter().map(|(i, q)| json!({ "product_id": id, "ingredient_id": i, "qty": q })).collect();
                        let keep: Vec<String> = wanted.into_keys().collect();
                        let mut old = Query::on("recipes").eq("product_id", &id);
                        if !rows.is_empty() {
                            api::upsert("recipes", json!(rows)).await?;
                            old = old.none_of("ingredient_id", &keep);
                        }
                        api::delete(old).await?;
                    }
                    Ok::<_, Error>(())
                };
                match done.await {
                    Ok(()) => {
                        let _ = api::load_catalog().await;
                        d.close();
                        ui::toast("Saved");
                    }
                    Err(e) => {
                        let _ = api::load_catalog().await;
                        err.set(e.to_string());
                    }
                }
            }
        };
        let cats = a.categories.get_untracked();
        view! {
            <form on:submit=move |e| { e.prevent_default(); err.set(String::new()); ui::run(d.busy, save()) }>
                {field("Name", "", view! { <input required maxlength="80" bind:value=name/> })}
                <div class="grid2">
                    {field("Category", "", view! {
                        <select required on:change=move |e| cat.set(event_target_value(&e))>
                            {cats.into_iter().map(|c| view! { <option value=c.id.clone() selected=c.id == p.category_id>{format!("{} ({})", c.name, c.area.label())}</option> }).collect_view()}
                        </select>
                    })}
                    {field("Price", "", view! { <input type="number" min="0" step="any" inputmode="decimal" required bind:value=price/> })}
                </div>
                <PhotoField state=pic/>
                <label class="row gap check"><input type="checkbox" bind:checked=popular/><span>"Popular (shown first)"</span></label>
                <label class="row gap check"><input type="checkbox" bind:checked=active/><span>"On the menu"</span></label>
                <div class="sep"></div>
                <h3 class="label mb">"Recipe (taken from stock per sale)"</h3>
                {read.show("The recipe", move |_| recipe_view(recipe, line))}
                {problem(err)}
                <div class="row end gap">{ui::buttons(d, "Save")}</div>
            </form>
        }
        .into_any()
    });
}

fn recipe_view(recipe: RwSignal<Vec<RecipeLine>>, add: impl Fn(String, String) + Copy + Send + Sync + 'static) -> impl IntoView {
    let a = app();
    view! {
        <For each=move || recipe.get() key=|l| l.key let:l>
            <div class="row gap recipe">
                <select aria-label="Ingredient" on:change=move |e| l.ingredient.set(event_target_value(&e))>
                    // A hidden ingredient stays in the list while the recipe still uses it.
                    {move || a.ingredients.get().into_iter().filter(|i| i.active || i.id == l.ingredient.get_untracked()).map(|i| view! {
                        <option value=i.id.clone() selected=i.id == l.ingredient.get_untracked()>{format!("{} ({})", i.name, i.unit)}</option>
                    }).collect_view()}
                </select>
                <input type="number" min="0" step="any" inputmode="decimal" aria-label="Quantity" bind:value=l.qty/>
                <button type="button" class="icon-btn" aria-label="Remove" on:click=move |_| recipe.update(|r| r.retain(|x| x.key != l.key))>{icon("x", 18)}</button>
            </div>
        </For>
        {move || match a.ingredients.with(|i| i.iter().find(|i| i.active).map(|i| i.id.clone())) {
            Some(first) => view! { <button type="button" class="btn sm mb" on:click=move |_| add(first.clone(), "1".into())>"Add ingredient"</button> }.into_any(),
            None => view! { <p class="muted">"Add ingredients under Stock first."</p> }.into_any(),
        }}
    }
}
