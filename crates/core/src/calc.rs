//! Order maths. The server repeats this and its answer wins; here it previews the total.

use crate::Dec;
use crate::model::Business;
use serde::{Deserialize, Serialize};

const WHOLE_UNITS: [&str; 5] = ["IDR", "JPY", "KRW", "VND", "CLP"];

/// Decimal places this currency is charged in. Must match `money_scale()` in the database.
pub fn scale_for(currency: &str) -> u32 {
    if WHOLE_UNITS.contains(&currency) { 0 } else { 2 }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiscountKind {
    #[default]
    Amount,
    Percent,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Totals {
    pub subtotal: Dec,
    pub discount: Dec,
    pub service: Dec,
    pub tax: Dec,
    pub total: Dec,
}

pub fn totals(lines: impl IntoIterator<Item = (Dec, i64)>, discount: Dec, kind: DiscountKind, biz: &Business) -> Totals {
    let scale = scale_for(&biz.currency);
    let subtotal: Dec = lines.into_iter().map(|(price, qty)| price.times(qty)).sum();
    let discount = match kind {
        DiscountKind::Percent => subtotal.percent(discount.clamp(Dec::ZERO, Dec::int(100)), scale),
        DiscountKind::Amount => discount.max(Dec::ZERO).round(scale),
    }
    .min(subtotal);
    let base = subtotal - discount;
    let service = base.percent(biz.service_rate, scale);
    let tax = (base + service).percent(biz.tax_rate, scale);
    Totals { subtotal, discount, service, tax, total: (base + service + tax).round(scale) }
}

/// Cash buttons: the exact amount, then the next round notes.
pub fn quick_cash(total: Dec, currency: &str) -> Vec<Dec> {
    let notes: &[i64] = if scale_for(currency) == 0 { &[10_000, 50_000, 100_000] } else { &[5, 10, 20, 50, 100] };
    let mut out = vec![total];
    for n in notes {
        let v = total.ceil_to(Dec::int(*n));
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out.truncate(4);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn biz(tax: &str, service: &str, currency: &str) -> Business {
        Business { tax_rate: Dec::parse(tax).unwrap(), service_rate: Dec::parse(service).unwrap(), currency: currency.into(), ..Default::default() }
    }

    #[test]
    fn service_then_tax_on_top() {
        // same numbers as T08 in test/db_test.sql
        let t = totals([(Dec::int(30000), 2)], Dec::ZERO, DiscountKind::Amount, &biz("10", "5", "IDR"));
        assert_eq!((t.service, t.tax, t.total), (Dec::int(3000), Dec::int(6300), Dec::int(69300)));
    }

    #[test]
    fn discount_never_exceeds_the_order() {
        let b = biz("0", "0", "IDR");
        assert_eq!(totals([(Dec::int(100), 1)], Dec::int(500), DiscountKind::Amount, &b).total, Dec::ZERO);
        assert_eq!(totals([(Dec::int(100), 1)], Dec::int(500), DiscountKind::Percent, &b).total, Dec::ZERO);
        assert_eq!(totals([(Dec::int(100), 1)], Dec::int(-5), DiscountKind::Amount, &b).total, Dec::int(100));
    }

    #[test]
    fn cents_are_exact() {
        let t = totals([(Dec::parse("19.99").unwrap(), 3)], Dec::int(10), DiscountKind::Percent, &biz("8.25", "0", "USD"));
        assert_eq!(t.discount.to_string(), "6");
        assert_eq!(t.tax.to_string(), "4.45");
        assert_eq!(t.total.to_string(), "58.42");
    }

    #[test]
    fn cash_buttons() {
        assert_eq!(quick_cash(Dec::int(79000), "IDR"), [79000, 80000, 100000].map(Dec::int));
        assert_eq!(quick_cash(Dec::int(50000), "IDR"), [50000, 100000].map(Dec::int));
        assert_eq!(quick_cash(Dec::int(12), "USD"), [12, 15, 20, 50].map(Dec::int));
    }
}
