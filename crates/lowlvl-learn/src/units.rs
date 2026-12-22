// SPDX-License-Identifier: Apache-2.0
//! Numbers with engineering prefixes and units: `4.7 kohm`, `20mA`, `0x1B`.

fn aliases(unit: &str) -> &[&str] {
    match unit {
        "ohm" => &["ohm", "ohms", "Ohm", "Ohms", "Ω", "Ω"],
        "V" => &["V", "v", "volt", "volts"],
        "A" => &["A", "amp", "amps"],
        "W" => &["W", "watt", "watts"],
        "F" => &["F", "farad", "farads"],
        "H" => &["H", "henry"],
        "Hz" => &["Hz", "hz", "HZ"],
        "s" => &["s", "sec", "second", "seconds"],
        "%" => &["%"],
        "baud" => &["baud", "Bd"],
        "bit" => &["bit", "bits"],
        "byte" => &["byte", "bytes", "B"],
        _ => &[],
    }
}

pub fn known_unit(unit: &str) -> bool {
    unit.is_empty() || !aliases(unit).is_empty()
}

/// Case matters: `m` is milli, `M` is mega.
fn prefix(c: char) -> Option<f64> {
    Some(match c {
        'p' => 1e-12,
        'n' => 1e-9,
        'u' | 'µ' | 'μ' => 1e-6,
        'm' => 1e-3,
        'k' | 'K' => 1e3,
        'M' => 1e6,
        'G' => 1e9,
        _ => return None,
    })
}

/// Split the leading number off `s`.
fn number(s: &str) -> Result<(f64, &str), String> {
    let bad = || format!("{s:?} is not a number");
    for (tag, radix) in [("0x", 16), ("0X", 16), ("0b", 2), ("0B", 2)] {
        if let Some(rest) = s.strip_prefix(tag) {
            let end = rest
                .find(|c: char| !c.is_digit(radix) && c != '_')
                .unwrap_or(rest.len());
            let digits = rest[..end].replace('_', "");
            let v = u32::from_str_radix(&digits, radix).map_err(|_| bad())?;
            return Ok((v as f64, &rest[end..]));
        }
    }
    let b = s.as_bytes();
    let mut end = 0;
    while end < b.len() {
        let exponent = matches!(b[end], b'e' | b'E')
            && b.get(end + 1).is_some_and(|n| {
                n.is_ascii_digit()
                    || matches!(n, b'+' | b'-') && b.get(end + 2).is_some_and(u8::is_ascii_digit)
            });
        if exponent {
            end += 2;
        } else if b[end].is_ascii_digit() || b[end] == b'.' || (end == 0 && b"+-".contains(&b[end]))
        {
            end += 1;
        } else {
            break;
        }
    }
    let v: f64 = s[..end].parse().map_err(|_| bad())?;
    if v.is_finite() {
        Ok((v, &s[end..]))
    } else {
        Err(bad())
    }
}

/// Parse `text` as a quantity in `unit` (empty = a plain number). A missing
/// or wrong unit is an error: units are part of the answer.
pub fn parse(text: &str, unit: &str) -> Result<f64, String> {
    let text = text.trim();
    let (v, rest) = number(text)?;
    let rest = rest.trim();
    if unit.is_empty() {
        return if rest.is_empty() {
            Ok(v)
        } else {
            Err(format!(
                "{text:?}: a plain number is expected, without {rest:?}"
            ))
        };
    }
    if aliases(unit).contains(&rest) {
        return Ok(v);
    }
    let mut chars = rest.chars();
    match chars.next().and_then(prefix) {
        Some(f) if aliases(unit).contains(&chars.as_str()) => Ok(v * f),
        _ if rest.is_empty() => Err(format!("{text:?} has no unit; the answer is in {unit}")),
        _ => Err(format!(
            "{rest:?} is not a unit of this answer; use {unit}, e.g. m{unit} or k{unit}"
        )),
    }
}

/// A component value in a netlist: `330`, `4.7k`, `10u`, `1Meg`, `100nF`.
pub fn component(text: &str) -> Result<f64, String> {
    let (v, rest) = number(text)?;
    if rest.to_ascii_lowercase().starts_with("meg") {
        return Ok(v * 1e6);
    }
    let unit = |s: &str| {
        s.is_empty()
            || ["ohm", "F", "V", "s"]
                .iter()
                .any(|u| aliases(u).contains(&s))
    };
    if unit(rest) {
        return Ok(v);
    }
    let mut chars = rest.chars();
    match chars.next().and_then(prefix) {
        Some(f) if unit(chars.as_str()) => Ok(v * f),
        _ => Err(format!("{text:?} is not a component value")),
    }
}

/// `value` with a prefix that keeps it readable: `0.0047 A` → `4.7 mA`.
pub fn show(value: f64, unit: &str) -> String {
    let trim = |v: f64| {
        let s = format!("{v:.4}");
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if unit.is_empty() || unit == "%" || value == 0.0 {
        return format!("{} {unit}", trim(value)).trim_end().into();
    }
    let steps = [
        (1e9, "G"),
        (1e6, "M"),
        (1e3, "k"),
        (1.0, ""),
        (1e-3, "m"),
        (1e-6, "µ"),
        (1e-9, "n"),
    ];
    let (f, p) = steps
        .into_iter()
        .find(|(f, _)| value.abs() >= *f * 0.99999)
        .unwrap_or((1e-12, "p"));
    format!("{} {p}{unit}", trim(value / f))
}

/// Within `tolerance` (a fraction) of `want`; absolute around zero.
pub fn close(got: f64, want: f64, tolerance: f64) -> bool {
    let scale = if want == 0.0 { 1.0 } else { want.abs() };
    (got - want).abs() <= tolerance * scale + 1e-12 * scale
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_need_their_unit() {
        let ok = |s, u, v: f64| assert!(close(parse(s, u).unwrap(), v, 1e-9), "{s}");
        ok("150 ohm", "ohm", 150.0);
        ok("4.7kΩ", "ohm", 4700.0);
        ok("1 Mohm", "ohm", 1e6);
        ok("1 mohm", "ohm", 1e-3);
        ok("20mA", "A", 0.02);
        ok(" 2e-2 A ", "A", 0.02);
        ok("-3.3 V", "V", -3.3);
        ok("10 µs", "s", 1e-5);
        ok("50%", "%", 50.0);
        ok("0x1B", "", 27.0);
        ok("0b1010_0001", "", 161.0);
        for (s, u) in [
            ("150", "ohm"),
            ("150 V", "ohm"),
            ("4.7k", "ohm"),
            ("abc", "V"),
            ("", "V"),
            ("5 V", ""),
            ("0x", ""),
            ("nan", ""),
            ("1e", "V"),
        ] {
            assert!(parse(s, u).is_err(), "{s:?} in {u:?}");
        }
        assert!(parse("150", "ohm").unwrap_err().contains("no unit"));
    }

    #[test]
    fn component_values_and_display() {
        assert!(close(component("4.7k").unwrap(), 4700.0, 1e-9));
        assert!(close(component("1Meg").unwrap(), 1e6, 1e-9));
        assert!(close(component("100nF").unwrap(), 1e-7, 1e-9));
        assert_eq!(component("330").unwrap(), 330.0);
        assert!(component("33x").is_err());
        assert_eq!(show(0.0047, "A"), "4.7 mA");
        assert_eq!(show(1e6, "ohm"), "1 Mohm");
        assert_eq!(show(0.0, "V"), "0 V");
        assert_eq!(show(27.0, ""), "27");
        assert!(close(0.0, 0.0, 0.02) && !close(0.1, 0.0, 0.02));
    }
}
