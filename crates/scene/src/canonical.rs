//! The canonical form of a scene (decision D12).
//!
//! Rules, applied to the validated scene with every default filled in:
//!
//! - JSON with no whitespace; object keys sorted by their UTF-8 bytes; array
//!   order kept.
//! - Every field is written, including defaulted ones, so an omitted default
//!   and an explicit default canonicalise identically. Absent optional
//!   values (an entity without `id`) are omitted, never `null`.
//! - Integer fields (`schema_version`, `width`, `max_steps`) are written as
//!   decimal integers; float fields always as floats, so `1` and `1.0` in a
//!   float field are the same scene.
//! - Floats are written by the `ryu` crate: the shortest decimal that
//!   round-trips (ties between equally short candidates go to the even
//!   digit), in plain notation when 10^-5 <= |x| < 10^16 (`10000.0`, `0.01`,
//!   `1.5`), otherwise as `d.ddde<exp>` with no `+` (`1e-12`, `1e16`).
//!   −0.0 is written `0.0`. NaN and the infinities cannot occur (parsing and
//!   validation reject them; the writer refuses them as a last line of
//!   defence).
//! - Strings escape `"` and `\` and the control characters below U+0020
//!   (`\b \f \n \r \t`, the rest as `\u00xx`); everything else is raw UTF-8.
//!
//! The writer is implemented here and calls `ryu` directly rather than
//! borrowing serde_json's output, so a change of serde_json's formatter (it
//! moved from `ryu` to `zmij`, which writes `1e+16`) cannot change revision
//! ids. The standard library's `{:e}` is no substitute: it breaks digit
//! ties upward (`1658206780088562.3` where ryu writes `…562.2`).

use std::fmt::Write as _;

use serde_json::{Number, Value};

use crate::model::Scene;

/// The canonical JSON text of a validated scene. Fails only on a value the
/// canonical form cannot represent, which validation already excludes.
pub(crate) fn to_string(scene: &Scene) -> Result<String, String> {
    let value = serde_json::to_value(scene).map_err(|e| e.to_string())?;
    let mut out = String::new();
    write_value(&mut out, &value)?;
    Ok(out)
}

fn write_value(out: &mut String, value: &Value) -> Result<(), String> {
    match value {
        // serde_json turns a non-finite f64 into null; the scene model has
        // no nullable field, so null can only mean that.
        Value::Null => return Err("a number is not finite".to_owned()),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => write_number(out, n)?,
        Value::String(s) => write_string(out, s),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, item)?;
            }
            out.push(']');
        }
        Value::Object(fields) => {
            let mut keys: Vec<&String> = fields.keys().collect();
            keys.sort_unstable();
            out.push('{');
            for (i, key) in keys.into_iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, key);
                out.push(':');
                write_value(out, &fields[key])?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_number(out: &mut String, n: &Number) -> Result<(), String> {
    if let Some(u) = n.as_u64() {
        let _ = write!(out, "{u}");
    } else if let Some(i) = n.as_i64() {
        let _ = write!(out, "{i}");
    } else {
        match n.as_f64() {
            Some(f) if f.is_finite() => out.push_str(&format_f64(f)),
            _ => return Err(format!("number {n} is not a finite f64")),
        }
    }
    Ok(())
}

fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// The canonical text of a float: ryu's shortest round-trip form, with −0.0
/// written `0.0`. NaN and the infinities are written as Rust does (callers
/// exclude them; they never reach canonical bytes).
pub(crate) fn format_f64(x: f64) -> String {
    if x == 0.0 {
        return "0.0".to_owned();
    }
    if !x.is_finite() {
        return format!("{x}");
    }
    ryu::Buffer::new().format_finite(x).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn floats_use_the_ryu_layout() {
        let cases: &[(f64, &str)] = &[
            (0.0, "0.0"),
            (-0.0, "0.0"),
            (1.0, "1.0"),
            (-1.0, "-1.0"),
            (1.5, "1.5"),
            (30.0, "30.0"),
            (-30.0, "-30.0"),
            (10000.0, "10000.0"),
            (0.01, "0.01"),
            (1e-5, "0.00001"),
            (1.5e-5, "0.000015"),
            (1e-6, "1e-6"),
            (1e-9, "1e-9"),
            (1e-12, "1e-12"),
            (1.25e-12, "1.25e-12"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e16"),
            (1.5e16, "1.5e16"),
            (123456789.125, "123456789.125"),
            (0.1 + 0.2, "0.30000000000000004"),
            (f64::MAX, "1.7976931348623157e308"),
            (f64::MIN_POSITIVE, "2.2250738585072014e-308"),
            (5e-324, "5e-324"),
            // Exactly …562.25: two 17-digit candidates, ties go to even.
            (f64::from_bits(0x4317_9085_685d_83c9), "1658206780088562.2"),
        ];
        for &(x, expected) in cases {
            assert_eq!(format_f64(x), expected, "formatting {x:e}");
        }
    }

    /// The layout agrees with serde_json's own float output (zmij at the
    /// time of writing, which differs from ryu only by writing `e+`), and
    /// every output parses back to the same f64.
    #[test]
    fn floats_match_serde_json_and_round_trip() {
        let mut state = 0x9E37_79B9_7F4A_7C15_u64;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for i in 0..200_000 {
            let x = if i % 2 == 0 {
                f64::from_bits(next())
            } else {
                // Short decimals, the kind people type into scene files.
                let mantissa = (next() % 100_000) as f64;
                let exponent = (next() % 40) as i32 - 20;
                mantissa * 10f64.powi(exponent)
            };
            if !x.is_finite() || x == 0.0 {
                continue;
            }
            let ours = format_f64(x);
            let theirs = serde_json::to_string(&x).unwrap().replace("e+", "e");
            assert_eq!(ours, theirs, "bits {:#x}", x.to_bits());
            assert_eq!(
                ours.parse::<f64>().unwrap().to_bits(),
                x.to_bits(),
                "{ours}"
            );
        }
    }

    #[test]
    fn strings_escape_quotes_backslashes_and_controls() {
        let mut out = String::new();
        write_string(&mut out, "a\"b\\c\n\t\u{01}\u{7f}é");
        assert_eq!(out, "\"a\\\"b\\\\c\\n\\t\\u0001\u{7f}é\"");
    }

    #[test]
    fn objects_sort_keys_and_reject_null() {
        let value = serde_json::json!({"b": 1, "a": [true, 2.5], "c": {"z": "x", "y": -0.0}});
        let mut out = String::new();
        write_value(&mut out, &value).unwrap();
        assert_eq!(out, r#"{"a":[true,2.5],"b":1,"c":{"y":0.0,"z":"x"}}"#);

        let mut out = String::new();
        assert!(write_value(&mut out, &serde_json::json!({"a": null})).is_err());
    }
}
