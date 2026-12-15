//! Small text jobs: receipt numbers, CSV, ids.

/// One CSV cell. A leading `=`, `+`, `-` or `@` gets a quote mark in front, so a spreadsheet shows a
/// guest's name instead of running it as a formula.
pub fn csv_cell(s: &str) -> String {
    let safe = if s.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{s}") } else { s.to_string() };
    if safe.contains([',', '"', '\n', '\r']) { format!("\"{}\"", safe.replace('"', "\"\"")) } else { safe }
}

pub fn csv(rows: impl IntoIterator<Item = Vec<String>>) -> String {
    rows.into_iter().map(|r| r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(",")).collect::<Vec<_>>().join("\r\n")
}

/// `OT-261215-3FA9C`: the business date and five random characters.
pub fn receipt_no(day: &str, random: [u8; 3]) -> String {
    let date: String = day.chars().filter(char::is_ascii_digit).skip(2).take(6).collect();
    let tail = format!("{:02X}{:02X}{:02X}", random[0], random[1], random[2]);
    format!("OT-{date}-{}", &tail[..5])
}

pub fn uuid_v4(mut b: [u8; 16]) -> String {
    b[6] = b[6] & 0x0f | 0x40;
    b[8] = b[8] & 0x3f | 0x80;
    let h = crate::lock::to_hex(&b);
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}

/// An id for a new category: from its name, or numbered when that is taken.
pub fn category_id(name: &str, taken: &[&str]) -> String {
    let mut slug = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            slug.push(c)
        } else if !slug.ends_with('-') && !slug.is_empty() {
            slug.push('-')
        }
    }
    slug.truncate(30);
    let slug = match slug.trim_end_matches('-') {
        "" => "category",
        s => s,
    };
    (1..).map(|n| if n == 1 { slug.to_string() } else { format!("{slug}-{n}") }).find(|id| !taken.contains(&id.as_str())).unwrap_or_default()
}

/// Two letters for a card without a photo.
pub fn initials(s: &str) -> String {
    s.split_whitespace().take(2).filter_map(|w| w.chars().next()).flat_map(char::to_uppercase).collect()
}

pub fn plural(n: i64, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_is_safe_to_open() {
        assert_eq!(csv_cell("=HYPERLINK(1)"), "'=HYPERLINK(1)");
        assert_eq!(csv_cell("a,\"b\""), "\"a,\"\"b\"\"\"");
        assert_eq!(csv([vec!["a".into(), "b,c".into()], vec!["1".into(), String::new()]]), "a,\"b,c\"\r\n1,");
    }

    #[test]
    fn ids() {
        assert_eq!(receipt_no("2026-12-15", [0x3f, 0xa9, 0xc0]), "OT-261215-3FA9C");
        assert_eq!(uuid_v4([0xff; 16]), "ffffffff-ffff-4fff-bfff-ffffffffffff");
        assert_eq!(category_id("Hot  Drinks!", &[]), "hot-drinks");
        assert_eq!(category_id("Hot Drinks", &["hot-drinks", "hot-drinks-2"]), "hot-drinks-3");
        assert_eq!(category_id("コーヒー", &[]), "category");
        assert_eq!(initials("palm sugar latte"), "PS");
        assert_eq!(initials(""), "");
    }
}
