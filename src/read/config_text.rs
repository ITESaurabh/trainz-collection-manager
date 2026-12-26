//! Turns the tags of a .cdp back into the config.txt they were made from.

use super::tags::{Tag, Value};

const LINE_END: &[u8] = b"\r\n";

pub fn write(tags: &[Tag]) -> Vec<u8> {
    let mut output = Vec::new();
    write_level(tags, 0, &mut output);
    output
}

fn write_level(tags: &[Tag], depth: usize, output: &mut Vec<u8>) {
    let indent = "  ".repeat(depth);
    for tag in tags {
        // These only matter inside a .cdp and never were in the config.txt.
        if matches!(tag.name, b"files" | b"compression" | b"dsid") {
            continue;
        }
        if let Value::Binary(_) = tag.value {
            continue;
        }
        output.extend(indent.as_bytes());
        output.extend(tag.name);
        if let Value::Group(children) = &tag.value {
            output.extend(LINE_END);
            output.extend(indent.as_bytes());
            output.extend(b"{\r\n");
            write_level(children, depth + 1, output);
            output.extend(indent.as_bytes());
            output.extend(b"}\r\n");
        } else {
            output.push(b' ');
            write_value(&tag.value, output);
            output.extend(LINE_END);
        }
    }
}

fn write_value(value: &Value, output: &mut Vec<u8>) {
    match value {
        Value::Integers(numbers) => {
            let texts: Vec<String> = numbers.iter().map(i32::to_string).collect();
            output.extend(texts.join(",").as_bytes());
        }
        Value::Decimals(numbers) => {
            let texts: Vec<String> = numbers.iter().map(|&number| decimal_text(number)).collect();
            output.extend(texts.join(",").as_bytes());
        }
        Value::Text(text) => write_quoted(text, output),
        Value::Id(user, item) => output.extend(id_text(*user, *item).as_bytes()),
        Value::Group(_) | Value::Binary(_) | Value::Nothing => {}
    }
}

/// A quote inside the text would end it early, so it becomes an apostrophe.
fn write_quoted(text: &[u8], output: &mut Vec<u8>) {
    let end = text
        .iter()
        .rposition(|&byte| byte != 0)
        .map_or(0, |last| last + 1);
    output.push(b'"');
    output.extend(
        text[..end]
            .iter()
            .map(|&byte| if byte == b'"' { b'\'' } else { byte }),
    );
    output.push(b'"');
}

/// Auran's own items have user numbers just below zero, and no version.
const LOWEST_AURAN_USER: i32 = -1000;

/// The version is packed into the upper 7 bits of the user number. With the
/// highest version, 127, that makes the number negative as well.
fn id_text(user: i32, item: i32) -> String {
    if (LOWEST_AURAN_USER..0).contains(&user) {
        return format!("<kuid:{user}:{item}>");
    }
    let version = user as u32 >> 25;
    let user = user & 0x01FF_FFFF;
    let item = item as u32;
    if version == 0 {
        format!("<kuid:{user}:{item}>")
    } else {
        format!("<kuid2:{user}:{item}:{version}>")
    }
}

/// Writes 7 digits, and at most 6 of them after the point: 0.1 is stored as
/// 0.100000001490116 and has to come out as 0.1 again.
fn decimal_text(number: f32) -> String {
    // A 5 at the end has to round up, but Rust rounds it to the even
    // neighbour. The next higher number is just past the 5.
    let past_half = f64::from(number.abs()).next_up();
    let seven_digits = format!("{past_half:.6e}");
    let Some((digits, exponent)) = seven_digits.split_once('e') else {
        return number.to_string(); // "NaN" and "inf" have no exponent
    };
    let exponent: i32 = exponent.parse().unwrap_or(0);
    let rounded = if exponent >= 0 {
        parse(&seven_digits)
    } else {
        parse(&format!("{digits}e{}", exponent + 6)).round() / 1e6
    };
    // Adding zero turns -0 into 0.
    (rounded.copysign(f64::from(number)) + 0.0).to_string()
}

fn parse(number: &str) -> f64 {
    number.parse().unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decimals_look_like_in_the_original() {
        for (number, text) in [
            (0.1, "0.1"),
            (-2.5, "-2.5"),
            (0.0, "0"),
            (-0.0, "0"),
            (1.0 / 3.0, "0.333333"),
            (200.0 / 3.0, "66.66666"),
            (0.0000001, "0"),
            (-0.0000001, "0"),
            (0.0000005, "0.000001"),
            (1234567.8, "1234568"),
            (13113.125, "13113.13"),
            (1e10, "10000000000"),
        ] {
            assert_eq!(decimal_text(number), text);
        }
    }

    #[test]
    fn ids_show_their_version() {
        assert_eq!(id_text(1234, 5), "<kuid:1234:5>");
        assert_eq!(id_text(1234 | 6 << 25, 5), "<kuid2:1234:5:6>");
        let highest = (1234 | 127u32 << 25) as i32;
        assert_eq!(id_text(highest, 5), "<kuid2:1234:5:127>");
        assert_eq!(id_text(-1, 5), "<kuid:-1:5>");
        assert_eq!(id_text(1234, -1), "<kuid:1234:4294967295>");
    }
}
