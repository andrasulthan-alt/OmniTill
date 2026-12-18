//! Rows as the database sends them.

use crate::Dec;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Cashier,
    Manager,
    Admin,
    /// Waiting for approval. Also what any unknown role counts as.
    #[default]
    #[serde(other)]
    Pending,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Pending, Role::Cashier, Role::Manager, Role::Admin];

    pub fn id(self) -> &'static str {
        match self {
            Role::Pending => "pending",
            Role::Cashier => "cashier",
            Role::Manager => "manager",
            Role::Admin => "admin",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Role::Pending => "Pending",
            Role::Cashier => "Cashier",
            Role::Manager => "Manager",
            Role::Admin => "Admin",
        }
    }
    pub fn is_manager(self) -> bool {
        matches!(self, Role::Manager | Role::Admin)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub full_name: String,
    #[serde(default)]
    pub role: Role,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub created_at: String,
}

impl Profile {
    /// Approved and switched on.
    pub fn may_enter(&self) -> bool {
        self.active && self.role != Role::Pending
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Business {
    pub name: String,
    pub address: String,
    pub phone: String,
    pub currency: String,
    pub locale: String,
    pub timezone: String,
    pub tax_rate: Dec,
    pub service_rate: Dec,
    pub receipt_footer: String,
    pub hotel_enabled: bool,
}

impl Default for Business {
    fn default() -> Self {
        Business {
            name: String::new(),
            address: String::new(),
            phone: String::new(),
            currency: "IDR".into(),
            locale: "id-ID".into(),
            timezone: "Asia/Jakarta".into(),
            tax_rate: Dec::ZERO,
            service_rate: Dec::ZERO,
            receipt_footer: String::new(),
            hotel_enabled: true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Area {
    #[default]
    Cafe,
    Hotel,
}

impl Area {
    pub fn label(self) -> &'static str {
        match self {
            Area::Cafe => "Cafe",
            Area::Hotel => "Hotel services",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Category {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub area: Area,
    #[serde(default)]
    pub sort: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Product {
    pub id: String,
    pub category_id: String,
    pub name: String,
    pub price: Dec,
    #[serde(default)]
    pub popular: bool,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub sort: i64,
    #[serde(default)]
    pub image_url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Ingredient {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub unit: String,
    #[serde(default)]
    pub stock: Dec,
    #[serde(default)]
    pub min_stock: Dec,
    #[serde(default)]
    pub unit_cost: Dec,
    #[serde(default)]
    pub active: bool,
}

impl Ingredient {
    pub fn is_low(&self) -> bool {
        self.stock <= self.min_stock
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Housekeeping {
    #[default]
    Clean,
    Dirty,
    Maintenance,
}

impl Housekeeping {
    pub const ALL: [Housekeeping; 3] = [Housekeeping::Clean, Housekeeping::Dirty, Housekeeping::Maintenance];
    pub fn id(self) -> &'static str {
        match self {
            Housekeeping::Clean => "clean",
            Housekeeping::Dirty => "dirty",
            Housekeeping::Maintenance => "maintenance",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Housekeeping::Clean => "Clean",
            Housekeeping::Dirty => "Dirty",
            Housekeeping::Maintenance => "Maintenance",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub id: String,
    pub number: String,
    #[serde(default, rename = "type")]
    pub kind: String,
    #[serde(default)]
    pub rate: Dec,
    #[serde(default)]
    pub capacity: i64,
    #[serde(default)]
    pub housekeeping: Housekeeping,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub image_url: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BookingStatus {
    #[default]
    Reserved,
    CheckedIn,
    CheckedOut,
    Cancelled,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoomRef {
    pub number: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Booking {
    pub id: String,
    pub room_id: String,
    pub guest_name: String,
    #[serde(default)]
    pub guest_phone: String,
    #[serde(default)]
    pub guests: i64,
    pub check_in: String,
    pub check_out: String,
    #[serde(default)]
    pub rate: Dec,
    #[serde(default)]
    pub deposit: Dec,
    #[serde(default)]
    pub status: BookingStatus,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub rooms: Option<RoomRef>,
}

impl Booking {
    pub fn room_no(&self) -> &str {
        self.rooms.as_ref().map_or("", |r| &r.number)
    }
    pub fn in_house(&self) -> bool {
        self.status == BookingStatus::CheckedIn
    }
}

/// What a room is doing today.
#[derive(Clone, Debug, PartialEq)]
pub enum RoomState {
    /// A guest is in the house. `late` when they should already have left.
    Occupied { stay: Booking, late: bool },
    /// Should check in today, or should have already.
    Arriving(Booking),
    /// Empty; holds the next reservation, if any.
    Vacant(Option<Booking>),
}

pub fn room_state(room_id: &str, bookings: &[Booking], today: &str) -> RoomState {
    let mut mine: Vec<&Booking> = bookings.iter().filter(|b| b.room_id == room_id).collect();
    mine.sort_by(|a, b| a.check_in.cmp(&b.check_in));
    if let Some(stay) = mine.iter().find(|b| b.in_house()) {
        return RoomState::Occupied { stay: (*stay).clone(), late: stay.check_out.as_str() < today };
    }
    let next = mine.into_iter().find(|b| b.status == BookingStatus::Reserved);
    match next {
        Some(b) if b.check_in.as_str() <= today => RoomState::Arriving(b.clone()),
        other => RoomState::Vacant(other.cloned()),
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shift {
    pub id: String,
    #[serde(default)]
    pub opened_at: String,
    #[serde(default)]
    pub opening_cash: Dec,
}

/// Answer of `close_shift`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ShiftSummary {
    pub opened_at: String,
    pub opening_cash: Dec,
    pub cash_sales: Dec,
    pub room_cash: Dec,
    pub orders: i64,
    pub sales_total: Dec,
    pub expected: Dec,
    pub counted: Dec,
    pub variance: Dec,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    #[default]
    DineIn,
    Takeaway,
    Room,
}

impl Channel {
    pub fn label(self) -> &'static str {
        match self {
            Channel::DineIn => "Dine in",
            Channel::Takeaway => "Takeaway",
            Channel::Room => "Room",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Method {
    #[default]
    Cash,
    Qris,
    Card,
    Transfer,
    RoomCharge,
}

impl Method {
    pub const DIRECT: [Method; 4] = [Method::Cash, Method::Qris, Method::Card, Method::Transfer];
    pub const ROOM: [Method; 5] = [Method::RoomCharge, Method::Cash, Method::Qris, Method::Card, Method::Transfer];
    pub fn label(self) -> &'static str {
        match self {
            Method::Cash => "Cash",
            Method::Qris => "QRIS",
            Method::Card => "Card",
            Method::Transfer => "Transfer",
            Method::RoomCharge => "Room charge",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SaleItem {
    pub name: String,
    pub price: Dec,
    pub qty: i64,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sale {
    pub id: String,
    pub no: String,
    pub created_at: String,
    pub cashier_name: String,
    pub channel: Channel,
    pub table_no: String,
    pub guest_name: String,
    pub subtotal: Dec,
    pub discount: Dec,
    pub service: Dec,
    pub tax: Dec,
    pub total: Dec,
    pub method: Method,
    pub paid: Dec,
    pub change: Dec,
    pub status: String,
    pub void_reason: Option<String>,
    pub sale_items: Vec<SaleItem>,
}

impl Sale {
    pub fn is_void(&self) -> bool {
        self.status == "void"
    }
    /// `q` in lower case.
    pub fn matches(&self, q: &str) -> bool {
        [&self.no, &self.guest_name, &self.table_no, &self.cashier_name].iter().any(|s| s.to_lowercase().contains(q))
    }
}

/// Answer of `checkout`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct CheckoutResult {
    pub no: String,
    pub total: Dec,
    #[serde(default)]
    pub paid: Dec,
    #[serde(default)]
    pub change: Dec,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct FolioCharge {
    pub no: String,
    pub total: Dec,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Folio {
    pub nights: i64,
    pub rate: Dec,
    pub room_total: Dec,
    pub charges: Vec<FolioCharge>,
    pub deposit: Dec,
    pub due: Dec,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct StockMove {
    pub kind: String,
    pub qty: Dec,
    pub balance_after: Dec,
    #[serde(default)]
    pub note: String,
    pub created_at: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct Expense {
    pub id: String,
    pub spent_on: String,
    pub category: String,
    pub amount: Dec,
    #[serde(default)]
    pub note: String,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct AuditRow {
    pub at: String,
    pub action: String,
    #[serde(default, rename = "ref")]
    pub reference: Option<String>,
    #[serde(default)]
    pub actor: Option<String>,
    #[serde(default)]
    pub detail: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
pub struct RecipeRow {
    pub ingredient_id: String,
    pub qty: Dec,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ReportTotals {
    pub orders: i64,
    pub total: Dec,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct ReportRow {
    pub name: String,
    pub method: Method,
    pub channel: Channel,
    pub day: String,
    pub qty: Dec,
    pub total: Dec,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Report {
    pub totals: ReportTotals,
    pub revenue: Dec,
    pub room_revenue: Dec,
    pub cogs: Dec,
    pub expenses: Dec,
    pub profit: Dec,
    pub by_method: Vec<ReportRow>,
    pub by_channel: Vec<ReportRow>,
    pub by_day: Vec<ReportRow>,
    pub top_products: Vec<ReportRow>,
    pub low_stock: i64,
}

/// Everything the till needs to keep selling without a connection.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    pub business: Option<Business>,
    pub categories: Vec<Category>,
    pub products: Vec<Product>,
    pub rooms: Vec<Room>,
    pub bookings: Vec<Booking>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn booking(id: &str, status: BookingStatus, from: &str, to: &str) -> Booking {
        Booking { id: id.into(), room_id: "r".into(), status, check_in: from.into(), check_out: to.into(), ..Default::default() }
    }

    #[test]
    fn reads_rows_from_the_api() {
        let p: Product = serde_json::from_str(
            r#"{"id":"x","category_id":"coffee","name":"Latte","price":28000.00,"popular":true,"active":true,"sort":0,"updated_at":"2026-01-01T00:00:00+00:00","image_url":""}"#,
        )
        .unwrap();
        assert_eq!(p.price, Dec::int(28000));
        let r: Room = serde_json::from_str(r#"{"id":"x","number":"101","type":"Deluxe","rate":1,"capacity":2,"housekeeping":"dirty","active":true}"#).unwrap();
        assert_eq!((r.kind.as_str(), r.housekeeping), ("Deluxe", Housekeeping::Dirty));
        let role: Role = serde_json::from_str(r#""something_new""#).unwrap();
        assert_eq!(role, Role::Pending); // an unknown role never gets access
    }

    #[test]
    fn room_board() {
        use BookingStatus::*;
        let today = "2026-12-15";
        assert_eq!(room_state("r", &[], today), RoomState::Vacant(None));
        let stay = booking("a", CheckedIn, "2026-12-10", "2026-12-14");
        assert_eq!(room_state("r", std::slice::from_ref(&stay), today), RoomState::Occupied { stay, late: true });
        let late = booking("b", Reserved, "2026-12-14", "2026-12-16");
        assert_eq!(room_state("r", std::slice::from_ref(&late), today), RoomState::Arriving(late));
        let next = booking("c", Reserved, "2026-12-20", "2026-12-22");
        assert_eq!(room_state("r", std::slice::from_ref(&next), today), RoomState::Vacant(Some(next.clone())));
        assert_eq!(room_state("other", &[next], today), RoomState::Vacant(None));
    }
}
