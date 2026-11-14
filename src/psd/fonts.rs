//! The font lists of `TySh` and `Txt2`: every font a type layer uses, as Photoshop names it.

use skrifa::raw::TableProvider;

use crate::{CharacterStyle, OutlineKind, Result};

/// The font of the default style sheets, as Photoshop names it: they are listed in every file,
/// though no run uses them.
const DEFAULT_FONT: &str = "MyriadPro-Regular";

/// The font Photoshop draws hidden characters in (spaces, tabs, paragraph ends) when it shows
/// them.
const HIDDEN_FONT: &str = "AdobeInvisFont";

/// A font as the font lists of a PSD name it: the PostScript name, the script (1 Japanese, 4
/// Korean, 0 otherwise), TrueType outlines or not, the synthesized styles (1 italic, 2 bold, 3
/// both), and in `Txt2` only, a variable font's location and the version string. A font in two
/// synthesized styles, or at two locations, is listed twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct FontEntry {
    pub(super) name: String,
    pub(super) script: i64,
    pub(super) truetype: bool,
    pub(super) synthetic: i64,
    /// A variable font's location: every `fvar` axis's value in user units, in `fvar` order, in
    /// 16.16 fixed point (`MMAxis`); empty for a static font.
    pub(super) axes: Vec<i64>,
    pub(super) version: Option<String>,
}

/// A font list: each font once, in the order first met.
#[derive(Clone, Debug, Default)]
pub(super) struct FontList {
    pub(super) entries: Vec<FontEntry>,
}

impl FontList {
    /// The index of `style`'s font in the list, added when it isn't there.
    pub(super) fn index(&mut self, style: &CharacterStyle) -> Result<i64> {
        let font = style.font.font();
        let entry = FontEntry {
            name: style.font.postscript_name()?,
            script: script(font)?,
            truetype: font.kind() == OutlineKind::TrueType,
            synthetic: i64::from(style.faux_italic) + 2 * i64::from(style.faux_bold),
            axes: style
                .font
                .values()
                .iter()
                .map(|(_, v)| (f64::from(*v) * 65536.0).round() as i64)
                .collect(),
            version: font.version(),
        };
        Ok(self.add(entry))
    }

    /// The index of the default style sheet's font, added when it isn't there.
    pub(super) fn default_font(&mut self) -> i64 {
        self.named(DEFAULT_FONT)
    }

    /// The index of the font hidden characters are drawn in, added when it isn't there.
    pub(super) fn hidden_font(&mut self) -> i64 {
        self.named(HIDDEN_FONT)
    }

    /// The index of a font Photoshop has, by name, added when it isn't there.
    fn named(&mut self, name: &str) -> i64 {
        self.add(FontEntry {
            name: name.into(),
            script: 0,
            truetype: false,
            synthetic: 0,
            axes: Vec::new(),
            version: None,
        })
    }

    fn add(&mut self, entry: FontEntry) -> i64 {
        let i = match self.entries.iter().position(|f| *f == entry) {
            Some(i) => i,
            None => {
                self.entries.push(entry);
                self.entries.len() - 1
            }
        };
        i as i64
    }
}

/// The font's script as Photoshop records it in `FontSet`: 1 Japanese, 4 Korean, 0 otherwise
/// (Chinese included), from the code pages OS/2 says the font covers.
fn script(font: &crate::Font) -> Result<i64> {
    let face = font.face()?;
    let pages = face
        .os2()
        .ok()
        .and_then(|os2| os2.ul_code_page_range_1())
        .unwrap_or(0);
    let bit = |n: u32| pages >> n & 1 == 1;
    Ok(if bit(19) || bit(21) {
        4
    } else if bit(17) {
        1
    } else {
        0
    })
}
