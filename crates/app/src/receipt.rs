use crate::js::{date_time, money, print};
use crate::state::app;
use crate::ui::{Dialog, icon};
use leptos::{html, prelude::*};
use omnitill_core::model::{Method, Sale, ShiftSummary};

fn line(a: impl Into<String>, b: impl Into<String>) -> impl IntoView {
    view! { <div class="ln"><span>{a.into()}</span><span>{b.into()}</span></div> }
}

#[component]
pub fn Receipt(sale: Sale, #[prop(optional_no_strip)] note: Option<String>, node: NodeRef<html::Div>) -> impl IntoView {
    let b = app().business.get_untracked();
    let void = sale.is_void().then(|| format!("VOID{}", sale.void_reason.as_ref().map(|r| format!(": {r}")).unwrap_or_default()));
    let kind = if sale.table_no.is_empty() { sale.channel.label().to_string() } else { format!("{} · {}", sale.channel.label(), sale.table_no) };
    view! {
        <div class="receipt" node_ref=node>
            <h3>{b.name}</h3>
            {(!b.address.is_empty()).then(|| view! { <div class="c">{b.address}</div> })}
            {(!b.phone.is_empty()).then(|| view! { <div class="c">{b.phone}</div> })}
            <hr/>
            {line("No", sale.no.clone())}
            {line("Date", date_time(&sale.created_at))}
            {(!sale.cashier_name.is_empty()).then(|| line("Cashier", sale.cashier_name.clone()))}
            {line("Type", kind)}
            {(!sale.guest_name.is_empty()).then(|| line("Guest", sale.guest_name.clone()))}
            <hr/>
            {sale.sale_items.iter().map(|i| view! {
                <div><div>{i.name.clone()}</div>{line(format!("{} × {}", i.qty, money(i.price)), money(i.price.times(i.qty)))}</div>
            }).collect_view()}
            <hr/>
            {line("Subtotal", money(sale.subtotal))}
            {sale.discount.is_positive().then(|| line("Discount", format!("-{}", money(sale.discount))))}
            {sale.service.is_positive().then(|| line("Service", money(sale.service)))}
            {sale.tax.is_positive().then(|| line("Tax", money(sale.tax)))}
            <div class="ln strong"><span>"TOTAL"</span><span>{money(sale.total)}</span></div>
            {line(sale.method.label(), if sale.method == Method::RoomCharge { "on room bill".into() } else { money(sale.paid) })}
            {sale.change.is_positive().then(|| line("Change", money(sale.change)))}
            {void.map(|v| view! { <div class="c red">{v}</div> })}
            <hr/>
            <div class="c">{b.receipt_footer}</div>
            {note.map(|n| view! { <div class="c">{n}</div> })}
        </div>
    }
}

/// Opening and closing a shift as a slip that can be printed and put with the cash.
#[component]
pub fn ShiftSlip(s: ShiftSummary, note: String, node: NodeRef<html::Div>) -> impl IntoView {
    let b = app().business.get_untracked();
    let diff = if s.variance.is_zero() {
        "none".to_string()
    } else if s.variance.is_negative() {
        format!("{} short", money(s.variance.abs()))
    } else {
        format!("{} over", money(s.variance))
    };
    view! {
        <div class="receipt" node_ref=node>
            <h3>"Shift closed"</h3>
            <div class="c">{b.name}</div>
            <hr/>
            {line("Cashier", app().name())}
            {line("Opened", date_time(&s.opened_at))}
            {line("Closed", date_time(&js_sys::Date::new_0().to_iso_string().as_string().unwrap_or_default()))}
            <hr/>
            {line("Orders", s.orders.to_string())}
            {line("Sales, all payments", money(s.sales_total))}
            <hr/>
            {line("Opening cash", money(s.opening_cash))}
            {line("Cash sales", money(s.cash_sales))}
            {(!s.room_cash.is_zero()).then(|| line("Cash from room bills", money(s.room_cash)))}
            {line("Should be in the drawer", money(s.expected))}
            {line("Counted", money(s.counted))}
            <div class="ln strong" class:red=!s.variance.is_zero()><span>"Difference"</span><span>{diff}</span></div>
            {(!note.is_empty()).then(|| view! { <hr/><div class="c">{note}</div> })}
        </div>
    }
}

/// Print, and the button that closes the dialog.
pub fn receipt_buttons(d: Dialog, node: NodeRef<html::Div>, done: &'static str) -> impl IntoView {
    view! {
        <button type="button" class="btn" on:click=move |_| if let Some(n) = node.get_untracked() { print(&n) }>{icon("print", 18)}"Print"</button>
        <button type="button" class="btn primary" on:click=move |_| d.close()>{done}</button>
    }
}
