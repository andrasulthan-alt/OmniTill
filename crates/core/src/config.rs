//! Checks the two values a person pastes to connect the app to their database.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Connection {
    pub url: String,
    #[serde(rename = "anonKey")]
    pub key: String,
}

impl Connection {
    pub fn check(url: &str, key: &str) -> Result<Connection, &'static str> {
        let (url, key) = (url.trim(), key.trim());
        let (scheme, rest) = url.split_once("://").ok_or("That is not a valid URL.")?;
        let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
        if host.is_empty() || host.contains(char::is_whitespace) || host.contains('@') {
            return Err("That is not a valid URL.");
        }
        let name = host.split(':').next().unwrap_or_default();
        let scheme = scheme.to_ascii_lowercase();
        if scheme != "https" && !(scheme == "http" && matches!(name, "localhost" | "127.0.0.1")) {
            return Err("Use the https:// address of your Supabase project.");
        }
        if key.is_empty() || key.contains(char::is_whitespace) {
            return Err("Paste the anon (public) key.");
        }
        if key.starts_with("sb_secret_") || jwt_text(key, "role").as_deref() == Some("service_role") {
            return Err("That is a secret key. Never use it in an app. Use the anon (public) key.");
        }
        Ok(Connection { url: format!("{scheme}://{}", host.to_ascii_lowercase()), key: key.into() })
    }

    /// False when a sign-in was made at a different Supabase project, so it is of no use here.
    pub fn issued(&self, access_token: &str) -> bool {
        const CLOUD: &str = ".supabase.co";
        let Some(issuer) = jwt_text(access_token, "iss") else { return true };
        let issuer = issuer.split_once("://").map_or(issuer.as_str(), |(_, h)| h).split('/').next().unwrap_or_default();
        // Projects with their own domain, or run at home, name themselves in other ways. Let the server judge those.
        !(issuer.ends_with(CLOUD) && self.host().ends_with(CLOUD)) || issuer == self.host()
    }

    /// Address shown in Settings.
    pub fn host(&self) -> &str {
        self.url.split_once("://").map_or(&self.url, |(_, h)| h)
    }
}

/// One text field from the middle part of a token. Nothing is verified here; the server does that.
fn jwt_text(token: &str, field: &str) -> Option<String> {
    let body = base64(token.split('.').nth(1)?)?;
    serde_json::from_slice::<serde_json::Value>(&body).ok()?.get(field)?.as_str().map(Into::into)
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for b in s.bytes().filter(|b| *b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        acc = acc << 6 | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    // {"alg":"HS256"} . {"role":"..."} . x
    const ANON: &str = "eyJhbGciOiJIUzI1NiJ9.eyJyb2xlIjoiYW5vbiJ9.x";
    const SERVICE: &str = "eyJhbGciOiJIUzI1NiJ9.eyJyb2xlIjoic2VydmljZV9yb2xlIn0.x";

    #[test]
    fn accepts_a_project() {
        let c = Connection::check(" https://Abc.supabase.co/rest/v1/ ", ANON).unwrap();
        assert_eq!((c.url.as_str(), c.host()), ("https://abc.supabase.co", "abc.supabase.co"));
        assert!(Connection::check("http://127.0.0.1:54330", "sb_publishable_abc").is_ok());
    }

    #[test]
    fn a_sign_in_belongs_to_one_project() {
        // {"iss":"https://abc.supabase.co/auth/v1"}
        let token = "x.eyJpc3MiOiJodHRwczovL2FiYy5zdXBhYmFzZS5jby9hdXRoL3YxIn0.x";
        let at = |url: &str| Connection { url: url.into(), key: String::new() }.issued(token);
        assert!(at("https://abc.supabase.co"));
        assert!(!at("https://other.supabase.co"));
        assert!(at("https://db.example.com"));
        assert!(Connection::default().issued("not a token"));
    }

    #[test]
    fn refuses_secret_keys_and_bad_addresses() {
        assert!(Connection::check("https://a.supabase.co", SERVICE).unwrap_err().contains("secret"));
        assert!(Connection::check("https://a.supabase.co", "sb_secret_abc").unwrap_err().contains("secret"));
        for bad in ["", "abc", "http://a.supabase.co", "ftp://a", "https://", "https://me@evil.com"] {
            assert!(Connection::check(bad, ANON).is_err(), "{bad}");
        }
        assert!(Connection::check("https://a.supabase.co", " ").is_err());
    }
}
