//! The order being typed in. It keeps product ids, not copies of products, so a price change that
//! arrives while a customer is ordering shows up straight away.

use crate::Dec;
use crate::calc::{DiscountKind, Totals, totals};
use crate::model::{Booking, Business, Channel, Method, Product};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub const MAX_QTY: i64 = 999;
pub const MAX_LINES: usize = 100;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Line {
    pub product_id: String,
    pub qty: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cart {
    pub lines: Vec<Line>,
    pub channel: Channel,
    pub table: String,
    pub booking: Option<String>,
    pub discount: Dec,
    pub discount_kind: DiscountKind,
}

impl Cart {
    pub fn add(&mut self, product_id: &str) -> bool {
        if let Some(l) = self.lines.iter_mut().find(|l| l.product_id == product_id) {
            l.qty = (l.qty + 1).min(MAX_QTY);
            return true;
        }
        if self.lines.len() >= MAX_LINES {
            return false;
        }
        self.lines.push(Line { product_id: product_id.into(), qty: 1 });
        true
    }

    /// Adds `by` (may be negative). A line that reaches zero is removed.
    pub fn change(&mut self, product_id: &str, by: i64) {
        if let Some(l) = self.lines.iter_mut().find(|l| l.product_id == product_id) {
            l.qty = (l.qty + by).min(MAX_QTY);
        }
        self.lines.retain(|l| l.qty > 0);
    }

    pub fn qty_of(&self, product_id: &str) -> i64 {
        self.lines.iter().find(|l| l.product_id == product_id).map_or(0, |l| l.qty)
    }

    pub fn count(&self) -> i64 {
        self.lines.iter().map(|l| l.qty).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// After a sale: the order type stays, everything about this customer goes.
    pub fn clear(&mut self) {
        *self = Cart { channel: if self.channel == Channel::Room { Channel::DineIn } else { self.channel }, ..Default::default() };
    }

    /// Drops lines whose product left the menu and a room whose guest has gone. Returns how many lines went.
    pub fn tidy(&mut self, products: &[Product], bookings: &[Booking]) -> usize {
        let before = self.lines.len();
        self.lines.retain(|l| products.iter().any(|p| p.active && p.id == l.product_id));
        if self.booking.as_ref().is_some_and(|id| !bookings.iter().any(|b| b.in_house() && &b.id == id)) {
            self.booking = None;
        }
        before - self.lines.len()
    }

    pub fn priced<'a>(&self, products: &'a [Product]) -> Vec<(&'a Product, i64)> {
        self.lines.iter().filter_map(|l| products.iter().find(|p| p.id == l.product_id).map(|p| (p, l.qty))).collect()
    }

    pub fn totals(&self, products: &[Product], biz: &Business) -> Totals {
        totals(self.priced(products).into_iter().map(|(p, q)| (p.price, q)), self.discount, self.discount_kind, biz)
    }

    /// The body `checkout` expects, without the fields the queue adds.
    pub fn sale(&self, products: &[Product], guest_name: &str, biz: &Business, method: Method, paid: Dec) -> Value {
        let items: Vec<Value> = self.priced(products).into_iter().map(|(p, qty)| json!({ "product_id": p.id, "qty": qty, "price": p.price })).collect();
        let room = self.channel == Channel::Room;
        json!({
            "channel": self.channel,
            "method": method,
            "table_no": if self.channel == Channel::DineIn { self.table.trim() } else { "" },
            "booking_id": if room { self.booking.as_deref() } else { None },
            "guest_name": if room { guest_name } else { "" },
            "discount": self.totals(products, biz).discount,
            "paid": paid,
            "items": items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::BookingStatus;

    fn menu() -> Vec<Product> {
        [("a", 22000, true), ("b", 35000, true), ("c", 5000, false)]
            .map(|(id, price, active)| Product { id: id.into(), name: id.to_uppercase(), price: Dec::int(price), active, ..Default::default() })
            .to_vec()
    }

    #[test]
    fn counting_up_and_down() {
        let mut c = Cart::default();
        c.add("a");
        c.add("a");
        c.add("b");
        assert_eq!((c.qty_of("a"), c.count()), (2, 3));
        c.change("a", 5000);
        assert_eq!(c.qty_of("a"), MAX_QTY);
        c.change("a", -MAX_QTY);
        assert_eq!(c.lines.len(), 1);
        c.change("nothing", 1);
        assert_eq!(c.count(), 1);
    }

    #[test]
    fn a_price_change_reaches_an_open_order() {
        let (mut products, biz) = (menu(), Business::default());
        let mut c = Cart::default();
        c.add("a");
        assert_eq!(c.totals(&products, &biz).total, Dec::int(22000));
        products[0].price = Dec::int(25000);
        assert_eq!(c.totals(&products, &biz).total, Dec::int(25000));
    }

    #[test]
    fn tidy_drops_what_is_gone() {
        let mut c = Cart { channel: Channel::Room, booking: Some("gone".into()), ..Default::default() };
        c.add("a");
        c.add("c");
        let here = Booking { id: "here".into(), status: BookingStatus::CheckedIn, ..Default::default() };
        assert_eq!(c.tidy(&menu(), std::slice::from_ref(&here)), 1);
        assert_eq!((c.lines.len(), c.booking.clone()), (1, None));
        c.booking = Some("here".into());
        c.tidy(&menu(), &[here]);
        assert_eq!(c.booking.as_deref(), Some("here"));
    }

    #[test]
    fn sale_body() {
        let mut c = Cart { table: " 5 ".into(), booking: Some("x".into()), discount: Dec::int(10), discount_kind: DiscountKind::Percent, ..Default::default() };
        c.add("a");
        let v = c.sale(&menu(), "Ana", &Business::default(), Method::Cash, Dec::int(20000));
        assert_eq!(v["channel"], "dine_in");
        assert_eq!(v["table_no"], "5");
        assert_eq!(v["booking_id"], Value::Null); // only room orders carry a booking
        assert_eq!(v["guest_name"], "");
        assert_eq!(v["discount"], 2200);
        assert_eq!(v["items"][0], json!({ "product_id": "a", "qty": 1, "price": 22000 }));
    }
}
