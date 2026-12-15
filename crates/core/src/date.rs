//! Calendar dates as `YYYY-MM-DD` text, the form the database and date fields both use.

const DAY_MS: i64 = 86_400_000;

fn civil_to_days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn days_to_civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

/// Days since 1970-01-01, or `None` when the text is not a real date.
pub fn days(iso: &str) -> Option<i64> {
    let mut p = iso.get(..10)?.split('-');
    let (y, m, d) = (p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?);
    let n = civil_to_days(y, m, d);
    (days_to_civil(n) == (y, m, d)).then_some(n)
}

pub fn from_days(n: i64) -> String {
    let (y, m, d) = days_to_civil(n);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn add_days(iso: &str, n: i64) -> String {
    days(iso).map_or_else(|| iso.to_string(), |d| from_days(d + n))
}

/// Nights between check-in and check-out. Zero or less means the dates are not usable.
pub fn nights(check_in: &str, check_out: &str) -> i64 {
    match (days(check_in), days(check_out)) {
        (Some(a), Some(b)) => b - a,
        _ => 0,
    }
}

pub fn month_start(iso: &str) -> String {
    format!("{}-01", iso.get(..7).unwrap_or(iso))
}

/// `YYYY-MM-DD HH:MM:SS` read as if it were UTC, in milliseconds.
pub fn stamp_ms(s: &str) -> Option<i64> {
    let d = days(s)?;
    let mut t = s.get(11..19)?.split(':').map(|x| x.parse::<i64>().ok());
    let (h, m, sec) = (t.next()??, t.next()??, t.next()??);
    Some(d * DAY_MS + ((h * 60 + m) * 60 + sec) * 1000)
}

pub fn iso_utc(ms: i64) -> String {
    let (day, t) = (ms.div_euclid(DAY_MS), ms.rem_euclid(DAY_MS));
    format!("{}T{:02}:{:02}:{:02}.{:03}Z", from_days(day), t / 3_600_000, t / 60_000 % 60, t / 1000 % 60, t % 1000)
}

/// The moment a calendar day starts in a time zone. `local_stamp` says what the clock on the wall
/// shows there at a given moment. Asked twice, so days with a clock change come out right.
pub fn day_start_ms(iso: &str, local_stamp: impl Fn(i64) -> String) -> Option<i64> {
    let wall = days(iso)? * DAY_MS;
    let mut at = wall;
    for _ in 0..2 {
        at = wall - (stamp_ms(&local_stamp(at))? - at);
    }
    Some(at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(add_days("2026-12-31", 1), "2027-01-01");
        assert_eq!(add_days("2028-03-01", -1), "2028-02-29");
        assert_eq!(add_days("2026-03-01", -1), "2026-02-28");
        assert_eq!(nights("2026-12-30", "2027-01-02"), 3);
        assert_eq!(nights("2026-12-30", ""), 0);
        assert_eq!(month_start("2026-12-15"), "2026-12-01");
        for bad in ["2026-02-30", "2026-13-01", "hello", "2026-1-1", ""] {
            assert_eq!(days(bad), None, "{bad}");
        }
        for n in (-200_000..200_000).step_by(37) {
            assert_eq!(days(&from_days(n)), Some(n));
        }
    }

    #[test]
    fn moments() {
        assert_eq!(stamp_ms("1970-01-02 01:02:03"), Some(90_123_000));
        assert_eq!(iso_utc(90_123_004), "1970-01-02T01:02:03.004Z");
    }

    #[test]
    fn day_start_in_a_time_zone() {
        let zone = |hours: i64| move |ms: i64| iso_utc(ms + hours * 3_600_000).replace('T', " ");
        assert_eq!(iso_utc(day_start_ms("2026-12-15", zone(7)).unwrap()), "2026-12-14T17:00:00.000Z");
        assert_eq!(iso_utc(day_start_ms("2026-12-15", zone(14)).unwrap()), "2026-12-14T10:00:00.000Z");
        assert_eq!(iso_utc(day_start_ms("2026-12-15", zone(-11)).unwrap()), "2026-12-15T11:00:00.000Z");
        // clocks go from UTC+1 to UTC+2 at 01:00 UTC on 29 March
        let switch = stamp_ms("2026-03-29 01:00:00").unwrap();
        let dst = |ms: i64| iso_utc(ms + if ms < switch { 3_600_000 } else { 7_200_000 }).replace('T', " ");
        assert_eq!(iso_utc(day_start_ms("2026-03-29", dst).unwrap()), "2026-03-28T23:00:00.000Z");
        assert_eq!(iso_utc(day_start_ms("2026-03-30", dst).unwrap()), "2026-03-29T22:00:00.000Z");
    }
}
