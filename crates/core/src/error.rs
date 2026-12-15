//! What can go wrong when talking to the server. The difference matters: a sale that failed because
//! the signal dropped is kept and sent again, a sale the server refused is shown to a person.

use serde_json::Value;
use std::fmt;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No answer: offline, timed out, or the server is down. Try again later.
    Offline(String),
    /// The sign-in is no longer valid.
    SignedOut,
    /// The server answered and said no.
    Refused { code: String, message: String },
}

impl Error {
    pub fn refused(message: impl Into<String>) -> Error {
        Error::Refused { code: String::new(), message: message.into() }
    }

    pub fn is_offline(&self) -> bool {
        matches!(self, Error::Offline(_))
    }

    pub fn code(&self) -> &str {
        match self {
            Error::Refused { code, .. } => code,
            _ => "",
        }
    }

    /// Turns an HTTP answer that is not a success into an error.
    pub fn from_response(status: u16, body: &str) -> Error {
        let v: Value = serde_json::from_str(body).unwrap_or_default();
        let text = |k: &str| v.get(k).and_then(Value::as_str).filter(|s| !s.is_empty());
        let message = text("message").or(text("msg")).or(text("error_description")).or(text("error"));
        let code = text("error_code").or(text("code")).unwrap_or_default().to_string();
        // PGRST00x: the API cannot reach its database, or is reloading. PGRST30x: the token expired.
        let api_down = code.starts_with("PGRST00");
        // A 5-character code means PostgreSQL itself answered. Only some of those are worth a retry:
        // lost connection, deadlock, out of resources, shutting down.
        let sqlstate = code.len() == 5 && code.bytes().all(|b| b.is_ascii_digit() || b.is_ascii_uppercase());
        let passing = ["08", "40", "53", "55", "57", "58"].iter().any(|c| code.starts_with(c));
        if status == 0 || api_down || status == 408 || status == 429 || (status >= 500 && (!sqlstate || passing)) {
            return Error::Offline(message.unwrap_or("The server is not answering").to_string());
        }
        if status == 401 || code.starts_with("PGRST30") {
            return Error::SignedOut;
        }
        Error::Refused { code, message: message.map_or_else(|| format!("The server said no ({status})"), tidy) }
    }
}

fn tidy(m: &str) -> String {
    let m = m.rsplit_once("ERROR:").map_or(m, |(_, rest)| rest).trim();
    m.chars().take(240).collect()
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Offline(_) => f.write_str("No connection to the server. Try again."),
            Error::SignedOut => f.write_str("Your sign-in has ended. Sign in again."),
            Error::Refused { code, message } => f.write_str(match code.as_str() {
                "invalid_credentials" => "Wrong email or password.",
                "email_not_confirmed" => "Confirm your email first, then sign in.",
                "23505" => "That name or number is already used.",
                "23503" => "Something else still uses this.",
                "23P01" => "The room is already booked for these dates.",
                "42501" if message.starts_with("permission denied") || message.contains("row-level security") => "Your role is not allowed to do this.",
                _ => message,
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_signal_is_not_a_refusal() {
        for (status, body) in [(0, ""), (502, "<html>"), (503, r#"{"code":"PGRST002","message":"schema cache"}"#), (429, "{}"), (544, "")] {
            assert!(Error::from_response(status, body).is_offline(), "{status}");
        }
    }

    #[test]
    fn the_database_saying_no_is_shown() {
        let e = Error::from_response(400, r#"{"code":"P0001","message":"The order has no items"}"#);
        assert_eq!(e, Error::Refused { code: "P0001".into(), message: "The order has no items".into() });
        assert_eq!(e.to_string(), "The order has no items");
        // words like "network" in the message must not look like a dropped signal
        assert!(!Error::from_response(400, r#"{"code":"P0001","message":"Product \"Network fetch\" is no longer sold"}"#).is_offline());
    }

    #[test]
    fn a_broken_sale_does_not_block_the_queue() {
        assert!(!Error::from_response(500, r#"{"code":"XX000","message":"internal error"}"#).is_offline());
        assert!(Error::from_response(500, r#"{"code":"40P01","message":"deadlock detected"}"#).is_offline());
    }

    #[test]
    fn expired_tokens_ask_for_a_new_one() {
        assert_eq!(Error::from_response(401, r#"{"code":"PGRST303","message":"JWT expired"}"#), Error::SignedOut);
    }

    #[test]
    fn known_codes_read_well() {
        let dup = Error::from_response(409, r#"{"code":"23505","message":"duplicate key value violates unique constraint"}"#);
        assert_eq!(dup.to_string(), "That name or number is already used.");
        let auth = Error::from_response(400, r#"{"code":400,"error_code":"invalid_credentials","msg":"Invalid login credentials"}"#);
        assert_eq!(auth.to_string(), "Wrong email or password.");
        let own = Error::from_response(403, r#"{"code":"42501","message":"Only a manager or admin can void a sale"}"#);
        assert_eq!(own.to_string(), "Only a manager or admin can void a sale");
    }
}
