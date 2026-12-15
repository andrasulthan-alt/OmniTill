//! Exact decimal numbers with four places, the finest step the database uses for money and stock.
//! Floats are never used for sums, so the till and the server always agree to the last digit.

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub};

const ONE: i64 = 10_000;

#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Dec(i64);

impl Dec {
    pub const ZERO: Dec = Dec(0);

    pub const fn int(n: i64) -> Dec {
        Dec(n.saturating_mul(ONE))
    }

    pub fn from_f64(v: f64) -> Dec {
        if v.is_finite() { Dec((v * ONE as f64).round() as i64) } else { Dec::ZERO }
    }

    pub fn to_f64(self) -> f64 {
        self.0 as f64 / ONE as f64
    }

    /// Reads what a person typed. A comma counts as the decimal point ("12,5").
    pub fn parse(s: &str) -> Option<Dec> {
        let s = s.trim().replace(',', ".");
        let (neg, body) = match s.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, s.strip_prefix('+').unwrap_or(&s)),
        };
        if body.contains(['e', 'E']) {
            return body.parse::<f64>().ok().filter(|v| v.is_finite()).map(|v| Dec::from_f64(if neg { -v } else { v }));
        }
        let (whole, frac) = body.split_once('.').unwrap_or((body, ""));
        if whole.is_empty() && frac.is_empty() {
            return None;
        }
        if !whole.bytes().chain(frac.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let whole: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
        let mut part = 0i64;
        for i in 0..4 {
            part = part * 10 + frac.as_bytes().get(i).map_or(0, |b| i64::from(b - b'0'));
        }
        if frac.as_bytes().get(4).is_some_and(|b| *b >= b'5') {
            part += 1;
        }
        let v = whole.checked_mul(ONE)?.checked_add(part)?;
        Some(Dec(if neg { -v } else { v }))
    }

    /// Like [`Dec::parse`], with zero for an empty or unreadable field.
    pub fn or_zero(s: &str) -> Dec {
        Dec::parse(s).unwrap_or_default()
    }

    pub fn times(self, qty: i64) -> Dec {
        Dec(self.0.saturating_mul(qty))
    }

    /// `rate` percent of this amount, rounded half away from zero like PostgreSQL's `round()`.
    pub fn percent(self, rate: Dec, scale: u32) -> Dec {
        let unit = step(scale);
        Dec((div_round(self.0 as i128 * rate.0 as i128, 100 * ONE as i128 * unit) * unit) as i64)
    }

    pub fn round(self, scale: u32) -> Dec {
        let unit = step(scale);
        Dec((div_round(self.0 as i128, unit) * unit) as i64)
    }

    pub fn divided_by(self, n: i64) -> Dec {
        if n == 0 { Dec::ZERO } else { Dec(div_round(self.0 as i128, n as i128) as i64) }
    }

    /// The next multiple of `by` at or above this amount.
    pub fn ceil_to(self, by: Dec) -> Dec {
        if by.0 <= 0 { self } else { Dec(self.0.div_euclid(by.0).saturating_add((self.0.rem_euclid(by.0) != 0) as i64).saturating_mul(by.0)) }
    }

    pub fn abs(self) -> Dec {
        Dec(self.0.abs())
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    pub fn is_positive(self) -> bool {
        self.0 > 0
    }

    pub fn is_negative(self) -> bool {
        self.0 < 0
    }
}

fn step(scale: u32) -> i128 {
    10i128.pow(4 - scale.min(4))
}

fn div_round(n: i128, d: i128) -> i128 {
    let (n, d) = if d < 0 { (-n, -d) } else { (n, d) };
    if n >= 0 { (n + d / 2) / d } else { -((-n + d / 2) / d) }
}

impl Add for Dec {
    type Output = Dec;
    fn add(self, o: Dec) -> Dec {
        Dec(self.0.saturating_add(o.0))
    }
}
impl Sub for Dec {
    type Output = Dec;
    fn sub(self, o: Dec) -> Dec {
        Dec(self.0.saturating_sub(o.0))
    }
}
impl Neg for Dec {
    type Output = Dec;
    fn neg(self) -> Dec {
        Dec(-self.0)
    }
}
impl AddAssign for Dec {
    fn add_assign(&mut self, o: Dec) {
        *self = *self + o;
    }
}
impl Sum for Dec {
    fn sum<I: Iterator<Item = Dec>>(it: I) -> Dec {
        it.fold(Dec::ZERO, Add::add)
    }
}

/// Plain digits without grouping: what a number field and a CSV file expect.
impl fmt::Display for Dec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let a = self.0.unsigned_abs();
        let one = ONE as u64;
        if self.0 < 0 {
            f.write_str("-")?;
        }
        write!(f, "{}", a / one)?;
        if !a.is_multiple_of(one) {
            write!(f, ".{}", format!("{:04}", a % one).trim_end_matches('0'))?;
        }
        Ok(())
    }
}
impl fmt::Debug for Dec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

impl Serialize for Dec {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.0 % ONE == 0 { s.serialize_i64(self.0 / ONE) } else { s.serialize_f64(self.to_f64()) }
    }
}
impl<'de> Deserialize<'de> for Dec {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Dec, D::Error> {
        struct V;
        impl de::Visitor<'_> for V {
            type Value = Dec;
            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a number")
            }
            fn visit_i64<E: de::Error>(self, v: i64) -> Result<Dec, E> {
                Ok(Dec::int(v))
            }
            fn visit_u64<E: de::Error>(self, v: u64) -> Result<Dec, E> {
                Ok(Dec::int(v.min(i64::MAX as u64) as i64))
            }
            fn visit_f64<E: de::Error>(self, v: f64) -> Result<Dec, E> {
                Ok(Dec::from_f64(v))
            }
            fn visit_str<E: de::Error>(self, v: &str) -> Result<Dec, E> {
                Dec::parse(v).ok_or_else(|| E::custom("not a number"))
            }
            fn visit_unit<E: de::Error>(self) -> Result<Dec, E> {
                Ok(Dec::ZERO)
            }
        }
        d.deserialize_any(V)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Dec {
        Dec::parse(s).unwrap()
    }

    #[test]
    fn reads_what_people_type() {
        assert_eq!(d("12000"), Dec::int(12000));
        assert_eq!(d(" 12,5 ").to_string(), "12.5");
        assert_eq!(d(".5").to_string(), "0.5");
        assert_eq!(d("-3.25").to_string(), "-3.25");
        assert_eq!(d("1e3"), Dec::int(1000));
        assert_eq!(d("0.00005").to_string(), "0.0001");
        for bad in ["", "-", "abc", "1.2.3", "12a", "99999999999999999999"] {
            assert_eq!(Dec::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn rounds_like_postgres() {
        assert_eq!(d("2.5").round(0), Dec::int(3));
        assert_eq!(d("-2.5").round(0), Dec::int(-3));
        assert_eq!(d("1.005").round(2), d("1.01")); // the classic float mistake
        assert_eq!(d("10.05").percent(Dec::int(50), 2), d("5.03"));
        assert_eq!(Dec::int(60000).percent(d("5"), 0), Dec::int(3000));
        assert_eq!(Dec::int(10).divided_by(3).to_string(), "3.3333");
        assert_eq!(Dec::int(10).divided_by(0), Dec::ZERO);
    }

    #[test]
    fn survives_json() {
        let v: Vec<Dec> = serde_json::from_str(r#"[28000.00, 5, "7.5", -1.25, null]"#).unwrap();
        assert_eq!(v, vec![Dec::int(28000), Dec::int(5), d("7.5"), d("-1.25"), Dec::ZERO]);
        assert_eq!(serde_json::to_string(&v).unwrap(), "[28000,5,7.5,-1.25,0]");
    }

    #[test]
    fn next_round_note() {
        assert_eq!(Dec::int(79000).ceil_to(Dec::int(50000)), Dec::int(100000));
        assert_eq!(Dec::int(50000).ceil_to(Dec::int(50000)), Dec::int(50000));
    }
}
