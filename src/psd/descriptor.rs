//! Photoshop's descriptors, write-only: trees of keys and typed values (Adobe's *Photoshop File
//! Formats Specification*, "Descriptor structure"), the form of a type layer's `TySh` block and of
//! a layer's effects.

use super::write::Out;

/// A descriptor value, by its type.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Value {
    /// A nested descriptor (`Objc`).
    Descriptor(Descriptor),
    /// A number with a unit (`UntF`): the unit's code (`#Pnt`, `#Pxl`…) and the number.
    UnitFloat([u8; 4], f64),
    /// Text (`TEXT`), written in UTF-16 with a final NUL, as Photoshop writes it.
    Text(String),
    /// One of a set of values (`enum`): the set's id and the value's.
    Enumerated(&'static str, &'static str),
    /// A 32-bit integer (`long`).
    Integer(i32),
    /// A number (`doub`).
    Double(f64),
    /// Raw bytes (`tdta`): the EngineData text.
    RawData(Vec<u8>),
    /// True or false (`bool`).
    Boolean(bool),
    /// A list of values (`VlLs`).
    List(Vec<Value>),
}

/// A descriptor: a class and its items, in writing order.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Descriptor {
    class: &'static str,
    items: Vec<(&'static str, Value)>,
}

impl Descriptor {
    /// An empty descriptor of `class` (`TxLr`, `bounds`…).
    pub(super) fn new(class: &'static str) -> Descriptor {
        Descriptor {
            class,
            items: Vec::new(),
        }
    }

    /// The descriptor with `key` added, last.
    pub(super) fn with(mut self, key: &'static str, value: Value) -> Descriptor {
        self.items.push((key, value));
        self
    }

    /// Writes the descriptor after the version (16) a tagged block puts before it. Its name is
    /// empty, or with `nul_name` a single NUL, as Photoshop names a `TySh` warp descriptor.
    pub(super) fn write_versioned(&self, out: &mut Out, nul_name: bool) {
        out.u32(16);
        unicode(out, "", nul_name);
        self.write_body(out);
    }

    /// The class, the item count, then each key and value.
    fn write_body(&self, out: &mut Out) {
        id(out, self.class);
        out.u32(self.items.len() as u32);
        for (key, value) in &self.items {
            id(out, key);
            value.write(out);
        }
    }
}

impl Value {
    /// Writes the value's type and the value.
    fn write(&self, out: &mut Out) {
        match self {
            Value::Descriptor(d) => {
                out.bytes(b"Objc");
                unicode(out, "", false);
                d.write_body(out);
            }
            Value::UnitFloat(unit, v) => {
                out.bytes(b"UntF");
                out.bytes(unit);
                out.f64(*v);
            }
            Value::Text(s) => {
                out.bytes(b"TEXT");
                unicode(out, s, true);
            }
            Value::Enumerated(set, value) => {
                out.bytes(b"enum");
                id(out, set);
                id(out, value);
            }
            Value::Integer(v) => {
                out.bytes(b"long");
                out.i32(*v);
            }
            Value::Double(v) => {
                out.bytes(b"doub");
                out.f64(*v);
            }
            Value::RawData(bytes) => {
                out.bytes(b"tdta");
                out.u32(bytes.len() as u32);
                out.bytes(bytes);
            }
            Value::Boolean(v) => {
                out.bytes(b"bool");
                out.u8(u8::from(*v));
            }
            Value::List(values) => {
                out.bytes(b"VlLs");
                out.u32(values.len() as u32);
                values.iter().for_each(|v| v.write(out));
            }
        }
    }
}

/// A class, key or value id: a four-character code as a length of 0 and the code, any other as
/// its length and characters. `warp` is the exception, written as a string, as Photoshop does.
fn id(out: &mut Out, s: &str) {
    let len = if s.len() == 4 && s != "warp" {
        0
    } else {
        s.len() as u32
    };
    out.u32(len);
    out.bytes(s.as_bytes());
}

/// A Unicode string: its count of UTF-16 code units, then the units; with `nul`, a final NUL
/// counted in.
fn unicode(out: &mut Out, s: &str, nul: bool) {
    let mut units: Vec<u16> = s.encode_utf16().collect();
    if nul {
        units.push(0);
    }
    out.u32(units.len() as u32);
    units.iter().for_each(|&u| out.u16(u));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_written_without_their_length_other_ids_with_it() {
        let mut out = Out::default();
        id(&mut out, "Txt ");
        id(&mut out, "warp");
        id(&mut out, "textGridding");
        let b = out.into_inner();
        assert_eq!(&b[..8], b"\0\0\0\0Txt ");
        assert_eq!(&b[8..16], b"\0\0\0\x04warp");
        assert_eq!(&b[16..20], &12u32.to_be_bytes());
    }

    #[test]
    fn text_is_utf16_with_a_final_nul() {
        let mut out = Out::default();
        Value::Text("é".into()).write(&mut out);
        assert_eq!(out.into_inner(), b"TEXT\0\0\0\x02\0\xe9\0\0");
    }
}
