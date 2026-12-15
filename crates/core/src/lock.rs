//! Rules of the device PIN. The PIN itself is never stored, only salted PBKDF2 hashes.

use serde::{Deserialize, Serialize};

pub const ITERATIONS: u32 = 210_000;
pub const WIPE_AFTER: u32 = 12;
const FREE_TRIES: u32 = 5;

fn two() -> u32 {
    2
}
fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LockCfg {
    pub salt: String,
    pub hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dsalt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dhash: Option<String>,
    /// Minutes without a touch before the screen locks. 0 means never.
    #[serde(default = "two")]
    pub idle: u32,
    #[serde(default = "yes")]
    pub scramble: bool,
    #[serde(default)]
    pub fails: u32,
    /// No tries before this moment (milliseconds since 1970).
    #[serde(default)]
    pub until: f64,
    /// Whose PIN this is. Missing in version 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Open,
    /// The duress PIN, or too many wrong tries: sign out and clear cached data.
    Wipe,
    Wrong {
        left: u32,
        wait_secs: u32,
    },
}

impl LockCfg {
    pub fn wait_secs(&self, now: f64) -> u32 {
        // Never longer than the longest real delay, in case the device clock was set back.
        if now < self.until { (((self.until - now) / 1000.0).ceil() as u32).min(300) } else { 0 }
    }

    /// Records one try and says what happens next.
    pub fn attempt(&mut self, is_pin: bool, is_duress: bool, now: f64) -> Outcome {
        if is_pin {
            (self.fails, self.until) = (0, 0.0);
            return Outcome::Open;
        }
        if is_duress {
            return Outcome::Wipe;
        }
        self.fails += 1;
        if self.fails >= WIPE_AFTER {
            return Outcome::Wipe;
        }
        // 15 s, 30 s, 60 s ... up to 5 minutes
        let wait_secs = if self.fails >= FREE_TRIES { (15 << (self.fails - FREE_TRIES).min(5)).min(300) } else { 0 };
        self.until = if wait_secs > 0 { now + f64::from(wait_secs) * 1000.0 } else { 0.0 };
        Outcome::Wrong { left: FREE_TRIES.saturating_sub(self.fails), wait_secs }
    }

    pub fn idle_expired(&self, last_touch: f64, now: f64) -> bool {
        self.idle > 0 && now - last_touch >= f64::from(self.idle) * 60_000.0
    }
}

pub fn valid_pin(p: &str) -> bool {
    (4..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit())
}

/// Compares two hashes without stopping at the first difference.
pub fn same_hash(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0
}

pub fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

pub fn from_hex(s: &str) -> Vec<u8> {
    s.as_bytes().chunks(2).filter_map(|c| u8::from_str_radix(std::str::from_utf8(c).ok()?, 16).ok()).collect()
}

/// The ten digits in random order. `random` must give one random number per call.
pub fn shuffled_digits(mut random: impl FnMut() -> u32) -> Vec<u8> {
    let mut d = vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 0];
    for i in (1..d.len()).rev() {
        d.swap(i, random() as usize % (i + 1));
    }
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_pin_set_in_version_1() {
        let c: LockCfg = serde_json::from_str(r#"{"salt":"00ff","hash":"ab","idle":5,"scramble":false,"fails":1,"until":0}"#).unwrap();
        assert_eq!((c.idle, c.scramble, c.fails, c.uid), (5, false, 1, None));
        assert_eq!(from_hex(&c.salt), [0, 255]);
        assert_eq!(to_hex(&[0, 255]), "00ff");
    }

    #[test]
    fn delays_grow_then_wipe() {
        let mut c = LockCfg::default();
        let waits: Vec<_> = (0..WIPE_AFTER)
            .map(|_| match c.attempt(false, false, 0.0) {
                Outcome::Wrong { wait_secs, .. } => wait_secs,
                o => {
                    assert_eq!(o, Outcome::Wipe);
                    u32::MAX
                }
            })
            .collect();
        assert_eq!(waits, [0, 0, 0, 0, 15, 30, 60, 120, 240, 300, 300, u32::MAX]);
        assert_eq!(c.attempt(true, false, 0.0), Outcome::Open);
        assert_eq!(c.fails, 0);
        assert_eq!(c.attempt(false, true, 0.0), Outcome::Wipe);
    }

    #[test]
    fn waiting() {
        let c = LockCfg { until: 10_500.0, ..Default::default() };
        assert_eq!(c.wait_secs(0.0), 11);
        assert_eq!(c.wait_secs(10_500.0), 0);
        assert_eq!(LockCfg { until: 1e13, ..Default::default() }.wait_secs(0.0), 300);
        assert!(LockCfg { idle: 2, ..Default::default() }.idle_expired(0.0, 120_000.0));
        assert!(!LockCfg { idle: 0, ..Default::default() }.idle_expired(0.0, 1e12));
    }

    #[test]
    fn pins_and_hashes() {
        assert!(valid_pin("1234") && valid_pin("12345678"));
        assert!(!valid_pin("123") && !valid_pin("123456789") && !valid_pin("12a4") && !valid_pin("१२३४"));
        assert!(same_hash("abc", "abc") && !same_hash("abc", "abd") && !same_hash("abc", "ab"));
        let mut n = 7u32;
        let mut d = shuffled_digits(|| {
            n = n.wrapping_mul(1_103_515_245).wrapping_add(12345);
            n >> 8
        });
        assert_ne!(d, [1, 2, 3, 4, 5, 6, 7, 8, 9, 0]);
        d.sort_unstable();
        assert_eq!(d, (0..10).collect::<Vec<u8>>());
    }
}
