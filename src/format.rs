//! Numbers and sizes as people read them.

/// "1,234"
pub fn number(value: usize) -> String {
    let digits = value.to_string();
    let mut result = String::new();
    for (position, digit) in digits.chars().enumerate() {
        if position > 0 && (digits.len() - position).is_multiple_of(3) {
            result.push(',');
        }
        result.push(digit);
    }
    result
}

/// "1 train", "1,234 trains", "2 dependencies"
pub fn count(value: usize, word: &str) -> String {
    let word = match word.strip_suffix('y') {
        _ if value == 1 => word.to_string(),
        Some(start) => format!("{start}ies"),
        None => format!("{word}s"),
    };
    format!("{} {word}", number(value))
}

/// "889 KB", "3.2 MB", "1.1 GB"
pub fn size(bytes: u64) -> String {
    let kilobytes = bytes as f64 / 1024.0;
    let megabytes = kilobytes / 1024.0;
    match megabytes {
        _ if kilobytes < 1000.0 => format!("{:.0} KB", kilobytes.ceil()),
        _ if megabytes < 10.0 => format!("{megabytes:.1} MB"),
        _ if megabytes < 1000.0 => format!("{megabytes:.0} MB"),
        _ => format!("{:.1} GB", megabytes / 1024.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_readable() {
        assert_eq!(number(0), "0");
        assert_eq!(number(1234567), "1,234,567");
        assert_eq!(count(1, "train"), "1 train");
        assert_eq!(count(2000, "part"), "2,000 parts");
        assert_eq!(count(1, "dependency"), "1 dependency");
        assert_eq!(count(2, "dependency"), "2 dependencies");
        assert_eq!(size(500), "1 KB");
        assert_eq!(size(3_300_000), "3.1 MB");
        assert_eq!(size(2_000_000_000), "1.9 GB");
    }
}
