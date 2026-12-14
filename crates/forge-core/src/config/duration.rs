//! Durations as people write them in config files: `45m`, `90s`, `1h30m`.

/// Parse a duration into seconds. Units: `s`, `m`, `h`, `d`; at least one.
pub fn parse_duration(s: &str) -> Option<u64> {
    let mut total = 0u64;
    let mut digits = String::new();
    let mut saw_unit = false;
    for c in s.trim().chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        let n: u64 = digits.parse().ok()?;
        digits.clear();
        let unit = match c {
            's' => 1,
            'm' => 60,
            'h' => 3600,
            'd' => 86_400,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
        saw_unit = true;
    }
    (digits.is_empty() && saw_unit).then_some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_units_and_combinations() {
        assert_eq!(parse_duration("45m"), Some(2700));
        assert_eq!(parse_duration("1h30m"), Some(5400));
        assert_eq!(parse_duration(" 90s "), Some(90));
        assert_eq!(parse_duration("2d"), Some(172_800));
    }

    #[test]
    fn rejects_missing_or_unknown_units() {
        assert_eq!(parse_duration("45"), None);
        assert_eq!(parse_duration("m"), None);
        assert_eq!(parse_duration("5w"), None);
        assert_eq!(parse_duration("1h30"), None);
        assert_eq!(parse_duration(""), None);
    }
}
