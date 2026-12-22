//! Fonts: loading and validation, names, variation axes and glyph coverage.
//!
//! A [`Font`] owns its file's bytes and one face of it. Every font is checked when it is loaded,
//! so a damaged or implausible file is refused with a cause instead of drawing `.notdef` later.

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use skrifa::raw::types::Tag;
use skrifa::raw::{FileRef, FontRef, ReadError, TableProvider};
use skrifa::{MetadataProvider, string::StringId};

use crate::{Error, Result, hard_return, soft_return};

mod instance;
mod metrics;
mod optical;

pub use instance::Instance;
pub(crate) use instance::tag_of;
pub use metrics::{Metrics, MetricsSource};
pub(crate) use optical::Optical;

/// A face of a `.ttf` / `.otf` file or of a `.ttc` / `.otc` collection.
///
/// Cheap to clone: clones share the file's bytes. Two fonts are equal when one is a clone of the
/// other; the same file loaded twice gives two different fonts.
#[derive(Clone)]
pub struct Font {
    inner: Arc<Inner>,
}

struct Inner {
    data: Arc<Vec<u8>>,
    /// The shaper's view of the face at its default location, sharing `data`.
    shaper: harfrust::Font,
    index: u32,
    path: Option<PathBuf>,
    postscript_name: String,
    family: String,
    style: String,
    units_per_em: u16,
    kind: OutlineKind,
    axes: Vec<Axis>,
    named_instances: Vec<NamedInstance>,
    /// The metrics at the default location, once measured.
    metrics: Arc<OnceLock<Metrics>>,
}

/// How a font's glyphs are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OutlineKind {
    /// Quadratic outlines in `glyf`.
    TrueType,
    /// Cubic outlines in `CFF `.
    Cff,
    /// Cubic outlines in `CFF2`, the variable successor of `CFF `.
    Cff2,
}

/// A variation axis of a variable font, in its user units (e.g., `wght` 100–900).
#[derive(Clone, Debug, PartialEq)]
pub struct Axis {
    /// The axis tag: `wght`, `wdth`, `opsz`…
    pub tag: String,
    /// The lowest value.
    pub min: f32,
    /// The value of the font's default instance.
    pub default: f32,
    /// The highest value.
    pub max: f32,
}

/// A named style of a variable font ("Bold", "Condensed Light"…) and its axis values.
#[derive(Clone, Debug, PartialEq)]
pub struct NamedInstance {
    /// The style name.
    pub name: String,
    /// Axis tag → value pairs in the font's order.
    pub coords: Vec<(String, f32)>,
}

/// The range of plausible units per em; the OpenType specification allows 16 to 16384.
const UNITS_PER_EM: std::ops::RangeInclusive<u16> = 16..=16384;

/// The largest font file loaded, a safety limit: the largest real fonts, CJK collections, are
/// a few hundred megabytes at most.
const MAX_FONT_BYTES: u64 = 512 << 20;

/// The most variation axes a font may have, a safety limit: real fonts have at most about 15.
const MAX_AXES: u16 = 20;

impl Font {
    /// Loads a font file: its first face, the only one unless it is a collection.
    ///
    /// Fails when the file can't be read, or as [`Font::from_bytes`] does.
    pub fn from_file(path: impl AsRef<Path>) -> Result<Font> {
        Font::from_collection(path, 0)
    }

    /// Loads face `index` of a font collection file (see [`Font::faces`]); face 0 of a font that
    /// isn't a collection.
    ///
    /// Fails when the file can't be read, or as [`Font::from_bytes`] does.
    pub fn from_collection(path: impl AsRef<Path>, index: u32) -> Result<Font> {
        let path = path.as_ref();
        // Checked before the file is read, so a huge file is never read into memory.
        check_size(std::fs::metadata(path)?.len())?;
        let data = std::fs::read(path)?;
        Font::load(data, index, Some(path.to_path_buf()))
    }

    /// Loads a font file's bytes: its first face, the only one unless it is a collection.
    ///
    /// Fails with the cause when the bytes aren't an OpenType font or are a web font, when the
    /// face doesn't exist, when the font is damaged (truncated, a required table missing or
    /// unreadable) or implausible (over 512 MiB, units per em outside 16 to 16384, more than 20
    /// variation axes), or when a PSD couldn't name it (see [`Font::postscript_name`] and
    /// [`Font::family`]).
    pub fn from_bytes(data: Vec<u8>) -> Result<Font> {
        Font::from_collection_bytes(data, 0)
    }

    /// Loads face `index` of a font collection file's bytes (see [`Font::faces`]); face 0 of a
    /// font that isn't a collection.
    ///
    /// Fails as [`Font::from_bytes`] does.
    pub fn from_collection_bytes(data: Vec<u8>, index: u32) -> Result<Font> {
        Font::load(data, index, None)
    }

    /// The PostScript names of the faces of a font file's bytes, in order of index, as
    /// [`Font::postscript_name`] gives them. Fails as loading would on a face whose PostScript
    /// name a PSD can't store.
    pub fn faces(data: &[u8]) -> Result<Vec<String>> {
        check_size(data.len() as u64)?;
        check_signature(data)?;
        let count = match FileRef::new(data).map_err(|e| Error::Font(format!("not a font: {e}")))? {
            FileRef::Font(_) => 1,
            FileRef::Collection(c) => c.len(),
        };
        (0..count)
            .map(|i| postscript_name(string(&face(data, i)?, StringId::POSTSCRIPT_NAME)))
            .collect()
    }

    fn load(data: Vec<u8>, index: u32, path: Option<PathBuf>) -> Result<Font> {
        check_size(data.len() as u64)?;
        check_signature(&data)?;
        let font = face(&data, index)?;
        let kind = check_tables(&font, data.len())?;
        let units_per_em = font
            .head()
            .map_err(|e| Error::Font(format!("damaged font: head: {e}")))?
            .units_per_em();
        if !UNITS_PER_EM.contains(&units_per_em) {
            return Err(Error::Font(format!(
                "implausible font: unitsPerEm {units_per_em} out of range"
            )));
        }
        let Names {
            postscript: postscript_name,
            family,
            style,
        } = names(&font)?;
        let axes = font
            .axes()
            .iter()
            .map(|a| Axis {
                tag: a.tag().to_string(),
                min: a.min_value(),
                default: a.default_value(),
                max: a.max_value(),
            })
            .collect::<Vec<_>>();
        let named_instances = font
            .named_instances()
            .iter()
            .map(|n| NamedInstance {
                name: string(&font, n.subfamily_name_id()).unwrap_or_default(),
                // `user_coords` are in user units, one per axis in `fvar` order, as `axes`.
                coords: axes
                    .iter()
                    .map(|a| a.tag.clone())
                    .zip(n.user_coords())
                    .collect(),
            })
            .collect();
        let data = Arc::new(data);
        let blob: Arc<dyn AsRef<[u8]> + Send + Sync> = data.clone();
        let shaper = harfrust::Font::new(harfrust::font::Blob::Shared(blob), index)
            .ok_or_else(|| Error::Font("damaged font: the shaper can't read it".into()))?;
        let inner = Inner {
            shaper,
            index,
            path,
            postscript_name,
            family,
            style,
            units_per_em,
            kind,
            axes,
            named_instances,
            metrics: Arc::default(),
            data,
        };
        Ok(Font {
            inner: Arc::new(inner),
        })
    }

    /// The face's view of the file, for the readers. Its bytes were checked when it was loaded.
    pub(crate) fn face(&self) -> Result<FontRef<'_>> {
        face(&self.inner.data, self.inner.index)
    }

    /// The shaper's view of the face, at its default location.
    pub(crate) fn shaper(&self) -> &harfrust::Font {
        &self.inner.shaper
    }

    /// The PostScript name (name ID 6) as the font writes it, spaces as hyphens: the name a PSD
    /// finds the font by.
    ///
    /// A font is refused when it is loaded if a PSD can't store this name whole: it has none, a
    /// character other than printable ASCII and spaces, a space at either end, or more than 129
    /// characters.
    pub fn postscript_name(&self) -> &str {
        &self.inner.postscript_name
    }

    /// The version string (name ID 5), when the font has one.
    pub(crate) fn version(&self) -> Option<String> {
        string(&self.face().ok()?, StringId::VERSION_STRING)
    }

    /// The family name: the typographic family (name ID 16), else the legacy one (ID 1). A font
    /// without either is refused when it is loaded.
    pub fn family(&self) -> &str {
        &self.inner.family
    }

    /// The style name: the typographic subfamily (name ID 17), else the legacy one (ID 2), else
    /// "Regular".
    pub fn style(&self) -> &str {
        &self.inner.style
    }

    /// The design units in one em.
    pub fn units_per_em(&self) -> u16 {
        self.inner.units_per_em
    }

    /// Whether the outlines are TrueType, CFF or CFF2.
    pub fn kind(&self) -> OutlineKind {
        self.inner.kind
    }

    /// The file the font was loaded from, if it was loaded from a file.
    pub fn path(&self) -> Option<&Path> {
        self.inner.path.as_deref()
    }

    /// The face's index in its file.
    pub fn index(&self) -> u32 {
        self.inner.index
    }

    /// The variation axes; empty for a static font.
    pub fn axes(&self) -> &[Axis] {
        &self.inner.axes
    }

    /// The named styles of a variable font, in the font's order; empty for a static font.
    pub fn named_instances(&self) -> &[NamedInstance] {
        &self.inner.named_instances
    }

    /// Whether the font maps `ch` to a glyph.
    pub fn has_glyph(&self, ch: char) -> bool {
        self.face().is_ok_and(|f| f.charmap().map(ch).is_some())
    }

    /// The characters of `text` the font has no glyph for, with their byte offsets.
    ///
    /// Characters that are never drawn (tabs, line breaks, invisible format characters) are never
    /// missing. Other control characters are drawn as any other: as the missing-glyph box in a
    /// font without them.
    pub fn missing(&self, text: &str) -> Vec<(usize, char)> {
        let Ok(face) = self.face() else {
            return text
                .char_indices()
                .filter(|&(_, c)| !invisible(c))
                .collect();
        };
        let charmap = face.charmap();
        text.char_indices()
            .filter(|&(_, c)| !invisible(c) && charmap.map(c).is_none())
            .collect()
    }

    /// Whether the font's GSUB table has a feature `tag` (`liga`, `smcp`…), in any script.
    pub fn has_gsub_feature(&self, tag: &[u8; 4]) -> bool {
        let tag = Tag::new(tag);
        let Ok(gsub) = self
            .face()
            .and_then(|f| f.gsub().map_err(|e| Error::Font(e.to_string())))
        else {
            return false;
        };
        gsub.feature_list().is_ok_and(|list| {
            list.feature_records()
                .iter()
                .any(|r| r.feature_tag() == tag)
        })
    }
}

impl PartialEq for Font {
    fn eq(&self, other: &Font) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
    }
}

impl Eq for Font {}

impl std::fmt::Debug for Font {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Font")
            .field("postscript_name", &self.inner.postscript_name)
            .field("index", &self.inner.index)
            .finish()
    }
}

/// Refuses font data over [`MAX_FONT_BYTES`].
fn check_size(len: u64) -> Result<()> {
    if len > MAX_FONT_BYTES {
        return Err(Error::Font(format!("font data too large ({len} bytes)")));
    }
    Ok(())
}

/// Refuses what isn't an OpenType font or collection by its first four bytes, naming web fonts.
fn check_signature(data: &[u8]) -> Result<()> {
    match data.get(..4) {
        Some([0, 1, 0, 0] | b"OTTO" | b"true" | b"ttcf") => Ok(()),
        Some(b"wOFF" | b"wOF2") => Err(Error::Font(
            "web fonts (WOFF) aren't supported: convert to .ttf or .otf".into(),
        )),
        _ => Err(Error::Font(
            "not a font: no OpenType or TrueType signature".into(),
        )),
    }
}

fn face(data: &[u8], index: u32) -> Result<FontRef<'_>> {
    FontRef::from_index(data, index).map_err(|e| match e {
        ReadError::InvalidCollectionIndex(i) => Error::Font(format!("no face {i} in the file")),
        e => Error::Font(format!("not a font: {e}")),
    })
}

/// Refuses a damaged face: a table that ends past the end of the file (a truncated file), a
/// required table that is missing, or a table whose header doesn't parse; and one with more than
/// [`MAX_AXES`] variation axes. Returns the kind of outlines it found.
///
/// An empty table's offset means nothing (some tools write 0), so it is never out of the file.
fn check_tables(font: &FontRef, len: usize) -> Result<OutlineKind> {
    for record in font.table_directory().table_records() {
        let end = u64::from(record.offset()) + u64::from(record.length());
        if record.length() > 0 && end > len as u64 {
            return Err(Error::Font(format!(
                "damaged font: table '{}' ends past the end of the file",
                record.tag()
            )));
        }
    }
    let has = |tag: &[u8; 4]| font.table_data(Tag::new(tag)).is_some();
    for tag in [b"head", b"hhea", b"hmtx", b"maxp", b"cmap"] {
        if !has(tag) {
            return Err(Error::Font(format!(
                "damaged font: no '{}' table",
                String::from_utf8_lossy(tag)
            )));
        }
    }
    // The tables read at load or by the accessors must parse: a damaged header is refused here,
    // not met later as a name, axis or feature quietly gone.
    let parses = |tag: &str, parsed: std::result::Result<(), ReadError>| {
        parsed.map_err(|e| Error::Font(format!("damaged font: table '{tag}': {e}")))
    };
    parses("head", font.head().map(drop))?;
    parses("hhea", font.hhea().map(drop))?;
    parses("hmtx", font.hmtx().map(drop))?;
    parses("maxp", font.maxp().map(drop))?;
    parses("cmap", font.cmap().map(drop))?;
    if has(b"name") {
        parses("name", font.name().map(drop))?;
    }
    if has(b"fvar") {
        let fvar = font
            .fvar()
            .map_err(|e| Error::Font(format!("damaged font: table 'fvar': {e}")))?;
        let axis_count = fvar.axis_count();
        if axis_count > MAX_AXES {
            return Err(Error::Font(format!(
                "too many variation axes ({axis_count}; at most {MAX_AXES})"
            )));
        }
        parses("fvar", fvar.axis_instance_arrays().map(drop))?;
    }
    if has(b"GSUB") {
        // A GSUB whose feature list is a null offset has no features: some fonts without any
        // substitution write one.
        let gsub = font.gsub();
        let empty = gsub
            .as_ref()
            .is_ok_and(|t| t.feature_list_offset().is_null());
        if !empty {
            parses("GSUB", gsub.and_then(|t| t.feature_list().map(drop)))?;
        }
    }
    if has(b"glyf") && has(b"loca") {
        Ok(OutlineKind::TrueType)
    } else if has(b"CFF ") {
        parses("CFF ", font.cff().map(drop))?;
        Ok(OutlineKind::Cff)
    } else if has(b"CFF2") {
        parses("CFF2", font.cff2().map(drop))?;
        Ok(OutlineKind::Cff2)
    } else {
        Err(Error::Font(
            "damaged font: no outlines ('glyf' and 'loca', 'CFF ' or 'CFF2')".into(),
        ))
    }
}

struct Names {
    postscript: String,
    family: String,
    style: String,
}

/// The longest PostScript name a PSD keeps whole: Photoshop keeps the first 129 characters.
const MAX_POSTSCRIPT_NAME_LEN: usize = 129;

/// The PostScript, family and style names. A PSD finds a font by its PostScript name and family,
/// so a font without a family name or a PostScript name a PSD can store is refused.
fn names(font: &FontRef) -> Result<Names> {
    let family = string(font, StringId::TYPOGRAPHIC_FAMILY_NAME)
        .or_else(|| string(font, StringId::FAMILY_NAME))
        .ok_or_else(|| Error::Font("the font has no family name".into()))?;
    let style = string(font, StringId::TYPOGRAPHIC_SUBFAMILY_NAME)
        .or_else(|| string(font, StringId::SUBFAMILY_NAME))
        .unwrap_or_else(|| "Regular".into());
    Ok(Names {
        postscript: postscript_name(string(font, StringId::POSTSCRIPT_NAME))?,
        family,
        style,
    })
}

/// The PostScript name a PSD stores for a font whose name ID 6 is `raw`: the name as written,
/// spaces as hyphens. A name a PSD can't store whole fails: none, characters other than printable
/// ASCII and spaces, spaces at either end, or more than [`MAX_POSTSCRIPT_NAME_LEN`] characters.
fn postscript_name(raw: Option<String>) -> Result<String> {
    let raw = raw.ok_or_else(|| Error::Font("the font has no PostScript name".into()))?;
    // Quoted in the error, cut short.
    let shown: String = if raw.chars().count() > 40 {
        raw.chars().take(40).chain("...".chars()).collect()
    } else {
        raw.clone()
    };
    let fail = |why: &str| {
        Err(Error::Font(format!(
            "the font's PostScript name {shown:?} {why}"
        )))
    };
    if !raw.chars().all(|c| c == ' ' || c.is_ascii_graphic()) {
        return fail("has characters other than printable ASCII and spaces");
    }
    if raw.starts_with(' ') || raw.ends_with(' ') {
        return fail("starts or ends with a space");
    }
    // Printable ASCII only by now: one byte per character.
    if raw.len() > MAX_POSTSCRIPT_NAME_LEN {
        return fail(&format!(
            "is longer than {MAX_POSTSCRIPT_NAME_LEN} characters"
        ));
    }
    Ok(raw.replace(' ', "-"))
}

fn string(font: &FontRef, id: StringId) -> Option<String> {
    let s = font.localized_strings(id).english_or_first()?.to_string();
    (!s.trim().is_empty()).then_some(s)
}

/// Characters that are never drawn: tabs, line breaks, and Unicode's invisible format characters
/// (zero-width joiners and spaces, bidi controls, variation selectors, the byte order mark).
fn invisible(c: char) -> bool {
    c == '\t'
        || hard_return(c)
        || soft_return(c)
        || matches!(
            c,
            '\u{00AD}'
                | '\u{034F}'
                | '\u{061C}'
                | '\u{180B}'..='\u{180F}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FE00}'..='\u{FE0F}'
                | '\u{FEFF}'
                | '\u{E0000}'..='\u{E0FFF}'
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postscript_names_are_kept_as_written_spaces_as_hyphens() {
        let name = |raw: &str| postscript_name(Some(raw.to_string()));
        assert_eq!(
            name("Sz Name(x)/%-Bold").ok().as_deref(),
            Some("Sz-Name(x)/%-Bold")
        );
        let longest = format!("Long-{}", "X".repeat(124));
        assert_eq!(name(&longest).ok(), Some(longest.clone()));
        let refused = |raw: Option<String>, why: &str| {
            postscript_name(raw).is_err_and(|e| e.to_string().contains(why))
        };
        assert!(refused(None, "no PostScript name"));
        for (bad, why) in [
            ("SzName-Été", "printable ASCII"),
            ("SzName\t-Bold", "printable ASCII"),
            ("SzName-Bold ", "starts or ends"),
            (" SzName-Bold", "starts or ends"),
            (&format!("{longest}X"), "longer than 129"),
        ] {
            assert!(refused(Some(bad.to_string()), why), "{bad:?}");
        }
        // A long name is quoted cut short.
        let e = postscript_name(Some(format!("{longest}X")))
            .err()
            .map(|e| e.to_string());
        assert!(e.is_some_and(|e| e.contains(&format!("\"Long-{}...\"", "X".repeat(35)))));
    }

    #[test]
    fn font_data_is_limited_to_512_mib() {
        assert!(check_size(MAX_FONT_BYTES).is_ok());
        assert!(check_size(MAX_FONT_BYTES + 1).is_err_and(|e| e.to_string().contains("too large")));
    }

    #[test]
    fn fonts_are_told_by_their_signature() {
        for ok in [
            &[0, 1, 0, 0][..],
            b"OTTO",
            b"true",
            b"ttcf",
            b"OTTO and more",
        ] {
            assert!(check_signature(ok).is_ok(), "{ok:?}");
        }
        for web in [&b"wOFF"[..], b"wOF2"] {
            assert!(check_signature(web).is_err_and(|e| e.to_string().contains("web fonts")));
        }
        for not in [&b""[..], b"OTT", b"otto", b"%PDF", b"\0\0\0\0"] {
            assert!(check_signature(not).is_err_and(|e| e.to_string().contains("not a font")));
        }
    }

    #[test]
    fn only_characters_never_drawn_are_invisible() {
        for c in [
            '\n',
            '\r',
            '\t',
            '\u{3}',
            '\u{85}',
            '\u{2028}',
            '\u{200D}',
            '\u{FE0F}',
            '\u{FEFF}',
            '\u{E0001}',
        ] {
            assert!(invisible(c), "{:04X}", c as u32);
        }
        // Spaces are drawn (as an advance), and so are letters, marks and other controls.
        for c in [
            '\u{1}', '\u{1F}', '\u{7F}', ' ', '\u{00A0}', '\u{3000}', 'a', '漢', '\u{0301}',
        ] {
            assert!(!invisible(c), "{:04X}", c as u32);
        }
    }
}
