//! Languages, as Photoshop's Character panel lists them.

/// The language of a span of text (the Character panel's Language menu). It picks the font's
/// forms for that language (`locl`), such as Korean brackets in a Korean font; for languages
/// without forms of their own, the font's default ones are used.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Language {
    /// English: USA.
    #[default]
    EnglishUsa,
    /// English: UK.
    EnglishUk,
    /// English: Canadian.
    EnglishCanadian,
    /// Arabic.
    Arabic,
    /// Bangla.
    Bangla,
    /// Bulgarian.
    Bulgarian,
    /// Burmese.
    Burmese,
    /// Catalan.
    Catalan,
    /// Croatian.
    Croatian,
    /// Czech.
    Czech,
    /// Danish.
    Danish,
    /// Dutch: 2005 Reform.
    Dutch,
    /// Dutch: Old Rules.
    DutchOldRules,
    /// Estonian.
    Estonian,
    /// Farsi.
    Farsi,
    /// Finnish.
    Finnish,
    /// French.
    French,
    /// French: Canadian.
    FrenchCanadian,
    /// German: 2006 Reform.
    German,
    /// German: 1996 Reform.
    German1996,
    /// German: Old Rules.
    GermanOldRules,
    /// German: Swiss, 2006 Reform.
    GermanSwiss,
    /// German: Swiss, 1996 Reform.
    GermanSwiss1996,
    /// Greek.
    Greek,
    /// Gujarati.
    Gujarati,
    /// Hebrew.
    Hebrew,
    /// Hindi.
    Hindi,
    /// Hungarian.
    Hungarian,
    /// Indonesian.
    Indonesian,
    /// Italian.
    Italian,
    /// Japanese.
    Japanese,
    /// Kannada.
    Kannada,
    /// Khmer.
    Khmer,
    /// Korean.
    Korean,
    /// Lao.
    Lao,
    /// Latvian.
    Latvian,
    /// Lithuanian.
    Lithuanian,
    /// Malayalam.
    Malayalam,
    /// Marathi.
    Marathi,
    /// Norwegian: Bokmål.
    NorwegianBokmal,
    /// Norwegian: Nynorsk.
    NorwegianNynorsk,
    /// Odia.
    Odia,
    /// Polish.
    Polish,
    /// Portuguese.
    Portuguese,
    /// Portuguese: Brazilian.
    PortugueseBrazilian,
    /// Punjabi.
    Punjabi,
    /// Romanian.
    Romanian,
    /// Russian.
    Russian,
    /// Sinhala.
    Sinhala,
    /// Slovak.
    Slovak,
    /// Slovenian.
    Slovenian,
    /// Spanish.
    Spanish,
    /// Swedish.
    Swedish,
    /// Tamil.
    Tamil,
    /// Telugu.
    Telugu,
    /// Thai.
    Thai,
    /// Turkish.
    Turkish,
    /// Ukrainian.
    Ukrainian,
    /// Vietnamese.
    Vietnamese,
}

impl Language {
    /// Photoshop's number for the language, and its BCP 47 tag, which picks the font's forms.
    fn entry(self) -> (i64, &'static str) {
        use Language::*;
        match self {
            EnglishUsa => (0, "en-US"),
            Finnish => (1, "fi"),
            French => (2, "fr"),
            FrenchCanadian => (3, "fr-CA"),
            German1996 => (4, "de"),
            GermanOldRules => (5, "de"),
            GermanSwiss1996 => (6, "de-CH"),
            Italian => (7, "it"),
            NorwegianBokmal => (8, "nb"),
            NorwegianNynorsk => (9, "nn"),
            Portuguese => (10, "pt"),
            PortugueseBrazilian => (11, "pt-BR"),
            Spanish => (12, "es"),
            Swedish => (13, "sv"),
            EnglishUk => (14, "en-GB"),
            DutchOldRules => (15, "nl"),
            Danish => (16, "da"),
            Catalan => (17, "ca"),
            Russian => (18, "ru"),
            Ukrainian => (19, "uk"),
            Bulgarian => (20, "bg"),
            Czech => (22, "cs"),
            Polish => (23, "pl"),
            Romanian => (24, "ro"),
            Greek => (25, "el"),
            Turkish => (26, "tr"),
            Hungarian => (28, "hu"),
            Japanese => (30, "ja"),
            Croatian => (31, "hr"),
            Hebrew => (32, "he"),
            Slovenian => (33, "sl"),
            Lithuanian => (36, "lt"),
            Latvian => (37, "lv"),
            Slovak => (38, "sk"),
            Arabic => (39, "ar"),
            Estonian => (40, "et"),
            Farsi => (41, "fa"),
            German => (42, "de"),
            Dutch => (43, "nl"),
            GermanSwiss => (44, "de-CH"),
            EnglishCanadian => (45, "en-CA"),
            Thai => (46, "th"),
            Vietnamese => (47, "vi"),
            Lao => (48, "lo"),
            Hindi => (49, "hi"),
            Marathi => (50, "mr"),
            Bangla => (51, "bn"),
            Punjabi => (52, "pa"),
            Gujarati => (53, "gu"),
            Odia => (54, "or"),
            Tamil => (55, "ta"),
            Telugu => (56, "te"),
            Kannada => (57, "kn"),
            Malayalam => (58, "ml"),
            Burmese => (59, "my"),
            Sinhala => (60, "si"),
            Khmer => (61, "km"),
            Indonesian => (62, "id"),
            Korean => (63, "ko"),
        }
    }

    /// Photoshop's number for the language (character key 38).
    pub(crate) fn number(self) -> i64 {
        self.entry().0
    }

    /// The language's BCP 47 tag, which picks the font's forms.
    pub(crate) fn tag(self) -> &'static str {
        self.entry().1
    }
}
