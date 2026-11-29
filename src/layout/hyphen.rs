//! Hyphenation: where a word may break with a hyphen at the end of a line in a box.
//!
//! The break points come from Liang's patterns (TeX's method), in the `hyph_xx_XX.dic` format of
//! Hunspell's hyphenation library: short letter sequences with a digit between letters. Every
//! pattern found in a word lays its digits on the word's gaps, the highest digit wins, and an odd
//! one allows a break. US English patterns are built in (`data/hyph_en_US.dic`); others are
//! registered per language ([`Document::set_hyphenation`]).
//!
//! The paragraph's settings ([`Hyphenation`]) then decide which break points count:
//!
//! * a word is hyphenated when it has more letters than *Words Longer Than*, counting every part
//!   of a compound joined by hyphens or dashes;
//! * each part keeps *After First* letters before a break and *Before Last* letters after it,
//!   an apostrophe counting as the edge of a part: French elisions break after it (`d'im-`),
//!   English contractions not before it (`shouldn't`);
//! * capitalized words stay whole when *Hyphenate Capitalized Words* is off;
//! * a soft hyphen (U+00AD) is a break point too;
//! * Arabic, Hebrew, Chinese, Japanese, Korean, Thai, Lao, Khmer and Myanmar are never
//!   hyphenated.
//!
//! [`Document::set_hyphenation`]: crate::Document::set_hyphenation

use std::collections::HashMap;

use super::Language;
use crate::units::{Unit, Units};
use crate::{Error, Result};

/// Photoshop's range of *Words Longer Than*, in letters.
const WORD_SIZES: std::ops::RangeInclusive<u32> = 2..=25;

/// Photoshop's range of *After First* and *Before Last*, in letters.
const PART_SIZES: std::ops::RangeInclusive<u32> = 1..=15;

/// Photoshop's range of the hyphen limit, in lines.
const LIMITS: std::ops::RangeInclusive<u32> = 0..=25;

/// Photoshop's range of the hyphenation zone, in points.
const ZONES: std::ops::RangeInclusive<f32> = 0.0..=8640.0;

/// The soft hyphen, U+00AD: a break point typed in the text, invisible unless a line breaks at it.
pub(crate) const SOFT_HYPHEN: char = '\u{AD}';

/// How a paragraph's words are hyphenated in a box (Photoshop's Hyphenation dialog). Point type
/// is never hyphenated.
#[derive(Clone, Debug, PartialEq)]
pub struct Hyphenation {
    /// Whether words are hyphenated (the Paragraph panel's Hyphenate box); on by default.
    pub enabled: bool,
    /// Only words with more letters than this are hyphenated: 2 to 25, 6 by default.
    pub words_longer_than: u32,
    /// The letters a word keeps before a hyphen: 1 to 15, 2 by default.
    pub after_first: u32,
    /// The letters a word keeps after a hyphen: 1 to 15, 2 by default.
    pub before_last: u32,
    /// The most lines in a row that end with a hyphen: 0 (no limit) to 25, 8 by default.
    pub limit: u32,
    /// The hyphenation zone, in points whatever the document's type unit: a ragged line the
    /// single-line composer sets that would end this close to its edge without its last word
    /// isn't hyphenated. 0 to 8640, 36 by default.
    pub zone: f32,
    /// Whether words starting with a capital are hyphenated; yes by default.
    pub capitalized: bool,
}

impl Default for Hyphenation {
    /// Photoshop's defaults: on, words longer than 6 letters, 2 letters before and after a
    /// hyphen, a limit of 8 lines in a row, a 36-point zone, capitalized words hyphenated.
    fn default() -> Hyphenation {
        Hyphenation {
            enabled: true,
            words_longer_than: 6,
            after_first: 2,
            before_last: 2,
            limit: 8,
            zone: 36.0,
            capitalized: true,
        }
    }
}

impl Hyphenation {
    /// Checks every setting is in Photoshop's range (see each field).
    pub(crate) fn check(&self) -> Result<()> {
        for (what, v, range) in [
            ("words longer than", self.words_longer_than, WORD_SIZES),
            ("after first", self.after_first, PART_SIZES),
            ("before last", self.before_last, PART_SIZES),
            ("hyphen limit", self.limit, LIMITS),
        ] {
            if !range.contains(&v) {
                return Err(Error::Invalid(format!(
                    "the hyphenation's {what} must be {} to {}, not {v}",
                    range.start(),
                    range.end()
                )));
            }
        }
        let points = Units {
            unit: Unit::Points,
            ppi: 72.0,
        };
        points.check("hyphenation zone", self.zone, ZONES)
    }

    /// The most lines in a row that may end with a hyphen: the limit, none for 0.
    pub(crate) fn most_in_a_row(&self) -> u32 {
        match self.limit {
            0 => u32::MAX,
            limit => limit,
        }
    }
}

/// Hyphenation patterns for one language: Liang's patterns, as Hunspell's hyphenation library
/// reads them from a `hyph_xx_XX.dic` file (LibreOffice ships one per language). A file may hold
/// two levels, split by `NEXTLEVEL`: compound joints first, then syllables (see
/// [`HyphenationPatterns::parse`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HyphenationPatterns {
    /// The patterns that find a compound's joints, if any.
    compound: Option<Level>,
    /// The patterns that break each part between syllables.
    syllables: Level,
}

/// One level of patterns.
#[derive(Clone, Debug, Default, PartialEq)]
struct Level {
    /// Each pattern's letters, and the digit in each of its gaps (one more than its letters).
    table: HashMap<String, Vec<u8>>,
    /// The longest pattern, in letters.
    longest: usize,
}

impl HyphenationPatterns {
    /// Reads patterns from a `hyph_xx_XX.dic` file, in UTF-8 or ISO 8859-1 as its first line
    /// says. Fails when the file can't be read, is in another charset (convert it to UTF-8 and
    /// write `UTF-8` on its first line), or holds no pattern.
    pub fn from_file(path: impl AsRef<std::path::Path>) -> Result<HyphenationPatterns> {
        let bytes = std::fs::read(path)?;
        let first = bytes.split(|&b| b == b'\n').next().unwrap_or_default();
        let charset = String::from_utf8_lossy(first).trim().to_ascii_uppercase();
        let text = match charset.as_str() {
            "UTF-8" => String::from_utf8_lossy(&bytes).into_owned(),
            "ISO8859-1" | "ISO-8859-1" => bytes.iter().map(|&b| char::from(b)).collect(),
            _ => {
                return Err(Error::Invalid(format!(
                    "the hyphenation file is in {charset:?}: only UTF-8 and ISO8859-1 are read"
                )));
            }
        };
        HyphenationPatterns::parse(&text)
    }

    /// Reads patterns from the text of a `hyph_xx_XX.dic` file: its charset line, then one
    /// pattern per line (`.ach4`, `4b1ly`…). With a `NEXTLEVEL` line, the patterns before it
    /// find a compound's joints and those after it break each part of the compound, as
    /// Hunspell's library reads them; a third level is left out. Comments (`%` and `#`) and the
    /// file's settings (its letter minimums: the paragraph's settings decide) are left out, as
    /// is what follows a `/` in a pattern. Fails when the text holds no pattern.
    pub fn parse(text: &str) -> Result<HyphenationPatterns> {
        let mut levels = vec![Level::default()];
        for line in text.lines().skip(1) {
            let word = line.split_whitespace().next().unwrap_or("");
            if word == "NEXTLEVEL" {
                levels.push(Level::default());
                continue;
            }
            if word.is_empty() || word.starts_with(['%', '#']) || keyword(word) {
                continue;
            }
            let pattern = word.split('/').next().unwrap_or("");
            let mut letters = String::new();
            let mut digits = vec![0];
            for c in pattern.chars() {
                match c.to_digit(10) {
                    Some(d) => {
                        if let Some(last) = digits.last_mut() {
                            *last = d as u8;
                        }
                    }
                    None => {
                        letters.extend(c.to_lowercase());
                        digits.push(0);
                    }
                }
            }
            if letters.is_empty() {
                continue;
            }
            if let Some(level) = levels.last_mut() {
                level.longest = level.longest.max(letters.chars().count());
                level.table.insert(letters, digits);
            }
        }
        let mut levels = levels.into_iter().filter(|l| !l.table.is_empty());
        let patterns = match (levels.next(), levels.next()) {
            (Some(compound), Some(syllables)) => HyphenationPatterns {
                compound: Some(compound),
                syllables,
            },
            (Some(syllables), None) => HyphenationPatterns {
                compound: None,
                syllables,
            },
            (None, _) => {
                return Err(Error::Invalid(
                    "the hyphenation file holds no pattern".into(),
                ));
            }
        };
        Ok(patterns)
    }

    /// For each gap of `word` (lowercase letters), whether it may break there: `word.len() + 1`
    /// values, the first and last for its ends. A compound breaks at its joints, and each part
    /// between them at its syllables.
    fn gaps(&self, word: &[char]) -> Vec<bool> {
        let Some(compound) = &self.compound else {
            return self.syllables.gaps(word);
        };
        let joints = compound.gaps(word);
        let mut out = vec![false; word.len() + 1];
        let mut from = 0;
        for k in 1..=word.len() {
            if k < word.len() && !joints[k] {
                continue;
            }
            let part = self.syllables.gaps(&word[from..k]);
            for (j, &gap) in part.iter().enumerate().take(k - from).skip(1) {
                out[from + j] = gap;
            }
            if k < word.len() {
                out[k] = true;
            }
            from = k;
        }
        out
    }
}

impl Level {
    /// For each gap of `word` (lowercase letters), whether these patterns break it:
    /// `word.len() + 1` values, the first and last for its ends.
    fn gaps(&self, word: &[char]) -> Vec<bool> {
        let mut marked: Vec<char> = Vec::with_capacity(word.len() + 2);
        marked.push('.');
        marked.extend(word);
        marked.push('.');
        let mut digits = vec![0u8; marked.len() + 1];
        let mut key = String::new();
        for i in 0..marked.len() {
            key.clear();
            for (j, &c) in marked[i..].iter().take(self.longest).enumerate() {
                key.push(c);
                if let Some(pattern) = self.table.get(&key) {
                    for (k, &d) in pattern.iter().enumerate().take(j + 2) {
                        digits[i + k] = digits[i + k].max(d);
                    }
                }
            }
        }
        // The gap before `word[k]` is the one before `marked[k + 1]`.
        (0..=word.len()).map(|k| digits[k + 1] % 2 == 1).collect()
    }
}

/// Whether `word` is a setting of the file (`LEFTHYPHENMIN`, `NOHYPHEN`…).
fn keyword(word: &str) -> bool {
    word.len() > 3 && word.chars().all(|c| c.is_ascii_uppercase())
}

/// The hyphenation patterns of a document: US English built in, and those registered for other
/// languages.
#[derive(Clone, Debug, Default)]
pub(crate) struct Dictionaries {
    registered: HashMap<Language, std::sync::Arc<HyphenationPatterns>>,
}

impl Dictionaries {
    /// Sets `language`'s patterns.
    pub(crate) fn set(&mut self, language: Language, patterns: HyphenationPatterns) {
        self.registered
            .insert(language, std::sync::Arc::new(patterns));
    }

    /// `language`'s patterns: its registered ones, else the built-in US English ones for US
    /// English.
    pub(crate) fn get(&self, language: Language) -> Option<&HyphenationPatterns> {
        match self.registered.get(&language) {
            Some(patterns) => Some(patterns),
            None if language == Language::EnglishUsa => us_english(),
            None => None,
        }
    }
}

/// The built-in US English patterns, read once.
fn us_english() -> Option<&'static HyphenationPatterns> {
    static PATTERNS: std::sync::OnceLock<Option<HyphenationPatterns>> = std::sync::OnceLock::new();
    PATTERNS
        .get_or_init(|| HyphenationPatterns::parse(include_str!("../../data/hyph_en_US.dic")).ok())
        .as_ref()
}

/// A word to hyphenate: a compound, words joined by hyphens or dashes without spaces, each a
/// stretch of letters, marks, soft hyphens and apostrophes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Word {
    /// The compound's parts, each a range of `chars`.
    pub(crate) parts: Vec<std::ops::Range<usize>>,
}

/// Whether `c` belongs to a word that may be hyphenated: a letter of a hyphenated script, a mark,
/// a soft hyphen, an apostrophe or a joiner. Such a word stops where Chinese or Japanese starts,
/// as in "これはPhotoshopの".
pub(crate) fn in_word(c: char) -> bool {
    (c.is_alphabetic() && !never_hyphenated(c))
        || is_mark(c)
        || matches!(c, SOFT_HYPHEN | '\'' | '’' | '\u{200c}' | '\u{200d}')
}

/// Whether `c` joins the parts of a compound: a hyphen or a dash.
fn joins(c: char) -> bool {
    matches!(c, '-' | '\u{2010}' | '\u{2011}' | '\u{2013}' | '\u{2014}')
}

/// Whether `c` is a combining mark that the Alphabetic property leaves out: the combining
/// diacritics, and the signs of the Indic scripts (viramas, nuktas).
fn is_mark(c: char) -> bool {
    let n = u32::from(c);
    matches!(
        n,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF
    ) || ((0x0900..=0x0DFF).contains(&n) && !c.is_alphanumeric())
}

/// The word around character `at` of `chars` (see [`Word`]); `None` when `at` isn't in one.
pub(crate) fn word_at(chars: &[char], at: usize) -> Option<Word> {
    if !chars.get(at).is_some_and(|&c| in_word(c)) {
        return None;
    }
    // The part around `at`, then the parts joined to it on either side.
    let part = |at: usize| {
        let start = (0..at)
            .rev()
            .take_while(|&i| in_word(chars[i]))
            .last()
            .unwrap_or(at);
        let end = at + chars[at..].iter().take_while(|&&c| in_word(c)).count();
        start..end
    };
    let mut parts = vec![part(at)];
    while let Some(first) = parts.first().map(|p| p.start) {
        let joined = first >= 2 && joins(chars[first - 1]) && in_word(chars[first - 2]);
        if !joined {
            break;
        }
        parts.insert(0, part(first - 2));
    }
    while let Some(last) = parts.last().map(|p| p.end) {
        let joined = last + 1 < chars.len() && joins(chars[last]) && in_word(chars[last + 1]);
        if !joined {
            break;
        }
        parts.push(part(last + 1));
    }
    Some(Word { parts })
}

/// Whether `c` is in a script that is never hyphenated: Arabic, Hebrew, Chinese, Japanese,
/// Korean, Thai, Lao, Khmer or Myanmar.
fn never_hyphenated(c: char) -> bool {
    matches!(
        u32::from(c),
        0x0590..=0x08FF
            | 0x0E00..=0x0EFF
            | 0x1000..=0x109F
            | 0x1100..=0x11FF
            | 0x1780..=0x17FF
            | 0x2E80..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7FF
            | 0xF900..=0xFAFF
            | 0xFB1D..=0xFDFF
            | 0xFE70..=0xFEFF
            | 0x20000..=0x3FFFF
    )
}

/// Whether `word` of `chars` may be hyphenated under `settings`: in a hyphenated script, longer
/// than *Words Longer Than*, and not capitalized when capitalized words aren't hyphenated.
pub(crate) fn hyphenable(chars: &[char], word: &Word, settings: &Hyphenation) -> bool {
    let all = || word.parts.iter().flat_map(|p| &chars[p.clone()]);
    if all().any(|&c| never_hyphenated(c)) {
        return false;
    }
    let letters = all().filter(|c| c.is_alphabetic()).count();
    let first = all().next().copied();
    letters > settings.words_longer_than as usize
        && (settings.capitalized || !first.is_some_and(char::is_uppercase))
}

/// The places `word` of `chars`, a word that may be hyphenated ([`hyphenable`]), may break with a
/// hyphen under `settings`, as indices of `chars` (the break goes before the character), in
/// order: the patterns' break points and its soft hyphens', within each part's letter limits,
/// an apostrophe counting as the edge of a part. A point may fall before a mark: a line breaks
/// between shaped characters only, and leaves such a point out.
pub(crate) fn points(
    chars: &[char],
    word: &Word,
    settings: &Hyphenation,
    patterns: &HyphenationPatterns,
) -> Vec<usize> {
    let mut out = Vec::new();
    for part in &word.parts {
        // The part's letters, marks and apostrophes (as the patterns write them), lowercase, and
        // where each sits in `chars`.
        let mut lower: Vec<char> = Vec::new();
        let mut at: Vec<usize> = Vec::new();
        for i in part.clone() {
            let c = match chars[i] {
                SOFT_HYPHEN | '\u{200c}' | '\u{200d}' => continue,
                '’' => '\'',
                c => c.to_lowercase().next().unwrap_or(c),
            };
            lower.push(c);
            at.push(i);
        }
        let (n, before, after) = (
            lower.len(),
            settings.after_first as usize,
            settings.before_last as usize,
        );
        if n < before + after {
            continue;
        }
        let gaps = patterns.gaps(&lower);
        // The gaps with `before` letters before them and `after` after them.
        let kept = at.iter().zip(&gaps).enumerate();
        for (k, (&i, &gap)) in kept.take(n - after + 1).skip(before) {
            // A soft hyphen right before the letter: break after it.
            let soft = i > part.start && chars[i - 1] == SOFT_HYPHEN;
            // The letters from the apostrophe before, and to the one after.
            let from = lower[..k]
                .iter()
                .rposition(|&c| c == '\'')
                .map_or(k, |a| k - a - 1);
            let to = lower[k..].iter().position(|&c| c == '\'').unwrap_or(n - k);
            if from < before || to < after {
                continue;
            }
            if (k > 0 && gap) || soft {
                out.push(i);
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// The pieces `text` breaks into under `settings`, with the built-in patterns.
    fn hyphenated(text: &str, settings: &Hyphenation) -> Vec<String> {
        let chars: Vec<char> = text.chars().collect();
        let word = word_at(&chars, 0).unwrap();
        if !hyphenable(&chars, &word, settings) {
            return vec![text.to_string()];
        }
        let points = points(&chars, &word, settings, us_english().unwrap());
        let mut pieces = Vec::new();
        let mut from = 0;
        for p in points.into_iter().chain([chars.len()]) {
            pieces.push(chars[from..p].iter().collect());
            from = p;
        }
        pieces
    }

    #[test]
    fn liangs_example_breaks_as_in_his_thesis() {
        let patterns = HyphenationPatterns::parse(
            "UTF-8\nhy3ph\nhe2n\nhena4\nhen5at\n1na\nn2at\n1tio\n2io\no2n\n",
        )
        .unwrap();
        let word: Vec<char> = "hyphenation".chars().collect();
        let gaps = patterns.gaps(&word);
        let at: Vec<usize> = (1..word.len()).filter(|&k| gaps[k]).collect();
        // hy-phen-ation.
        assert_eq!(at, [2, 6]);
    }

    #[test]
    fn us_english_is_built_in() {
        let settings = Hyphenation::default();
        assert_eq!(
            hyphenated("hyphenation", &settings),
            ["hy", "phen", "ation"]
        );
        assert_eq!(hyphenated("Photoshop", &settings), ["Pho", "to", "shop"]);
    }

    #[test]
    fn the_settings_choose_which_points_count() {
        let mut settings = Hyphenation::default();
        // Six letters or fewer stay whole.
        assert_eq!(hyphenated("matter", &settings), ["matter"]);
        // Capitalized words, when told so.
        settings.capitalized = false;
        assert_eq!(hyphenated("Photoshop", &settings), ["Photoshop"]);
        // Letters kept before and after a hyphen.
        settings.after_first = 3;
        settings.before_last = 5;
        assert_eq!(hyphenated("hyphenation", &settings), ["hyphen", "ation"]);
        // Contractions stay whole.
        settings = Hyphenation::default();
        assert_eq!(hyphenated("shouldn't've", &settings), ["shouldn't've"]);
        assert_eq!(hyphenated("o'clock's", &settings), ["o'clock's"]);
        // Scripts that are never hyphenated, and a word that stops where Japanese starts.
        let chars: Vec<char> = "مرحباًبالعالم".chars().collect();
        assert_eq!(word_at(&chars, 0), None);
        let chars: Vec<char> = "これはPhotoshopの".chars().collect();
        let parts = word_at(&chars, 5).unwrap().parts;
        assert_eq!((parts.len(), parts[0].start, parts[0].end), (1, 3, 12));
    }

    #[test]
    fn a_compound_counts_its_letters_together_and_hyphenates_each_part() {
        let chars: Vec<char> = "a well-understood plan".chars().collect();
        let word = word_at(&chars, 4).unwrap();
        assert_eq!(word.parts, [2..6, 7..17]);
        let points = points(
            &chars,
            &word,
            &Hyphenation::default(),
            us_english().unwrap(),
        );
        let text: String = chars.iter().collect();
        let pieces: Vec<&str> = points.iter().map(|&p| &text[p..p + 2]).collect();
        // un-der-stood.
        assert_eq!(pieces, ["de", "st"]);
    }

    #[test]
    fn an_apostrophe_is_the_edge_of_a_part() {
        // Patterns that break "im-pression" and "should-n't".
        let patterns = HyphenationPatterns::parse("UTF-8\nm1p\nd1n\n").unwrap();
        let settings = Hyphenation::default();
        let at = |text: &str| {
            let chars: Vec<char> = text.chars().collect();
            let word = word_at(&chars, 0).unwrap();
            points(&chars, &word, &settings, &patterns)
        };
        // Two letters after the elision's apostrophe: a break.
        assert_eq!(at("d’impression"), [4]);
        // One letter before the contraction's: none.
        assert_eq!(at("shouldn't"), [] as [usize; 0]);
    }

    #[test]
    fn a_soft_hyphen_is_a_break_point() {
        // "xyz" gets no point from the patterns.
        assert_eq!(
            hyphenated("xyzxyz\u{ad}xyzxyz", &Hyphenation::default()),
            ["xyzxyz\u{ad}", "xyzxyz"]
        );
    }

    #[test]
    fn a_compound_breaks_at_its_joints_then_each_part_at_its_syllables() {
        // The first level marks "dampf|schiff"; the second breaks "dampf" nowhere and "schiffe"
        // before its "fe".
        let patterns =
            HyphenationPatterns::parse("UTF-8\ndampf1schiff\nNEXTLEVEL\nf1fe\n").unwrap();
        let word: Vec<char> = "dampfschiffe".chars().collect();
        let gaps = patterns.gaps(&word);
        let at: Vec<usize> = (1..word.len()).filter(|&k| gaps[k]).collect();
        assert_eq!(at, [5, 10]);
        // Read whole, the second level alone breaks "dampfschiffe" before its "fe" only.
        let syllables = HyphenationPatterns::parse("UTF-8\nf1fe\n").unwrap();
        let gaps = syllables.gaps(&word);
        assert_eq!((1..word.len()).filter(|&k| gaps[k]).count(), 1);
    }

    #[test]
    fn files_are_read_in_utf_8_or_iso_8859_1_only() {
        let path = std::env::temp_dir().join(format!("sazba-hyph-{}.dic", std::process::id()));
        std::fs::write(&path, b"ISO8859-1\n1n\xe9\n").unwrap();
        let patterns = HyphenationPatterns::from_file(&path).unwrap();
        assert!(patterns.syllables.table.contains_key("né"));
        std::fs::write(&path, b"KOI8-R\n1na\n").unwrap();
        assert!(HyphenationPatterns::from_file(&path).is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn settings_out_of_photoshops_ranges_are_refused() {
        for settings in [
            Hyphenation {
                words_longer_than: 1,
                ..Default::default()
            },
            Hyphenation {
                before_last: 16,
                ..Default::default()
            },
            Hyphenation {
                zone: -1.0,
                ..Default::default()
            },
        ] {
            assert!(settings.check().is_err(), "{settings:?}");
        }
        assert!(Hyphenation::default().check().is_ok());
    }
}
