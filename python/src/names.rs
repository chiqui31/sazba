//! The names Python gives the library's choices: snake_case strings, one per variant.

use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use sazba::Alignment;
use sazba::{
    AntiAlias, BlendMode, Burasagari, Caps, CharacterAlignment, Composer, Digits, Direction,
    FirstBaselineMode, GlowTechnique, JapaneseForms, KashidaWidth, Kinsoku, KinsokuOrder, Language,
    LeadingType, Mojikumi, Orientation, OutlineKind, Position, StrokePosition, Unit, WarpStyle,
};

/// A choice Python names with a string.
pub(crate) trait Named: Copy + PartialEq + 'static {
    /// The names and the variants they stand for.
    const NAMES: &'static [(&'static str, Self)];

    /// The variant `name` stands for. Fails, naming `what` and the names it may be, when it
    /// stands for none.
    fn parse(name: &str, what: &str) -> PyResult<Self> {
        match Self::NAMES.iter().find(|(n, _)| *n == name) {
            Some((_, v)) => Ok(*v),
            None => {
                let names: Vec<String> =
                    Self::NAMES.iter().map(|(n, _)| format!("'{n}'")).collect();
                Err(PyValueError::new_err(format!(
                    "{what} must be one of {}, not '{name}'",
                    names.join(", ")
                )))
            }
        }
    }

    /// The variant's name.
    fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(_, v)| *v == self)
            .map_or("", |(n, _)| n)
    }
}

/// Names `$ty`'s variants.
macro_rules! named {
    ($ty:ty, { $($name:literal => $v:expr),* $(,)? }) => {
        impl Named for $ty {
            const NAMES: &'static [(&'static str, $ty)] = &[$(($name, $v)),*];
        }
    };
}

named!(Alignment, {
    "left" => Alignment::Left,
    "center" => Alignment::Center,
    "right" => Alignment::Right,
    "justify_left" => Alignment::JustifyLeft,
    "justify_center" => Alignment::JustifyCenter,
    "justify_right" => Alignment::JustifyRight,
    "justify_all" => Alignment::JustifyAll,
});
named!(Composer, { "single_line" => Composer::SingleLine, "every_line" => Composer::EveryLine });
named!(Direction, {
    "left_to_right" => Direction::LeftToRight,
    "right_to_left" => Direction::RightToLeft,
});
named!(KashidaWidth, {
    "none" => KashidaWidth::None,
    "short" => KashidaWidth::Short,
    "medium" => KashidaWidth::Medium,
    "long" => KashidaWidth::Long,
    "stylistic" => KashidaWidth::Stylistic,
});
named!(LeadingType, {
    "bottom_to_bottom" => LeadingType::BottomToBottom,
    "top_to_top" => LeadingType::TopToTop,
});
named!(Kinsoku, { "none" => Kinsoku::None, "hard" => Kinsoku::Hard, "soft" => Kinsoku::Soft });
named!(KinsokuOrder, {
    "push_in_first" => KinsokuOrder::PushInFirst,
    "push_out_first" => KinsokuOrder::PushOutFirst,
    "push_out_only" => KinsokuOrder::PushOutOnly,
});
named!(Mojikumi, {
    "none" => Mojikumi::None,
    "yakumono_hankaku" => Mojikumi::YakumonoHankaku,
    "yakumono_zenkaku" => Mojikumi::YakumonoZenkaku,
    "gyomatsu_yakumono_hankaku" => Mojikumi::GyomatsuYakumonoHankaku,
    "gyomatsu_yakumono_zenkaku" => Mojikumi::GyomatsuYakumonoZenkaku,
});
named!(Burasagari, {
    "none" => Burasagari::None,
    "regular" => Burasagari::Regular,
    "force" => Burasagari::Force,
});
named!(CharacterAlignment, {
    "default" => CharacterAlignment::Default,
    "roman_baseline" => CharacterAlignment::RomanBaseline,
    "em_box_top" => CharacterAlignment::EmBoxTop,
    "em_box_center" => CharacterAlignment::EmBoxCenter,
    "em_box_bottom" => CharacterAlignment::EmBoxBottom,
    "icf_top" => CharacterAlignment::IcfTop,
    "icf_bottom" => CharacterAlignment::IcfBottom,
});
named!(Caps, {
    "normal" => Caps::Normal,
    "small_caps" => Caps::SmallCaps,
    "all_caps" => Caps::AllCaps,
});
named!(Position, {
    "normal" => Position::Normal,
    "superscript" => Position::Superscript,
    "subscript" => Position::Subscript,
});
named!(JapaneseForms, {
    "default" => JapaneseForms::Default,
    "traditional" => JapaneseForms::Traditional,
    "expert" => JapaneseForms::Expert,
    "jis78" => JapaneseForms::Jis78,
    "jis83" => JapaneseForms::Jis83,
    "half_width" => JapaneseForms::HalfWidth,
    "third_width" => JapaneseForms::ThirdWidth,
    "quarter_width" => JapaneseForms::QuarterWidth,
    "full_width" => JapaneseForms::FullWidth,
    "proportional_width" => JapaneseForms::ProportionalWidth,
});
named!(Digits, {
    "default" => Digits::Default,
    "left_to_right_arabic" => Digits::LeftToRightArabic,
    "right_to_left_arabic" => Digits::RightToLeftArabic,
    "hindi" => Digits::Hindi,
    "farsi" => Digits::Farsi,
});
named!(Orientation, {
    "horizontal" => Orientation::Horizontal,
    "vertical" => Orientation::Vertical,
});
named!(AntiAlias, {
    "none" => AntiAlias::None,
    "sharp" => AntiAlias::Sharp,
    "crisp" => AntiAlias::Crisp,
    "strong" => AntiAlias::Strong,
    "smooth" => AntiAlias::Smooth,
});
named!(Unit, { "pixels" => Unit::Pixels, "points" => Unit::Points });
named!(FirstBaselineMode, {
    "ascent" => FirstBaselineMode::Ascent,
    "cap_height" => FirstBaselineMode::CapHeight,
    "leading" => FirstBaselineMode::Leading,
    "x_height" => FirstBaselineMode::XHeight,
});
named!(WarpStyle, {
    "arc" => WarpStyle::Arc,
    "arc_lower" => WarpStyle::ArcLower,
    "arc_upper" => WarpStyle::ArcUpper,
    "arch" => WarpStyle::Arch,
    "bulge" => WarpStyle::Bulge,
    "shell_lower" => WarpStyle::ShellLower,
    "shell_upper" => WarpStyle::ShellUpper,
    "flag" => WarpStyle::Flag,
    "wave" => WarpStyle::Wave,
    "fish" => WarpStyle::Fish,
    "rise" => WarpStyle::Rise,
    "fisheye" => WarpStyle::Fisheye,
    "inflate" => WarpStyle::Inflate,
    "squeeze" => WarpStyle::Squeeze,
    "twist" => WarpStyle::Twist,
});
named!(BlendMode, {
    "normal" => BlendMode::Normal,
    "multiply" => BlendMode::Multiply,
    "screen" => BlendMode::Screen,
    "overlay" => BlendMode::Overlay,
});
named!(GlowTechnique, { "softer" => GlowTechnique::Softer, "precise" => GlowTechnique::Precise });
named!(StrokePosition, {
    "outside" => StrokePosition::Outside,
    "inside" => StrokePosition::Inside,
    "center" => StrokePosition::Center,
});
named!(OutlineKind, {
    "truetype" => OutlineKind::TrueType,
    "cff" => OutlineKind::Cff,
    "cff2" => OutlineKind::Cff2,
});
named!(Language, {
    "english_usa" => Language::EnglishUsa,
    "english_uk" => Language::EnglishUk,
    "english_canadian" => Language::EnglishCanadian,
    "arabic" => Language::Arabic,
    "bangla" => Language::Bangla,
    "bulgarian" => Language::Bulgarian,
    "burmese" => Language::Burmese,
    "catalan" => Language::Catalan,
    "croatian" => Language::Croatian,
    "czech" => Language::Czech,
    "danish" => Language::Danish,
    "dutch" => Language::Dutch,
    "dutch_old_rules" => Language::DutchOldRules,
    "estonian" => Language::Estonian,
    "farsi" => Language::Farsi,
    "finnish" => Language::Finnish,
    "french" => Language::French,
    "french_canadian" => Language::FrenchCanadian,
    "german" => Language::German,
    "german_1996" => Language::German1996,
    "german_old_rules" => Language::GermanOldRules,
    "german_swiss" => Language::GermanSwiss,
    "german_swiss_1996" => Language::GermanSwiss1996,
    "greek" => Language::Greek,
    "gujarati" => Language::Gujarati,
    "hebrew" => Language::Hebrew,
    "hindi" => Language::Hindi,
    "hungarian" => Language::Hungarian,
    "indonesian" => Language::Indonesian,
    "italian" => Language::Italian,
    "japanese" => Language::Japanese,
    "kannada" => Language::Kannada,
    "khmer" => Language::Khmer,
    "korean" => Language::Korean,
    "lao" => Language::Lao,
    "latvian" => Language::Latvian,
    "lithuanian" => Language::Lithuanian,
    "malayalam" => Language::Malayalam,
    "marathi" => Language::Marathi,
    "norwegian_bokmal" => Language::NorwegianBokmal,
    "norwegian_nynorsk" => Language::NorwegianNynorsk,
    "odia" => Language::Odia,
    "polish" => Language::Polish,
    "portuguese" => Language::Portuguese,
    "portuguese_brazilian" => Language::PortugueseBrazilian,
    "punjabi" => Language::Punjabi,
    "romanian" => Language::Romanian,
    "russian" => Language::Russian,
    "sinhala" => Language::Sinhala,
    "slovak" => Language::Slovak,
    "slovenian" => Language::Slovenian,
    "spanish" => Language::Spanish,
    "swedish" => Language::Swedish,
    "tamil" => Language::Tamil,
    "telugu" => Language::Telugu,
    "thai" => Language::Thai,
    "turkish" => Language::Turkish,
    "ukrainian" => Language::Ukrainian,
    "vietnamese" => Language::Vietnamese,
});
