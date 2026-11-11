//! A reader of the PSD format, for what the tests check.

/// Reads big-endian values from a file.
pub struct Reader<'a> {
    pub data: &'a [u8],
    pub at: usize,
}

impl Reader<'_> {
    pub fn bytes(&mut self, n: usize) -> &[u8] {
        self.at += n;
        &self.data[self.at - n..self.at]
    }
    pub fn u8(&mut self) -> u8 {
        self.bytes(1)[0]
    }
    pub fn u16(&mut self) -> u16 {
        u16::from_be_bytes(self.bytes(2).try_into().unwrap())
    }
    pub fn i16(&mut self) -> i16 {
        self.u16() as i16
    }
    pub fn u32(&mut self) -> u32 {
        u32::from_be_bytes(self.bytes(4).try_into().unwrap())
    }
    pub fn i32(&mut self) -> i32 {
        self.u32() as i32
    }
    pub fn f32(&mut self) -> f32 {
        f32::from_be_bytes(self.bytes(4).try_into().unwrap())
    }
    pub fn f64(&mut self) -> f64 {
        f64::from_be_bytes(self.bytes(8).try_into().unwrap())
    }
    /// A Unicode string: a count of UTF-16 units, then the units.
    pub fn unicode(&mut self) -> String {
        let units: Vec<u16> = (0..self.u32()).map(|_| self.u16()).collect();
        String::from_utf16(&units).unwrap()
    }
    /// A descriptor id: a length then that many characters, or 0 then a four-character code.
    pub fn id(&mut self) -> String {
        let n = match self.u32() {
            0 => 4,
            n => n as usize,
        };
        String::from_utf8(self.bytes(n).to_vec()).unwrap()
    }
    /// A descriptor, after its name: its class and its items.
    pub fn descriptor(&mut self) -> Descriptor {
        let class = self.id();
        let items = (0..self.u32())
            .map(|_| {
                let key = self.id();
                (key, self.value())
            })
            .collect();
        Descriptor { class, items }
    }
    fn value(&mut self) -> Value {
        match self.bytes(4) {
            b"Objc" => {
                self.unicode();
                Value::Descriptor(self.descriptor())
            }
            b"UntF" => {
                let unit = String::from_utf8(self.bytes(4).to_vec()).unwrap();
                Value::UnitFloat(unit, self.f64())
            }
            b"TEXT" => Value::Text(self.unicode()),
            b"enum" => Value::Enumerated(self.id(), self.id()),
            b"long" => Value::Integer(self.i32()),
            b"doub" => Value::Double(self.f64()),
            b"tdta" => {
                let n = self.u32() as usize;
                Value::RawData(self.bytes(n).to_vec())
            }
            b"bool" => Value::Boolean(self.u8() != 0),
            b"VlLs" => Value::List((0..self.u32()).map(|_| self.value()).collect()),
            t => panic!("descriptor type {:?}", String::from_utf8_lossy(t)),
        }
    }
    /// `n` RLE rows of PackBits, after their byte counts.
    pub fn rows(&mut self, counts: &[u16]) -> Vec<u8> {
        let mut out = Vec::new();
        for &n in counts {
            let mut row = self.bytes(usize::from(n));
            while let [head, rest @ ..] = row {
                let n = *head as i8;
                if n >= 0 {
                    out.extend_from_slice(&rest[..n as usize + 1]);
                    row = &rest[n as usize + 1..];
                } else {
                    out.extend(std::iter::repeat_n(rest[0], (1 - i16::from(n)) as usize));
                    row = &rest[1..];
                }
            }
        }
        out
    }
}

/// What the tests check of a layer record.
#[derive(Debug)]
pub struct Record {
    /// Top, left, bottom, right.
    pub bounds: [i32; 4],
    pub opacity: u8,
    pub flags: u8,
    pub ascii_name: String,
    pub name: String,
    /// Each channel's id and pixels; `None` for a channel without data.
    pub channels: Vec<(i16, Option<Vec<u8>>)>,
    /// Each additional information block's key and data, in order.
    pub blocks: Vec<(String, Vec<u8>)>,
}

impl Record {
    /// The data of block `key`.
    pub fn block(&self, key: &str) -> Option<&[u8]> {
        self.blocks
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, d)| d.as_slice())
    }
}

/// What the tests check of a file.
#[derive(Debug)]
pub struct Psd {
    pub channels: u16,
    pub width: u32,
    pub height: u32,
    /// Each resource's id and data.
    pub resources: Vec<(u16, Vec<u8>)>,
    /// The layer count as stored: negative when the merged image's fourth channel is its
    /// transparency.
    pub layer_count: i16,
    pub layers: Vec<Record>,
    /// The merged image's channels.
    pub merged: Vec<Vec<u8>>,
    /// The `Txt2` block, after the global layer mask.
    pub txt2: Option<Vec<u8>>,
}

pub fn read(data: &[u8]) -> Psd {
    let mut r = Reader { data, at: 0 };
    assert_eq!(r.bytes(4), b"8BPS");
    assert_eq!(r.u16(), 1, "version");
    r.bytes(6);
    let channels = r.u16();
    let (height, width) = (r.u32(), r.u32());
    assert_eq!((r.u16(), r.u16()), (8, 3), "8 bits, RGB");
    assert_eq!(r.u32(), 0, "color mode data");

    let end = r.u32() as usize + r.at;
    let mut resources = Vec::new();
    while r.at < end {
        assert_eq!(r.bytes(4), b"8BIM");
        let id = r.u16();
        assert_eq!(r.u16(), 0, "an empty name");
        let len = r.u32() as usize;
        resources.push((id, r.bytes(len).to_vec()));
        r.bytes(len % 2);
    }
    assert_eq!(r.at, end);

    let section_end = r.u32() as usize + r.at;
    let (mut layer_count, mut layers) = (0, Vec::new());
    let info_len = r.u32() as usize;
    let info_end = info_len + r.at;
    if info_len > 0 {
        assert_eq!(info_len % 4, 0);
        layer_count = r.i16();
        let mut lengths = Vec::new();
        for _ in 0..layer_count.unsigned_abs() {
            let bounds = [r.i32(), r.i32(), r.i32(), r.i32()];
            let ids: Vec<(i16, u32)> = (0..r.u16()).map(|_| (r.i16(), r.u32())).collect();
            assert_eq!(r.bytes(4), b"8BIM");
            assert_eq!(r.bytes(4), b"norm");
            let (opacity, clipping, flags, _) = (r.u8(), r.u8(), r.u8(), r.u8());
            assert_eq!(clipping, 0);
            let extra_end = r.u32() as usize + r.at;
            assert_eq!(r.u32(), 0, "no layer mask");
            let ranges = r.u32() as usize;
            r.bytes(ranges);
            let start = r.at;
            let n = usize::from(r.u8());
            let ascii_name = String::from_utf8(r.bytes(n).to_vec()).unwrap();
            r.bytes((4 - (r.at - start) % 4) % 4);
            let mut name = String::new();
            let mut blocks = Vec::new();
            while r.at < extra_end {
                assert_eq!(r.bytes(4), b"8BIM");
                let key = r.bytes(4).to_vec();
                let len = r.u32() as usize;
                assert_eq!(len % 4, 0, "blocks padded to 4 bytes");
                let data = r.bytes(len).to_vec();
                let mut block = Reader { data: &data, at: 0 };
                if key == b"luni" {
                    let units: Vec<u16> = (0..block.u32()).map(|_| block.u16()).collect();
                    name = String::from_utf16(&units).unwrap();
                }
                blocks.push((String::from_utf8(key).unwrap(), data));
            }
            assert_eq!(r.at, extra_end);
            lengths.push(ids);
            layers.push(Record {
                bounds,
                opacity,
                flags,
                ascii_name,
                name,
                blocks,
                channels: Vec::new(),
            });
        }
        for (layer, ids) in layers.iter_mut().zip(lengths) {
            let [top, left, bottom, right] = layer.bounds;
            let (w, h) = ((right - left) as usize, (bottom - top) as usize);
            for (id, len) in ids {
                let start = r.at;
                let pixels = match r.u16() {
                    0 => None,
                    1 => {
                        let counts: Vec<u16> = (0..h).map(|_| r.u16()).collect();
                        Some(r.rows(&counts))
                    }
                    c => panic!("compression {c}"),
                };
                assert_eq!(r.at - start, len as usize, "channel {id}'s length");
                if let Some(p) = &pixels {
                    assert_eq!(p.len(), w * h);
                }
                layer.channels.push((id, pixels));
            }
        }
        r.at = info_end;
    }
    assert_eq!(r.u32(), 0, "no global layer mask");
    let mut txt2 = None;
    if r.at < section_end {
        assert_eq!(r.bytes(8), b"8BIMTxt2");
        let len = r.u32() as usize;
        assert_eq!(len % 4, 0, "Txt2 padded to 4 bytes");
        txt2 = Some(r.bytes(len).to_vec());
    }
    assert_eq!(r.at, section_end);

    assert_eq!(r.u16(), 1, "the merged image in RLE");
    let counts: Vec<u16> = (0..usize::from(channels) * height as usize)
        .map(|_| r.u16())
        .collect();
    let merged = counts.chunks(height as usize).map(|c| r.rows(c)).collect();
    assert_eq!(r.at, data.len(), "nothing after the merged image");
    Psd {
        channels,
        width,
        height,
        resources,
        layer_count,
        layers,
        merged,
        txt2,
    }
}

/// A descriptor: its class and items in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Descriptor {
    pub class: String,
    pub items: Vec<(String, Value)>,
}

impl Descriptor {
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.items.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

/// A descriptor value.
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Descriptor(Descriptor),
    UnitFloat(String, f64),
    Text(String),
    Enumerated(String, String),
    Integer(i32),
    Double(f64),
    RawData(Vec<u8>),
    Boolean(bool),
    List(Vec<Value>),
}

/// A `TySh` block.
#[derive(Debug)]
pub struct TySh {
    pub transform: [f64; 6],
    pub text: Descriptor,
    pub warp_name: String,
    pub warp: Descriptor,
    pub warped_box: [f32; 4],
}

pub fn tysh(data: &[u8]) -> TySh {
    let mut r = Reader { data, at: 0 };
    assert_eq!(r.u16(), 1, "TySh version");
    let transform = [r.f64(), r.f64(), r.f64(), r.f64(), r.f64(), r.f64()];
    assert_eq!((r.u16(), r.u32()), (50, 16), "text and descriptor versions");
    assert_eq!(r.unicode(), "");
    let text = r.descriptor();
    assert_eq!((r.u16(), r.u32()), (1, 16), "warp and descriptor versions");
    let warp_name = r.unicode();
    let warp = r.descriptor();
    let warped_box = [r.f32(), r.f32(), r.f32(), r.f32()];
    // Then only the block's padding to 4 bytes.
    let pad = &data[r.at..];
    assert!(
        pad.len() < 4 && pad.iter().all(|&b| b == 0),
        "after the warped box: {pad:?}"
    );
    TySh {
        transform,
        text,
        warp_name,
        warp,
        warped_box,
    }
}

/// An EngineData value.
#[derive(Clone, Debug, PartialEq)]
pub enum Engine {
    Dict(Vec<(String, Engine)>),
    Array(Vec<Engine>),
    String(String),
    Int(i64),
    Real(f64),
    Bool(bool),
    Name(String),
}

impl Engine {
    /// The value at `path`: dictionary keys, and array items by their number.
    pub fn at(&self, path: &str) -> &Engine {
        path.split('/')
            .filter(|p| !p.is_empty())
            .fold(self, |v, key| match v {
                Engine::Dict(items) => {
                    &items
                        .iter()
                        .find(|(k, _)| k == key)
                        .unwrap_or_else(|| panic!("no {key}"))
                        .1
                }
                Engine::Array(items) => &items[key.parse::<usize>().unwrap()],
                _ => panic!("{key} in {v:?}"),
            })
    }
}

/// Parses a `Txt2` block: `/key value` pairs at the top level, as one dictionary.
pub fn txt2(data: &[u8]) -> Engine {
    let mut p = Parser { data, at: 0 };
    let mut items = Vec::new();
    loop {
        p.space();
        if p.at >= data.len() {
            return Engine::Dict(items);
        }
        assert!(p.eat(b"/"), "a key at byte {}", p.at);
        let key = p.word();
        items.push((key, p.value()));
    }
}

/// Parses EngineData text.
pub fn engine_data(data: &[u8]) -> Engine {
    let mut p = Parser { data, at: 0 };
    let v = p.value();
    p.space();
    assert_eq!(p.at, data.len(), "nothing after the EngineData");
    v
}

struct Parser<'a> {
    data: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn space(&mut self) {
        while self.data.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }
    fn eat(&mut self, token: &[u8]) -> bool {
        self.space();
        let found = self.data[self.at..].starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }
    fn word(&mut self) -> String {
        let start = self.at;
        while self
            .data
            .get(self.at)
            .is_some_and(|c| !c.is_ascii_whitespace() && !b"[]<>()/".contains(c))
        {
            self.at += 1;
        }
        String::from_utf8(self.data[start..self.at].to_vec()).unwrap()
    }
    fn value(&mut self) -> Engine {
        if self.eat(b"<<") {
            let mut items = Vec::new();
            while !self.eat(b">>") {
                assert!(self.eat(b"/"), "a key at byte {}", self.at);
                let key = self.word();
                items.push((key, self.value()));
            }
            Engine::Dict(items)
        } else if self.eat(b"[") {
            let mut items = Vec::new();
            while !self.eat(b"]") {
                items.push(self.value());
            }
            Engine::Array(items)
        } else if self.eat(b"/") {
            Engine::Name(self.word())
        } else if self.eat(b"(") {
            let mut bytes = Vec::new();
            loop {
                match self.data[self.at] {
                    b'\\' => {
                        bytes.push(self.data[self.at + 1]);
                        self.at += 2;
                    }
                    b')' => break,
                    b => {
                        bytes.push(b);
                        self.at += 1;
                    }
                }
            }
            self.at += 1;
            assert_eq!(bytes[..2], [0xFE, 0xFF], "a byte-order mark");
            let units: Vec<u16> = bytes[2..]
                .chunks(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            Engine::String(String::from_utf16(&units).unwrap())
        } else {
            let word = self.word();
            match word.as_str() {
                "true" => Engine::Bool(true),
                "false" => Engine::Bool(false),
                w if w.contains('.') => Engine::Real(w.parse().unwrap()),
                w => Engine::Int(w.parse().unwrap_or_else(|_| panic!("{w:?} at {}", self.at))),
            }
        }
    }
}

/// An `lfx2` block: the effects' version, then a versioned descriptor.
pub fn lfx2(data: &[u8]) -> Descriptor {
    let mut r = Reader { data, at: 0 };
    assert_eq!(r.u32(), 0);
    assert_eq!(r.u32(), 16);
    r.unicode();
    r.descriptor()
}
