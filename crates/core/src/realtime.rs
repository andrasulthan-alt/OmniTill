//! Messages for live updates (Supabase Realtime, Phoenix protocol 1.0.0).

use serde_json::{Value, json};

pub const TOPIC: &str = "realtime:ot-live";
const TABLES: [&str; 7] = ["products", "categories", "rooms", "bookings", "ingredients", "business", "sales"];

pub fn join(token: &str) -> String {
    let changes: Vec<Value> = TABLES.iter().map(|t| json!({ "event": "*", "schema": "public", "table": t })).collect();
    json!({
        "topic": TOPIC, "event": "phx_join", "ref": "1", "join_ref": "1",
        "payload": {
            "config": { "broadcast": { "ack": false, "self": false }, "presence": { "key": "" }, "postgres_changes": changes, "private": false },
            "access_token": token
        }
    })
    .to_string()
}

pub fn heartbeat(n: u32) -> String {
    json!({ "topic": "phoenix", "event": "heartbeat", "payload": {}, "ref": n.to_string() }).to_string()
}

/// Sent after the sign-in token was renewed, or the server stops sending changes.
pub fn new_token(token: &str, n: u32) -> String {
    json!({ "topic": TOPIC, "event": "access_token", "payload": { "access_token": token }, "ref": n.to_string(), "join_ref": "1" }).to_string()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// Something in this table changed.
    Changed(String),
    /// The server ended the subscription. Connect again.
    Closed,
    Other,
}

pub fn read(text: &str) -> Event {
    let v: Value = serde_json::from_str(text).unwrap_or_default();
    if v["topic"] != TOPIC {
        return Event::Other;
    }
    match v["event"].as_str().unwrap_or_default() {
        "postgres_changes" => v["payload"]["data"]["table"].as_str().map_or(Event::Other, |t| Event::Changed(t.into())),
        "phx_close" | "phx_error" => Event::Closed,
        "phx_reply" if v["ref"] == "1" && v["payload"]["status"] == "error" => Event::Closed,
        _ => Event::Other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_lists_every_table() {
        let v: Value = serde_json::from_str(&join("tok")).unwrap();
        assert_eq!(v["payload"]["access_token"], "tok");
        assert_eq!(v["payload"]["config"]["postgres_changes"].as_array().unwrap().len(), TABLES.len());
    }

    #[test]
    fn reads_events() {
        let m = |e: &str, p: Value| json!({ "topic": TOPIC, "event": e, "payload": p, "ref": "1" }).to_string();
        assert_eq!(read(&m("postgres_changes", json!({ "ids": [1], "data": { "table": "rooms", "type": "UPDATE" } }))), Event::Changed("rooms".into()));
        assert_eq!(read(&m("phx_reply", json!({ "status": "ok" }))), Event::Other);
        assert_eq!(read(&m("phx_reply", json!({ "status": "error" }))), Event::Closed);
        assert_eq!(read(&m("phx_close", json!({}))), Event::Closed);
        assert_eq!(read(r#"{"topic":"phoenix","event":"phx_reply","payload":{"status":"ok"},"ref":"1"}"#), Event::Other);
        assert_eq!(read("not json"), Event::Other);
    }
}
