// Friday Core
// Copyright (c) 2026 Dhruv Chawla
// SPDX-License-Identifier: MIT

//! Sums and unit changes, worked out exactly instead of guessed by the model.

/// At most four decimals, without trailing zeros.
pub fn show(n: f64) -> String {
    let digits = if n.abs() >= 1.0 { 2 } else { 4 };
    let text = format!("{n:.digits$}");
    let text = if text.contains('.') {
        text.trim_end_matches('0').trim_end_matches('.')
    } else {
        &text
    };
    if text == "-0" {
        "0".into()
    } else {
        text.into()
    }
}

/// `+ - * / ^ ( )`, `%`, and "18% of 2450".
pub fn calculate(text: &str) -> Result<f64, String> {
    let clean = text
        .to_lowercase()
        .replace("percent", "%")
        .replace(" of ", "*")
        .replace(" x ", "*")
        .replace(['×', '·'], "*")
        .replace('÷', "/")
        .replace('−', "-")
        .replace("**", "^")
        .replace([',', ' ', '='], "");
    let mut p = Parser {
        rest: clean.as_bytes(),
        depth: 0,
    };
    let sum = p
        .sum()
        .filter(|_| p.rest.is_empty())
        .ok_or(format!("I cannot work out \"{text}\"."))?;
    if sum.is_finite() {
        Ok(sum)
    } else {
        Err("That has no answer.".into())
    }
}

struct Parser<'a> {
    rest: &'a [u8],
    depth: u8,
}

impl Parser<'_> {
    fn take(&mut self, options: &[u8]) -> Option<u8> {
        let c = *self.rest.first().filter(|c| options.contains(c))?;
        self.rest = &self.rest[1..];
        Some(c)
    }

    fn sum(&mut self) -> Option<f64> {
        let mut n = self.product()?;
        while let Some(op) = self.take(b"+-") {
            let m = self.product()?;
            n = if op == b'+' { n + m } else { n - m };
        }
        Some(n)
    }

    fn product(&mut self) -> Option<f64> {
        let mut n = self.signed()?;
        while let Some(op) = self.take(b"*/") {
            let m = self.signed()?;
            n = if op == b'*' { n * m } else { n / m };
        }
        Some(n)
    }

    /// `-2^2` is -4, as in maths.
    fn signed(&mut self) -> Option<f64> {
        self.depth += 1;
        let n = if self.depth > 50 {
            None
        } else if self.take(b"-").is_some() {
            self.signed().map(|n| -n)
        } else {
            self.power()
        };
        self.depth -= 1;
        n
    }

    fn power(&mut self) -> Option<f64> {
        let base = self.atom()?;
        if self.take(b"^").is_some() {
            Some(base.powf(self.signed()?))
        } else {
            Some(base)
        }
    }

    fn atom(&mut self) -> Option<f64> {
        let n = if self.take(b"(").is_some() {
            let n = self.sum()?;
            self.take(b")")?;
            n
        } else {
            let end = self
                .rest
                .iter()
                .position(|c| !c.is_ascii_digit() && *c != b'.')
                .unwrap_or(self.rest.len());
            let n = std::str::from_utf8(&self.rest[..end]).ok()?.parse().ok()?;
            self.rest = &self.rest[end..];
            n
        };
        Some(if self.take(b"%").is_some() {
            n / 100.0
        } else {
            n
        })
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Length,
    Mass,
    Volume,
    Speed,
    Time,
    Data,
}

/// (kind, how many base units one of these is).
fn unit(name: &str) -> Option<(Kind, f64)> {
    use Kind::*;
    Some(match name {
        "mm" | "millimetre" | "millimeter" => (Length, 0.001),
        "cm" | "centimetre" | "centimeter" => (Length, 0.01),
        "m" | "metre" | "meter" => (Length, 1.0),
        "km" | "kilometre" | "kilometer" => (Length, 1000.0),
        "in" | "inch" | "inche" => (Length, 0.0254),
        "ft" | "foot" | "feet" => (Length, 0.3048),
        "yd" | "yard" => (Length, 0.9144),
        "mi" | "mile" => (Length, 1609.344),
        "mg" | "milligram" => (Mass, 1e-6),
        "g" | "gram" => (Mass, 0.001),
        "kg" | "kilogram" | "kilo" => (Mass, 1.0),
        "tonne" => (Mass, 1000.0),
        "oz" | "ounce" => (Mass, 0.028349523125),
        "lb" | "pound" => (Mass, 0.45359237),
        "ml" | "millilitre" | "milliliter" => (Volume, 0.001),
        "l" | "litre" | "liter" => (Volume, 1.0),
        "gallon" => (Volume, 3.785411784),
        "cup" => (Volume, 0.2365882365),
        "km/h" | "kmh" | "kph" => (Speed, 1.0 / 3.6),
        "mph" => (Speed, 0.44704),
        "m/s" => (Speed, 1.0),
        "knot" => (Speed, 1852.0 / 3600.0),
        "sec" | "second" => (Time, 1.0),
        "min" | "minute" => (Time, 60.0),
        "hr" | "hour" => (Time, 3600.0),
        "day" => (Time, 86400.0),
        "week" => (Time, 604800.0),
        "kb" | "kilobyte" => (Data, 1e3),
        "mb" | "megabyte" => (Data, 1e6),
        "gb" | "gigabyte" => (Data, 1e9),
        "tb" | "terabyte" => (Data, 1e12),
        _ => return None,
    })
}

fn is_money(name: &str) -> bool {
    [
        "usd",
        "inr",
        "eur",
        "gbp",
        "jpy",
        "dollar",
        "rupee",
        "euro",
        "yen",
        "pound sterling",
        "$",
        "₹",
        "€",
        "£",
    ]
    .contains(&name)
}

pub fn convert(value: f64, from: &str, to: &str) -> Result<f64, String> {
    let tidy = |t: &str| {
        let t = t.trim().to_lowercase();
        // "miles" → "mile", but "m/s" stays.
        match t.strip_suffix('s') {
            Some(one) if t.len() > 2 && !t.contains('/') => one.to_string(),
            _ => t,
        }
    };
    let (a, b) = (tidy(from), tidy(to));
    if is_money(&a) || is_money(&b) {
        return Err("I have no exchange rates: I work offline.".into());
    }
    let to_celsius = |t: &str| match t
        .trim_start_matches("degree")
        .trim_start_matches(['s', ' ', '°'])
    {
        "c" | "celsiu" | "celsius" => Some((1.0, 0.0)),
        "f" | "fahrenheit" => Some((5.0 / 9.0, -32.0)),
        "k" | "kelvin" => Some((1.0, -273.15)),
        _ => None,
    };
    if let (Some((ka, oa)), Some((kb, ob))) = (to_celsius(&a), to_celsius(&b)) {
        return Ok((value + oa) * ka / kb - ob);
    }
    match (unit(&a), unit(&b)) {
        (Some((ka, x)), Some((kb, y))) if ka == kb => Ok(value * x / y),
        _ => Err(format!("I cannot convert {from} to {to}.")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sums() {
        for (text, want) in [
            ("37 * 82", 3034.0),
            ("2 + 3 * 4", 14.0),
            ("(2 + 3) * 4", 20.0),
            ("10 - 4 - 3", 3.0),
            ("18% of 2450", 441.0),
            ("1,200 / 5", 240.0),
            ("2^3^2", 512.0),
            ("-2^2", -4.0),
            ("7 x 6", 42.0),
        ] {
            assert_eq!(calculate(text), Ok(want), "{text}");
        }
        for bad in [
            "",
            "2 +",
            "(2",
            "2 apples",
            "1/0",
            &"(".repeat(5000),
            &"-".repeat(5000),
        ] {
            assert!(calculate(bad).is_err());
        }
    }

    #[test]
    fn units() {
        let close = |v, a, b, want: f64| {
            let got = convert(v, a, b).unwrap();
            assert!((got - want).abs() < 0.01, "{v} {a} in {b}: {got}");
        };
        close(26.0, "miles", "kilometres", 41.84);
        close(100.0, "Celsius", "fahrenheit", 212.0);
        close(98.6, "F", "C", 37.0);
        close(0.0, "kelvin", "celsius", -273.15);
        close(6.0, "feet", "cm", 182.88);
        close(12.0, "inches", "feet", 1.0);
        close(10.0, "pounds", "kg", 4.54);
        close(3.0, "hours", "minutes", 180.0);
        assert!(convert(1.0, "kg", "miles").is_err());
        assert!(convert(1.0, "INR", "usd").unwrap_err().contains("offline"));
    }

    #[test]
    fn numbers_read_well() {
        assert_eq!(show(441.0), "441");
        assert_eq!(show(41.842944), "41.84");
        assert_eq!(show(0.0254), "0.0254");
        assert_eq!(show(100.0), "100");
        assert_eq!(show(-0.000001), "0");
    }
}
