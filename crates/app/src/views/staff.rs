use crate::api;
use crate::js::{date_only, date_time};
use crate::state::app;
use crate::ui::{self, Loader, choices, thead};
use leptos::prelude::*;
use leptos::task::spawn_local;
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
    let log = Loader::<Vec<AuditRow>>::new();
    log.fetch(false, async { api::rows(Query::on("audit_log").select("*").order("at.desc").page(200, 0)).await });
    log.show("The audit log", |rows| {
        if rows.is_empty() {
            return view! { <div class="empty">"Nothing logged yet."</div> }.into_any();
        }
        view! {
            <div class="card flush scroll-x"><table class="table">
                {thead(&[("When", "wide"), ("Action", ""), ("Reference", "wide"), ("Detail", "")])}
                <tbody>{rows.into_iter().map(|r| view! {
                    <tr>
                        <td class="num wide">{date_time(&r.at)}</td>
                        <td><span class="tag">{r.action.replace('_', " ")}</span><div class="phone muted">{date_time(&r.at)}</div></td>
                        <td class="muted wide">{r.reference.unwrap_or_default().chars().take(12).collect::<String>()}</td>
                        <td class="muted">{detail(&r.detail)}</td>
                    </tr>
                }).collect_view()}</tbody>
            </table></div>
        }
        .into_any()
    })
}

/// `{"role_from":"pending","role_to":"cashier"}` as "role from: pending, role to: cashier".
fn detail(v: &Value) -> String {
    let text: Vec<String> = v
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, v)| !v.is_array() && !v.is_object())
        .map(|(k, v)| format!("{}: {}", k.replace('_', " "), v.as_str().map_or_else(|| v.to_string(), Into::into)))
        .collect();
    text.join(", ").chars().take(160).collect()
}
