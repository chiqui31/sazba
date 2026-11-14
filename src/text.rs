//! Text as a layer holds it: spans in their character styles, paragraphs in their paragraph
//! styles, set from a point (Photoshop's Point Type) and drawn.

use crate::curves::Path;
use crate::layout::{FAUX_BOLD, FAUX_ITALIC_DEGREES, set_lines};
use crate::layout::{ambiguous_return, paragraphs, written};
use crate::render::{ink, outline, paint};
use crate::units::Units;
use crate::{CharacterStyle, Error, Image, ParagraphStyle, Result, Span};

/// Text set from a point (Photoshop's Point Type): spans of text, each in its own style, one
/// after the other on a baseline, starting a new line at every return (see [`hard_return`] and
/// [`soft_return`]). The point is the first baseline's origin: where the layer is placed (see
/// [`Document::add`]).
///
/// [`hard_return`]: crate::hard_return
/// [`soft_return`]: crate::soft_return
/// [`Document::add`]: crate::Document::add
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    /// The spans, in the order of the text: at least one.
    pub spans: Vec<Span>,
    /// The paragraphs' styles, in the order of the text: paragraph `i` takes style `i`, and the
    /// paragraphs past the last style take it. Empty, every paragraph takes the default style.
    /// There can't be more styles than paragraphs.
    pub paragraphs: Vec<ParagraphStyle>,
}

impl Text {
    /// `text` in `style`, every paragraph in the default paragraph style.
    pub fn new(text: impl Into<String>, style: CharacterStyle) -> Text {
        Text {
            spans: vec![Span::new(text, style)],
            paragraphs: Vec::new(),
        }
    }

    /// The text with `text` in `style` added at the end.
    pub fn then(mut self, text: impl Into<String>, style: CharacterStyle) -> Text {
        self.spans.push(Span::new(text, style));
        self
    }

    /// The text with every paragraph in `style`.
    pub fn paragraph(mut self, style: ParagraphStyle) -> Text {
        self.paragraphs = vec![style];
        self
    }

    /// The whole text: the spans' text, one after the other.
    pub fn text(&self) -> String {
        self.spans.iter().map(|s| s.text.as_str()).collect()
    }

    /// The characters of the text that break it without saying whether as a hard or a soft
    /// return ([`ambiguous_return`]), each taken as a hard return: `(byte offset in the text,
    /// character)`.
    ///
    /// [`ambiguous_return`]: crate::ambiguous_return
    pub(crate) fn ambiguous_returns(&self) -> Vec<(usize, char)> {
        self.text()
            .char_indices()
            .filter(|&(_, c)| ambiguous_return(c))
            .collect()
    }

    /// The name Photoshop gives a type layer: its text, with a space for each return.
    pub(crate) fn layer_name(&self) -> String {
        written(&self.spans)
            .iter()
            .map(|w| {
                if matches!(w.c, '\r' | '\u{3}') {
                    ' '
                } else {
                    w.c
                }
            })
            .collect()
    }

    /// The text with its lengths, given in `units`, in pixels. Fails when it has no span or more
    /// paragraph styles than paragraphs, or a style is out of Photoshop's ranges (see
    /// [`CharacterStyle`] and [`ParagraphStyle`]).
    pub(crate) fn in_pixels(&self, units: Units) -> Result<Text> {
        if self.spans.is_empty() {
            return Err(Error::Invalid("text needs at least one span".into()));
        }
        for span in &self.spans {
            span.style.check(units)?;
        }
        let count = paragraphs(&self.spans);
        if self.paragraphs.len() > count {
            return Err(Error::Invalid(format!(
                "{} paragraph styles for {count} paragraphs",
                self.paragraphs.len()
            )));
        }
        for style in &self.paragraphs {
            style.check(units)?;
        }
        let px = |v: f32| units.to_pixels(v);
        let mut text = self.clone();
        for span in &mut text.spans {
            let s = &mut span.style;
            s.size = px(s.size);
            s.leading = s.leading.map(px);
            s.baseline_shift = px(s.baseline_shift);
        }
        for p in &mut text.paragraphs {
            for v in [
                &mut p.first_line_indent,
                &mut p.start_indent,
                &mut p.end_indent,
                &mut p.space_before,
                &mut p.space_after,
            ] {
                *v = px(*v);
            }
        }
        Ok(text)
    }

    /// Sets and draws the text, its lengths in pixels (see [`Text::in_pixels`]), from `origin`,
    /// the first baseline's origin on the canvas. Fails when the text can't be shaped or drawn.
    pub(crate) fn set(&self, origin: (f64, f64)) -> Result<Set> {
        let lines = set_lines(&self.spans, &self.paragraphs)?;

        // The outlines in text space (pixels, the origin at the first baseline's start, y down),
        // by span. Faux italic slants them, faux bold grows them by half its widening on every
        // side.
        let mut by_span: Vec<Vec<Path>> = vec![Vec::new(); self.spans.len()];
        for line in &lines {
            for g in &line.glyphs {
                let st = &self.spans[g.span].style;
                let scale = (g.x_scale, f64::from(st.vertical_scale));
                let slant = if st.faux_italic {
                    FAUX_ITALIC_DEGREES.to_radians().tan()
                } else {
                    0.0
                };
                let at = (g.x, line.baseline + g.y);
                let Some(path) = outline(&st.font, g.id, g.size as f32, at, scale, slant)? else {
                    continue;
                };
                let path = if st.faux_bold {
                    path.embolden(f64::from(FAUX_BOLD) / 2.0 * g.size)
                } else {
                    path
                };
                by_span[g.span].push(path);
            }
        }
        // The ink is the glyphs': the box Photoshop writes leaves the lines out.
        let ink = ink(&by_span.concat());
        for line in &lines {
            for (i, span) in self.spans.iter().enumerate() {
                if let Some((x0, x1)) = line.reach[i] {
                    let drawn = decorations(&span.style, x0, x1);
                    by_span[i].extend(drawn.iter().map(|p| p.map(|(x, y)| (x, y + line.baseline))));
                }
            }
        }
        // On the canvas, painted span after span in their colors.
        let (ox, oy) = origin;
        let groups: Vec<([u8; 3], Vec<Path>)> = self
            .spans
            .iter()
            .zip(&by_span)
            .map(|(span, paths)| {
                let moved = paths
                    .iter()
                    .map(|p| p.map(|(x, y)| (x + ox, y + oy)))
                    .collect();
                (span.style.color, moved)
            })
            .collect();
        let image = paint(&groups)?;

        // The text box: across every line with its spaces, from the first line's highest em box
        // top to the last line's lowest bounding box bottom, grown to hold the ink.
        let left = lines.iter().map(|l| l.left).fold(f64::INFINITY, f64::min);
        let right = lines
            .iter()
            .map(|l| l.left + l.width)
            .fold(f64::NEG_INFINITY, f64::max);
        let (top, bottom) = match (lines.first(), lines.last()) {
            (Some(first), Some(last)) => (first.top, last.baseline + last.bottom),
            _ => (0.0, 0.0),
        };
        let mut text_box = [left, top, right, bottom];
        if let Some(i) = ink {
            text_box = [
                text_box[0].min(i[0]),
                text_box[1].min(i[1]),
                text_box[2].max(i[2]),
                text_box[3].max(i[3]),
            ];
        }
        Ok(Set {
            image,
            text_box,
            ink: ink.unwrap_or(text_box),
            faux_in_variable_font: self.spans.iter().any(|s| s.style.faux_in_variable_font()),
        })
    }
}

/// Text set and drawn.
#[derive(Clone, Debug)]
pub(crate) struct Set {
    /// The pixels on the canvas.
    pub(crate) image: Image,
    /// The text box in text space: across every line with its spaces, from the first line's
    /// highest em box top to the last line's lowest bounding box bottom, grown to hold the ink.
    pub(crate) text_box: [f64; 4],
    /// The glyphs' ink in text space; the text box without ink.
    pub(crate) ink: [f64; 4],
    /// Whether a span has faux bold or italic in a variable font.
    pub(crate) faux_in_variable_font: bool,
}

/// A span's underline and strikethrough, as rectangles in text space from `x0` to `x1` along the
/// line, as thick as the font's underline:
///
/// * the underline centered halfway between the font's underline position and its bounding box's
///   bottom (none when the position is below that bottom), at the span's size and baseline
///   shift: a superscript or subscript keeps the line's underline, as Photoshop draws it;
/// * the strikethrough at half the x-height, through the glyphs as drawn: a superscript's
///   through the superscript.
fn decorations(style: &CharacterStyle, x0: f64, x1: f64) -> Vec<Path> {
    let m = style.font.metrics();
    let mut lines = Vec::new();
    let line = |size: f64, y: f64| {
        let half = f64::from(m.underline_thickness) * size / 2.0;
        Path::rectangle(x0, y - half, x1, y + half)
    };
    if style.underline {
        if let Some(center) = m.underline_center() {
            let size = f64::from(style.size);
            lines.push(line(
                size,
                f64::from(center) * size - f64::from(style.baseline_shift),
            ));
        }
    }
    if style.strikethrough {
        let (size, shift) = style.placed_size();
        let (size, shift) = (f64::from(size), f64::from(shift));
        let height = f64::from(m.strikethrough_center()) * size * f64::from(style.vertical_scale);
        lines.push(line(size, -height - shift));
    }
    lines
}

/// Drawing: type's pixels, on the fonts in `tests/fonts` (OFL).
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::layout::shape;
    use crate::{Font, Instance, Language};

    fn font(name: &str) -> Font {
        let path = format!("{}/tests/fonts/{name}", env!("CARGO_MANIFEST_DIR"));
        Font::from_file(path).unwrap()
    }

    /// `text` in `instance` at `size` pixels, drawn from `origin`.
    fn drawn(instance: impl Into<Instance>, text: &str, size: f32, origin: (f64, f64)) -> Image {
        let t = Text::new(text, CharacterStyle::new(instance, size));
        t.set(origin).unwrap().image
    }

    /// The alpha of the pixel whose top left corner is at (`x`, `y`): 0 outside the image.
    fn alpha(image: &Image, x: i32, y: i32) -> u8 {
        let (col, row) = (x - image.left, y - image.top);
        if col < 0 || row < 0 || col >= image.width as i32 || row >= image.height as i32 {
            return 0;
        }
        image.pixels[(row as usize * image.width as usize + col as usize) * 4 + 3]
    }

    /// The ink, in pixels' worth.
    fn ink(image: &Image) -> f64 {
        image
            .pixels
            .chunks(4)
            .map(|p| f64::from(p[3]) / 255.0)
            .sum()
    }

    /// The largest alpha in the image's top row.
    fn top_row(image: &Image) -> u8 {
        (0..image.width as i32)
            .map(|x| alpha(image, image.left + x, image.top))
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn the_image_is_the_box_of_the_ink_its_edges_partly_covered() {
        // Noto Sans's H, 100 px from the baseline at y 100: its top, the cap height, at y 28.6.
        // The image's top row is the pixel from 28 to 29, 0.4 covered.
        let image = drawn(&font("NotoSans-Regular.ttf"), "H", 100.0, (10.0, 100.0));
        assert_eq!((image.top, image.top + image.height as i32), (28, 100));
        assert_eq!(
            image.pixels.len(),
            (image.width * image.height * 4) as usize
        );
        assert!(top_row(&image).abs_diff(102) <= 3, "{}", top_row(&image));
        // Inside a stem, full; outside the box, nothing.
        assert_eq!(alpha(&image, image.left + 2, 60), 255);
        assert_eq!(alpha(&image, image.left - 1, 60), 0);
    }

    #[test]
    fn cff_and_cff2_outlines_are_drawn_at_their_cap_height() {
        // Source Sans (CFF): cap height 656, so the top edge at y 34.4, its row 0.6 covered.
        let image = drawn(&font("CffSans-Subset.otf"), "H", 100.0, (10.0, 100.0));
        assert_eq!((image.top, top_row(&image).abs_diff(153) <= 3), (34, true));
        // Source Serif (CFF2): cap height 670, a whole pixel: the top row is full.
        let image = drawn(&font("Cff2Serif-Variable.otf"), "H", 100.0, (10.0, 100.0));
        assert_eq!((image.top, top_row(&image)), (33, 255));
    }

    #[test]
    fn glyphs_are_placed_at_their_exact_position() {
        // Half a pixel to the right: the image starts a pixel later, with the same ink.
        let f = font("NotoSans-Regular.ttf");
        let a = drawn(&f, "l", 100.0, (10.0, 100.0));
        let b = drawn(&f, "l", 100.0, (10.5, 100.0));
        assert_eq!(b.left, a.left + 1);
        assert_ne!(a.pixels, b.pixels);
        assert!(
            (ink(&a) - ink(&b)).abs() < 0.5,
            "{} vs {}",
            ink(&a),
            ink(&b)
        );
        // Twice the size, four times the ink.
        let big = drawn(&f, "l", 200.0, (10.0, 200.0));
        let ratio = ink(&big) / ink(&a);
        assert!((ratio - 4.0).abs() < 0.01, "{ratio}");
    }

    #[test]
    fn a_line_is_drawn_glyph_after_glyph() {
        // "ll" is as wide as one l and an advance, with twice the ink.
        let f = font("NotoSans-Regular.ttf");
        let one = drawn(&f, "l", 100.0, (0.0, 100.0));
        let two = drawn(&f, "ll", 100.0, (0.0, 100.0));
        let glyphs = shape(
            &f.default_instance(),
            "l",
            &[] as &[(&str, u32)],
            Language::EnglishUsa,
        );
        let advance = glyphs.unwrap()[0].advance * 100.0;
        assert!((two.width as f32 - one.width as f32 - advance).abs() <= 1.0);
        assert!((ink(&two) - 2.0 * ink(&one)).abs() < 0.5);
        // Arabic and Japanese are drawn too.
        for (name, text) in [
            ("NotoSansArabic-Medium.ttf", "سلام"),
            ("NotoSansJP-Regular.ttf", "日本"),
        ] {
            assert!(
                ink(&drawn(&font(name), text, 50.0, (0.0, 50.0))) > 100.0,
                "{name}"
            );
        }
    }

    #[test]
    fn a_variable_font_is_drawn_at_its_location() {
        // Noto Sans's l at weight 900 has seven times the ink of its l at 100.
        let f = font("NotoSans-Variable.ttf");
        let l = |wght: f32| {
            ink(&drawn(
                f.instance(&[("wght", wght)]),
                "l",
                100.0,
                (0.0, 100.0),
            ))
        };
        assert!(l(900.0) > 7.0 * l(100.0), "{} vs {}", l(900.0), l(100.0));
    }

    #[test]
    fn text_without_ink_is_an_empty_image() {
        let image = drawn(&font("NotoSans-Regular.ttf"), "  ", 100.0, (5.0, 5.0));
        assert_eq!(image, Image::default());
    }

    #[test]
    fn text_too_large_or_too_far_is_refused() {
        // 20000 px type: an H over 64 megapixels.
        let t = Text::new(
            "H",
            CharacterStyle::new(&font("NotoSans-Regular.ttf"), 20000.0),
        );
        let e = t.set((0.0, 0.0)).unwrap_err().to_string();
        assert!(e.contains("64-megapixel"), "{e}");
        let t = Text::new(
            "H",
            CharacterStyle::new(&font("NotoSans-Regular.ttf"), 12.0),
        );
        let e = t.set((3e9, 0.0)).unwrap_err().to_string();
        assert!(e.contains("too far"), "{e}");
    }
}
