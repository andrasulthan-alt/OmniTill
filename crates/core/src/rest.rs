//! Builds addresses for the database API (PostgREST).

use std::fmt::Write;

/// Percent-encodes everything except letters, digits and `-_.~`.
pub fn encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char)
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A table address with filters: `Query::on("sales").select("*").eq("id", id)`.
#[derive(Clone, Debug)]
pub struct Query(String);

impl Query {
    pub fn on(table: &str) -> Query {
        Query(format!("/rest/v1/{table}?"))
    }
    fn part(mut self, key: &str, value: &str) -> Query {
        if !self.0.ends_with('?') {
            self.0.push('&');
        }
        let _ = write!(self.0, "{}={}", encode(key), encode(value));
        self
    }
    pub fn select(self, cols: &str) -> Query {
        self.part("select", cols)
    }
    pub fn eq(self, col: &str, v: &str) -> Query {
        self.part(col, &format!("eq.{v}"))
    }
    pub fn is_null(self, col: &str) -> Query {
        self.part(col, "is.null")
    }
    pub fn gte(self, col: &str, v: &str) -> Query {
        self.part(col, &format!("gte.{v}"))
    }
    pub fn lt(self, col: &str, v: &str) -> Query {
        self.part(col, &format!("lt.{v}"))
    }
    pub fn lte(self, col: &str, v: &str) -> Query {
        self.part(col, &format!("lte.{v}"))
    }
    pub fn any_of(self, col: &str, v: &[&str]) -> Query {
        self.part(col, &format!("in.({})", v.join(",")))
    }
    pub fn none_of(self, col: &str, v: &[String]) -> Query {
        self.part(col, &format!("not.in.({})", v.join(",")))
    }
    /// For example `"sort,name"` or `"created_at.desc"`.
    pub fn order(self, by: &str) -> Query {
        self.part("order", by)
    }
    pub fn page(self, limit: usize, offset: usize) -> Query {
        self.part("limit", &limit.to_string()).part("offset", &offset.to_string())
    }
    pub fn path(&self) -> &str {
        self.0.trim_end_matches('?')
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses() {
        let q = Query::on("bookings").select("*,rooms(number)").any_of("status", &["reserved", "checked_in"]).order("check_in");
        assert_eq!(q.path(), "/rest/v1/bookings?select=%2A%2Crooms%28number%29&status=in.%28reserved%2Cchecked_in%29&order=check_in");
        assert_eq!(Query::on("rooms").path(), "/rest/v1/rooms");
        // a time with "+07:00" must not turn into a space
        assert!(Query::on("sales").gte("created_at", "2026-12-15T00:00:00+07:00").path().ends_with("gte.2026-12-15T00%3A00%3A00%2B07%3A00"));
    }

    #[test]
    fn encoding_round_trip() {
        for s in ["a b/c", "100%", "é", "%", "%4"] {
            assert_eq!(decode(&encode(s)), s);
        }
        assert_eq!(decode("%zz%41"), "%zzA");
    }
}
