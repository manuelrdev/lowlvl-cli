// SPDX-License-Identifier: Apache-2.0
//! IEC 60062 resistor color code (4-band and 5-band) and ohm formatting.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    Silver,
    Gold,
    Black,
    Brown,
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Violet,
    Grey,
    White,
}

const DIGITS: [Band; 10] = [
    Band::Black,
    Band::Brown,
    Band::Red,
    Band::Orange,
    Band::Yellow,
    Band::Green,
    Band::Blue,
    Band::Violet,
    Band::Grey,
    Band::White,
];

impl Band {
    pub fn name(self) -> &'static str {
        match self {
            Band::Silver => "silver",
            Band::Gold => "gold",
            Band::Black => "black",
            Band::Brown => "brown",
            Band::Red => "red",
            Band::Orange => "orange",
            Band::Yellow => "yellow",
            Band::Green => "green",
            Band::Blue => "blue",
            Band::Violet => "violet",
            Band::Grey => "grey",
            Band::White => "white",
        }
    }

    /// Display color, 0xRRGGBB.
    pub fn rgb(self) -> u32 {
        match self {
            Band::Silver => 0xC0C0C8,
            Band::Gold => 0xCFA22E,
            Band::Black => 0x1A1A1A,
            Band::Brown => 0x7A4A22,
            Band::Red => 0xD32F2F,
            Band::Orange => 0xF57C00,
            Band::Yellow => 0xFBC02D,
            Band::Green => 0x388E3C,
            Band::Blue => 0x1E63C8,
            Band::Violet => 0x7B1FA2,
            Band::Grey => 0x8A8A8A,
            Band::White => 0xF5F5F5,
        }
    }

    fn multiplier(exp: i32) -> Option<Band> {
        match exp {
            -2 => Some(Band::Silver),
            -1 => Some(Band::Gold),
            0..=9 => Some(DIGITS[exp as usize]),
            _ => None,
        }
    }
}

/// Bands for `ohms`: 4-band = 2 digits, multiplier, gold (±5 %);
/// 5-band = 3 digits, multiplier, brown (±1 %). `None` outside 0.1 Ω–99 GΩ.
pub fn bands(ohms: f64, five: bool) -> Option<Vec<Band>> {
    if !ohms.is_finite() || ohms <= 0.0 {
        return None;
    }
    let n = if five { 3 } else { 2 };
    let mut exp = ohms.log10().floor() as i32 - (n - 1);
    let mut mantissa = (ohms / 10f64.powi(exp)).round() as u64;
    if mantissa >= 10u64.pow(n as u32) {
        mantissa /= 10;
        exp += 1;
    }
    // values with too few significant digits for the band count
    while exp < -2 && mantissa.is_multiple_of(10) {
        mantissa /= 10;
        exp += 1;
    }
    let mult = Band::multiplier(exp)?;
    let mut out = Vec::with_capacity(n as usize + 2);
    let s = format!("{mantissa:0width$}", width = n as usize);
    if s.len() != n as usize {
        return None;
    }
    for c in s.bytes() {
        out.push(DIGITS[(c - b'0') as usize]);
    }
    out.push(mult);
    out.push(if five { Band::Brown } else { Band::Gold });
    Some(out)
}

/// The resistance the bands encode (tolerance band ignored).
pub fn value_of(bands: &[Band]) -> Option<f64> {
    if !(4..=5).contains(&bands.len()) {
        return None;
    }
    let digits = &bands[..bands.len() - 2];
    let mut m = 0f64;
    for b in digits {
        m = m * 10.0 + DIGITS.iter().position(|d| d == b)? as f64;
    }
    let exp = match bands[bands.len() - 2] {
        Band::Silver => -2,
        Band::Gold => -1,
        b => DIGITS.iter().position(|d| *d == b)? as i32,
    };
    Some(m * 10f64.powi(exp))
}

/// `4.7kΩ`, `220Ω`, `1MΩ`, `4.7Ω`.
pub fn format_ohms(ohms: f64) -> String {
    let (v, unit) = if ohms >= 1e6 {
        (ohms / 1e6, "M")
    } else if ohms >= 1e3 {
        (ohms / 1e3, "k")
    } else {
        (ohms, "")
    };
    let s = format!("{v:.2}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    format!("{s}{unit}Ω")
}

/// Parse `4.7k`, `4k7`, `220`, `1M`, `10 kΩ`, `4R7`.
pub fn parse_ohms(s: &str) -> Option<f64> {
    let s: String = s
        .chars()
        .filter(|c| !c.is_whitespace() && *c != 'Ω' && *c != '\u{2126}')
        .collect();
    let lower = s.to_ascii_lowercase();
    let raw = ["ohms", "ohm"]
        .iter()
        .find_map(|suffix| {
            lower
                .strip_suffix(suffix)
                .map(|_| &s[..s.len() - suffix.len()])
        })
        .unwrap_or(&s);
    let (num, mult) = match raw.find(['k', 'K', 'M', 'R', 'r', 'G']) {
        Some(i) => {
            let m = match &raw[i..=i] {
                "k" | "K" => 1e3,
                "M" => 1e6,
                "G" => 1e9,
                _ => 1.0,
            };
            let rest = &raw[i + 1..];
            let head = &raw[..i];
            let joined = if rest.is_empty() {
                head.to_string()
            } else {
                format!("{head}.{rest}")
            };
            (joined, m)
        }
        None => (raw.to_string(), 1.0),
    };
    let v: f64 = num.parse().ok()?;
    let v = v * mult;
    (v.is_finite() && v > 0.0).then_some(v)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Band::*;

    #[test]
    fn four_band_values() {
        for (ohms, want) in [
            (220.0, vec![Red, Red, Brown, Gold]),
            (1_000.0, vec![Brown, Black, Red, Gold]),
            (4_700.0, vec![Yellow, Violet, Red, Gold]),
            (10_000.0, vec![Brown, Black, Orange, Gold]),
            (1_000_000.0, vec![Brown, Black, Green, Gold]),
            (4.7, vec![Yellow, Violet, Gold, Gold]),
        ] {
            let got = bands(ohms, false).unwrap();
            assert_eq!(got, want, "{ohms}");
            assert!((value_of(&got).unwrap() - ohms).abs() < 1e-9 * ohms);
        }
    }

    #[test]
    fn five_band_values() {
        for (ohms, want) in [
            (220.0, vec![Red, Red, Black, Black, Brown]),
            (1_000.0, vec![Brown, Black, Black, Brown, Brown]),
            (4_700.0, vec![Yellow, Violet, Black, Brown, Brown]),
            (10_000.0, vec![Brown, Black, Black, Red, Brown]),
            (1_000_000.0, vec![Brown, Black, Black, Yellow, Brown]),
            (4.7, vec![Yellow, Violet, Black, Silver, Brown]),
        ] {
            let got = bands(ohms, true).unwrap();
            assert_eq!(got, want, "{ohms}");
            assert!((value_of(&got).unwrap() - ohms).abs() < 1e-9 * ohms);
        }
    }

    #[test]
    fn range_and_rounding() {
        assert_eq!(bands(0.0, false), None);
        assert_eq!(bands(f64::NAN, false), None);
        assert_eq!(bands(1.0, false).unwrap(), vec![Brown, Black, Gold, Gold]);
        assert_eq!(bands(10e6, false).unwrap(), vec![Brown, Black, Blue, Gold]);
        // 999.6 rounds up to 1.0k, not "100" with the wrong multiplier
        assert_eq!(bands(999.6, false).unwrap(), vec![Brown, Black, Red, Gold]);
    }

    #[test]
    fn format_and_parse() {
        assert_eq!(format_ohms(4700.0), "4.7kΩ");
        assert_eq!(format_ohms(220.0), "220Ω");
        assert_eq!(format_ohms(1e6), "1MΩ");
        assert_eq!(format_ohms(4.7), "4.7Ω");
        assert_eq!(parse_ohms("4.7k"), Some(4700.0));
        assert_eq!(parse_ohms("4k7"), Some(4700.0));
        assert_eq!(parse_ohms("10 kΩ"), Some(10_000.0));
        assert_eq!(parse_ohms("4R7"), Some(4.7));
        assert_eq!(parse_ohms("1M"), Some(1e6));
        assert_eq!(parse_ohms("220"), Some(220.0));
        assert_eq!(parse_ohms("330 ohms"), Some(330.0));
        assert_eq!(parse_ohms("-5"), None);
        assert_eq!(parse_ohms("abc"), None);
    }
}
