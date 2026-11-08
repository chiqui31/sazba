//! EngineData, the text engine's own syntax, write-only: Photoshop's description of a type
//! layer's text, styles and frame, inside its `TySh` block.
//!
//! The syntax is PostScript-like: dictionaries `<< /Key value … >>`, arrays `[ … ]`, integers
//! (`12`), reals that always have a point (`12.0`, `.5`: `12` would be an integer, another type),
//! booleans and strings in parentheses, UTF-16BE after a byte-order mark, with `(`, `)` and `\`
//! escaped wherever they occur as a byte. Written as Photoshop writes it: a key per line,
//! indented with tabs.

/// An EngineData value.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    /// `<< /key value … >>`, in writing order.
    Dict(Vec<(&'static str, Value)>),
    /// `[ … ]`.
    Array(Vec<Value>),
    /// `( … )`: UTF-16BE after a byte-order mark.
    String(String),
    /// An integer.
    Int(i64),
    /// A real.
    Real(f64),
    /// `true` or `false`.
    Bool(bool),
    /// A name, `/CoolTypeFont`: in `Txt2`, the class of the dictionary it opens.
    Name(&'static str),
}

/// A dictionary of `items`.
pub(super) fn dict<const N: usize>(items: [(&'static str, Value); N]) -> Value {
    Value::Dict(items.into())
}

/// A real.
pub(super) fn real(v: f64) -> Value {
    Value::Real(v)
}

/// An array of reals.
pub(super) fn reals(vs: &[f64]) -> Value {
    Value::Array(vs.iter().map(|&v| Value::Real(v)).collect())
}

/// The EngineData text of `root`, the top dictionary, between the blank lines Photoshop writes.
pub(super) fn write(root: &Value) -> Vec<u8> {
    let mut out = b"\n\n".to_vec();
    write_value(root, 0, &mut out);
    out.push(b'\n');
    out
}

/// The `Txt2` text of `root`, the top dictionary, compact as Photoshop writes it: on one line,
/// its keys at the top level without the enclosing `<< >>`, single spaces between tokens.
pub(super) fn write_compact(root: &Value) -> Vec<u8> {
    let mut out = Vec::new();
    if let Value::Dict(items) = root {
        compact_items(items, &mut out);
    }
    out
}

/// Writes ` /key value` for each item.
fn compact_items(items: &[(&'static str, Value)], out: &mut Vec<u8>) {
    for (key, value) in items {
        out.extend_from_slice(b" /");
        out.extend_from_slice(key.as_bytes());
        out.push(b' ');
        compact(value, out);
    }
}

/// Writes `v` on one line.
fn compact(v: &Value, out: &mut Vec<u8>) {
    match v {
        Value::Dict(items) => {
            out.extend_from_slice(b"<<");
            compact_items(items, out);
            out.extend_from_slice(b" >>");
        }
        Value::Array(items) => {
            out.push(b'[');
            for item in items {
                out.push(b' ');
                compact(item, out);
            }
            out.extend_from_slice(b" ]");
        }
        scalar => write_value(scalar, 0, out),
    }
}

/// Whether `v` is written over several lines: a dictionary, or an array holding one.
fn multiline(v: &Value) -> bool {
    match v {
        Value::Dict(_) => true,
        Value::Array(items) => items
            .iter()
            .any(|x| matches!(x, Value::Dict(_) | Value::Array(_))),
        _ => false,
    }
}

fn indent(out: &mut Vec<u8>, depth: usize) {
    out.resize(out.len() + depth, b'\t');
}

/// Writes `v`, nested `depth` deep.
fn write_value(v: &Value, depth: usize, out: &mut Vec<u8>) {
    match v {
        Value::Dict(items) => {
            out.extend_from_slice(b"<<\n");
            for (key, value) in items {
                indent(out, depth + 1);
                out.push(b'/');
                out.extend_from_slice(key.as_bytes());
                if multiline(value) {
                    out.push(b'\n');
                    indent(out, depth + 1);
                } else {
                    out.push(b' ');
                }
                write_value(value, depth + 1, out);
                out.push(b'\n');
            }
            indent(out, depth);
            out.extend_from_slice(b">>");
        }
        Value::Array(items) if multiline(v) => {
            out.extend_from_slice(b"[\n");
            for item in items {
                indent(out, depth);
                write_value(item, depth, out);
                out.push(b'\n');
            }
            indent(out, depth);
            out.push(b']');
        }
        Value::Array(items) => {
            out.push(b'[');
            for item in items {
                out.push(b' ');
                write_value(item, depth, out);
            }
            out.extend_from_slice(b" ]");
        }
        Value::String(s) => {
            out.push(b'(');
            let units = s.encode_utf16().flat_map(u16::to_be_bytes);
            for b in [0xFE, 0xFF].into_iter().chain(units) {
                if matches!(b, b'(' | b')' | b'\\') {
                    out.push(b'\\');
                }
                out.push(b);
            }
            out.push(b')');
        }
        Value::Int(i) => out.extend_from_slice(i.to_string().as_bytes()),
        Value::Real(r) => out.extend_from_slice(format_real(*r).as_bytes()),
        Value::Bool(b) => out.extend_from_slice(if *b { b"true" } else { b"false" }),
        Value::Name(n) => {
            out.push(b'/');
            out.extend_from_slice(n.as_bytes());
        }
    }
}

/// A real as Photoshop writes it: always with a point (`1.0`, `.5`, `-.25`), at most five
/// decimals; 0 for a value that isn't finite.
fn format_real(r: f64) -> String {
    if !r.is_finite() || r == 0.0 {
        return "0.0".into();
    }
    let mut s = format!("{r:.5}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.push('0');
    }
    // The leading zero is left out: `.5`, `-.25`.
    if let Some(rest) = s.strip_prefix("0.") {
        s = format!(".{rest}");
    } else if let Some(rest) = s.strip_prefix("-0.") {
        s = format!("-.{rest}");
    }
    if matches!(s.as_str(), ".0" | "-.0") {
        return "0.0".into();
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_always_have_a_point() {
        let cases = [
            (1.0, "1.0"),
            (0.5, ".5"),
            (-0.25, "-.25"),
            (12.000_001, "12.0"),
            (0.583, ".583"),
            (-0.000_001, "0.0"),
            (f64::NAN, "0.0"),
            (1e6, "1000000.0"),
        ];
        for (v, s) in cases {
            assert_eq!(format_real(v), s, "{v}");
        }
    }

    #[test]
    fn strings_are_utf16_with_their_parentheses_escaped() {
        let mut out = Vec::new();
        // ( is 00 28 in UTF-16BE, and U+5C00 is 5C 00: both escaped where they are bytes.
        write_value(&Value::String("a(\u{5C00}".into()), 0, &mut out);
        assert_eq!(out, b"(\xFE\xFF\0a\0\\(\\\\\0)");
    }

    #[test]
    fn txt2_is_written_on_one_line() {
        let v = dict([
            ("98", dict([("0", Value::Int(14))])),
            (
                "0",
                Value::Array(vec![Value::Name("CoolTypeFont"), real(0.5)]),
            ),
        ]);
        let text = String::from_utf8(write_compact(&v)).unwrap_or_default();
        assert_eq!(text, " /98 << /0 14 >> /0 [ /CoolTypeFont .5 ]");
    }

    #[test]
    fn dictionaries_are_a_key_per_line_indented_with_tabs() {
        let v = dict([
            ("A", Value::Int(1)),
            ("B", Value::Array(vec![real(1.0), real(0.5)])),
            ("C", dict([("D", Value::Bool(true))])),
        ]);
        let text = String::from_utf8(write(&v)).unwrap_or_default();
        assert_eq!(
            text,
            "\n\n<<\n\t/A 1\n\t/B [ 1.0 .5 ]\n\t/C\n\t<<\n\t\t/D true\n\t>>\n>>\n"
        );
    }
}
