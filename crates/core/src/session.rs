//! The sign-in, stored the way version 1 stored it so nobody has to sign in again after the update.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct User {
    pub id: String,
    #[serde(default)]
    pub email: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub access_token: String,
    pub refresh_token: String,
    /// Seconds since 1970.
    #[serde(default)]
    pub expires_at: f64,
    #[serde(default)]
    pub expires_in: f64,
    pub user: User,
}

impl Session {
    /// Reads the answer to a sign-in. `None` means the account exists but has no session yet,
    /// because the email still has to be confirmed.
    pub fn from_answer(body: &str, now_secs: f64) -> Option<Session> {
        let mut s: Session = serde_json::from_str(body).ok()?;
        // Trust this device's clock against itself: a till whose clock is wrong still knows how long a token lasts.
        if s.expires_in > 0.0 {
            s.expires_at = now_secs + s.expires_in;
        }
        Some(s)
    }

    pub fn needs_refresh(&self, now_secs: f64) -> bool {
        now_secs >= self.expires_at - 60.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn session_round_trip() {
        let body = r#"{"access_token":"a","refresh_token":"r","expires_in":3600,"expires_at":5,"token_type":"bearer","user":{"id":"u","email":"a@b.c","aud":"x"}}"#;
        let s = Session::from_answer(body, 1000.0).unwrap();
        assert_eq!(s.expires_at, 4600.0);
        assert!(!s.needs_refresh(4000.0));
        assert!(s.needs_refresh(4541.0));
        assert_eq!(serde_json::from_str::<Session>(&serde_json::to_string(&s).unwrap()).unwrap(), s);
    }

    #[test]
    fn unconfirmed_email_has_no_session() {
        assert_eq!(Session::from_answer(r#"{"id":"u","email":"a@b.c","confirmation_sent_at":"x"}"#, 0.0), None);
    }
}
