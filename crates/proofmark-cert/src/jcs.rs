#![forbid(unsafe_code)]

use std::collections::BTreeMap;

use serde_json::Value;

/// Canonicalize a JSON value per RFC 8785 (JSON Canonicalization Scheme / JCS):
/// lexicographically sorted object keys (UTF-16 code unit order; ASCII order matches UTF-16),
/// no insignificant whitespace, standard JSON string escaping.
pub fn canonicalize_json(value: &Value) -> String {
    let mut out = String::new();
    write_canonical(value, &mut out);
    out
}

fn write_canonical(value: &Value, out: &mut String) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                out.push_str(&i.to_string());
            } else if let Some(u) = n.as_u64() {
                out.push_str(&u.to_string());
            } else if let Some(f) = n.as_f64() {
                if f == 0.0 {
                    out.push('0');
                } else {
                    out.push_str(&format_es_number(f));
                }
            } else {
                out.push_str(&n.to_string());
            }
        }
        Value::String(s) => write_json_string(s, out),
        Value::Array(arr) => {
            out.push('[');
            for (i, item) in arr.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_canonical(item, out);
            }
            out.push(']');
        }
        Value::Object(map) => {
            let sorted: BTreeMap<Vec<u16>, (&str, &Value)> = map
                .iter()
                .map(|(k, v)| (k.encode_utf16().collect::<Vec<u16>>(), (k.as_str(), v)))
                .collect();
            out.push('{');
            for (i, (_key_order, (k, v))) in sorted.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_json_string(k, out);
                out.push(':');
                write_canonical(v, out);
            }
            out.push('}');
        }
    }
}

fn format_es_number(f: f64) -> String {
    if !f.is_finite() {
        return "null".to_string();
    }
    let s = serde_json::to_string(&f).unwrap_or_else(|_| "0".to_string());
    if let Some(stripped) = s.strip_suffix(".0") {
        stripped.to_string()
    } else {
        s
    }
}

fn write_json_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rfc8785_sorts_keys_and_strips_whitespace() {
        let v = json!({
            "b": 1,
            "a": [true, false, null, "hi\n\"\\"],
            "c": { "z": 2, "a": 3 }
        });
        assert_eq!(
            canonicalize_json(&v),
            r#"{"a":[true,false,null,"hi\n\"\\"],"b":1,"c":{"a":3,"z":2}}"#
        );
    }

    #[test]
    fn rfc8785_normalizes_negative_zero_and_integer_float() {
        let v = json!({ "neg": -0.0, "whole": 42.0 });
        assert_eq!(canonicalize_json(&v), r#"{"neg":0,"whole":42}"#);
    }
}
