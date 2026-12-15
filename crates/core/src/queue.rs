//! Sales waiting on this device. A sale is written here before it is sent, and only removed after
//! the server has confirmed it. Its id is made on the device, so sending it twice is harmless.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Field names match version 1, so sales still waiting when the app is updated are sent as usual.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Waiting {
    pub id: String,
    pub no: String,
    /// Milliseconds since 1970.
    pub created: f64,
    pub payload: Value,
    #[serde(rename = "userId", default)]
    pub user_id: Option<String>,
    /// Why the server refused it.
    #[serde(default)]
    pub rejected: Option<String>,
    #[serde(default)]
    pub tries: u32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    /// Will be sent by the person signed in now.
    pub mine: usize,
    /// Made by someone else on this device. Sent when that person signs in again.
    pub others: usize,
    pub rejected: usize,
}

impl Waiting {
    pub fn belongs_to(&self, uid: &str) -> bool {
        self.user_id.as_deref().is_none_or(|u| u == uid)
    }
}

pub fn counts(rows: &[Waiting], uid: &str) -> Counts {
    let mut c = Counts::default();
    for r in rows {
        match (r.belongs_to(uid), r.rejected.is_some()) {
            (false, _) => c.others += 1,
            (true, true) => c.rejected += 1,
            (true, false) => c.mine += 1,
        }
    }
    c
}

/// What to send now, oldest first.
pub fn to_send(mut rows: Vec<Waiting>, uid: &str) -> Vec<Waiting> {
    rows.retain(|r| r.rejected.is_none() && r.belongs_to(uid));
    rows.sort_by(|a, b| a.created.total_cmp(&b.created));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(id: &str, created: f64, user: Option<&str>, rejected: Option<&str>) -> Waiting {
        Waiting { id: id.into(), no: id.into(), created, payload: json!({}), user_id: user.map(Into::into), rejected: rejected.map(Into::into), tries: 0 }
    }

    #[test]
    fn reads_a_sale_left_by_version_1() {
        let w: Waiting = serde_json::from_value(json!({
            "id": "x", "no": "OT-261215-ABCDE", "created": 1797300000000u64, "userId": "u", "rejected": null, "tries": 0,
            "payload": { "id": "x", "items": [{ "product_id": "p", "qty": 1, "price": 22000 }], "tax_rate": 0 }
        }))
        .unwrap();
        assert_eq!(w.user_id.as_deref(), Some("u"));
        assert_eq!(w.payload["items"][0]["qty"], 1);
    }

    #[test]
    fn oldest_first_and_only_mine() {
        let rows = vec![row("c", 3.0, Some("me"), None), row("a", 1.0, None, None), row("b", 2.0, Some("you"), None), row("d", 0.0, Some("me"), Some("no"))];
        assert_eq!(counts(&rows, "me"), Counts { mine: 2, others: 1, rejected: 1 });
        let ids: Vec<_> = to_send(rows, "me").into_iter().map(|r| r.id).collect();
        assert_eq!(ids, ["a", "c"]);
    }
}
