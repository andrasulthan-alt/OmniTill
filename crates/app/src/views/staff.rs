use crate::api;
use crate::js::{date_only, date_time, money};
use crate::state::app;
use crate::ui::{self, Loader, choices, thead};
use leptos::prelude::*;
use leptos::task::spawn_local;
use omnitill_core::dec::Dec;
use omnitill_core::model::{AuditRow, Profile, Role};
use omnitill_core::rest::Query;
use serde_json::{Value, json};

#[component]
pub fn Staff() -> impl IntoView {
    let log = RwSignal::new(false);
    view! {
        <div class="page-h"><h1>"Staff"</h1>{choices("Show", "seg", vec![(false, "People".into()), (true, "Audit log".into())], move || log.get(), move |v| log.set(v))}</div>
        {move || if log.get() { view! { <Audit/> }.into_any() } else { view! { <People/> }.into_any() }}
    }
}

#[component]
fn People() -> impl IntoView {
    let people = Loader::<Vec<Profile>>::new();
    let load = move |quiet| people.fetch(quiet, async { api::all_rows(Query::on("profiles").select("*").order("created_at,id")).await });
    load(false);
    let change = move |id: String, v: Value, said: &'static str| {
        spawn_local(async move {
            match api::update(Query::on("profiles").eq("id", &id), v).await {
                Ok(()) => ui::toast(said),
                Err(e) => ui::error(e),
            }
            load(true); // also puts the old value back when it was refused
        })
    };
    people.show("The staff list", move |rows| {
        let waiting = rows.iter().filter(|p| p.role == Role::Pending && p.active).count();
        let me = app().uid();
        view! {
            {(waiting > 0).then(|| view! { <div class="banner warn"><span>{format!("{waiting} account{} waiting for a role.", if waiting == 1 { " is" } else { "s are" })}</span></div> })}
            <div class="card flush scroll-x"><table class="table">
                {thead(&[("Person", ""), ("Role", ""), ("Active", ""), ("Joined", "wide")])}
                <tbody>{rows.into_iter().map(|p| {
                    let mine = p.id == me;
                    let (id, id2) = (p.id.clone(), p.id.clone());
                    view! {
                        <tr>
                            <td><b>{if p.full_name.is_empty() { "—".into() } else { p.full_name.clone() }}</b>{mine.then(|| view! { " "<span class="tag">"you"</span> })}<div class="muted">{p.email}</div></td>
                            <td>
                                <select class="role" aria-label=format!("Role for {}", p.full_name) disabled=mine
                                    on:change=move |e| change(id.clone(), json!({ "role": event_target_value(&e) }), "Role updated")>
                                    {Role::ALL.map(|r| view! { <option value=r.id() selected=r == p.role>{r.label()}</option> }).collect_view()}
                                </select>
                            </td>
                            <td><input type="checkbox" aria-label="Active" checked=p.active disabled=mine
                                on:change=move |e| { let on = event_target_checked(&e); change(id2.clone(), json!({ "active": on }), if on { "Account enabled" } else { "Account disabled" }) }/></td>
                            <td class="num muted wide">{date_only(&p.created_at)}</td>
                        </tr>
                    }
                }).collect_view()}</tbody>
            </table></div>
        }
    })
}

#[component]
fn Audit() -> impl IntoView {
    let log = Loader::<(Vec<AuditRow>, Vec<Profile>)>::new();
    log.fetch(false, async {
        let rows = api::rows(Query::on("audit_log").select("*").order("at.desc").page(200, 0)).await?;
        // Only for the names: the log itself is still shown when this fails.
        let people = api::all_rows(Query::on("profiles").select("*")).await.unwrap_or_default();
        Ok((rows, people))
    });
    log.show("The audit log", |(rows, people)| {
        if rows.is_empty() {
            return view! { <div class="empty">"Nothing logged yet."</div> }.into_any();
        }
        let who = move |id: &Option<String>| match id {
            None => "System".to_string(),
            Some(id) => people.iter().find(|p| &p.id == id).map_or_else(|| "Removed account".into(), |p| p.full_name.clone()),
        };
        view! {
            <div class="card flush scroll-x"><table class="table">
                {thead(&[("When", "wide"), ("What", ""), ("Who", "wide"), ("Detail", "")])}
                <tbody>{rows.into_iter().map(|r| {
                    let by = who(&r.actor);
                    view! {
                        <tr>
                            <td class="num wide">{date_time(&r.at)}</td>
                            <td><span class="tag">{action(&r.action)}</span><div class="phone muted">{format!("{} · {by}", date_time(&r.at))}</div></td>
                            <td class="wide">{by.clone()}</td>
                            <td class="muted">{detail(&r.detail)}</td>
                        </tr>
                    }
                }).collect_view()}</tbody>
            </table></div>
        }
        .into_any()
    })
}

/// `sale_voided` as "Sale voided".
fn action(a: &str) -> String {
    let words = a.replace('_', " ");
    let mut c = words.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// `{"no":"OT-1","total":124740,"reason":"Wrong table"}` as "No OT-1 · Total Rp 124.740 · Reason Wrong table".
fn detail(v: &Value) -> String {
    const MONEY: [&str; 6] = ["total", "expected", "counted", "paid", "deposit", "amount"];
    let text: Vec<String> = v
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| !v.is_array() && !v.is_object() && !v.is_null())
        .map(|(k, v)| {
            let value = match (MONEY.contains(&k.as_str()), v) {
                (true, Value::Number(n)) => money(Dec::from_f64(n.as_f64().unwrap_or_default())),
                (true, Value::String(s)) if Dec::parse(s).is_some() => money(Dec::parse(s).unwrap_or_default()),
                (_, Value::Number(n)) => Dec::from_f64(n.as_f64().unwrap_or_default()).to_string(),
                (_, Value::String(s)) => s.replace('_', " "),
                (_, other) => other.to_string(),
            };
            format!("{} {value}", action(k))
        })
        .collect();
    text.join(" · ").chars().take(200).collect()
}
