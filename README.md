# Sazba

Sazba (Czech for *typesetting*) is a Rust library for text rendering from OpenType/TrueType fonts
with Photoshop-compatible typography (baseline, kerning, etc.) and PSD export

## Status

Early development.

## What can change when Photoshop updates a text layer

A PSD that Sazba saves holds each type layer's text and styles, and its pixels as Sazba draws
them. Photoshop keeps those pixels until the layer is updated (edited, or refreshed when a font
or version changes), then draws the text again with its own engine. These are the differences
that can then appear:

- **Pixels.** Sazba has its own rasterizer and its own take on each anti-aliasing setting. Glyphs
  keep their shapes and places, but the pixels along their edges are not exactly Photoshop's.
- **Hyphenation.** Sazba hyphenates with US English patterns built in and the patterns registered
  for other languages. Photoshop uses its own dictionaries, so a word may break at another point,
  or not at all, and the lines after it can change.
- **Upright characters in vertical type.** In a font without vertical metrics, Sazba gives each
  upright character a cell one em tall. Photoshop gives it the font's ascent plus descent, which
  spreads the characters of a column further apart. Sazba keeps one em on purpose.
- **Ragged lines squeezed to fit.** Photoshop's every-line composer lets a line of a ragged
  paragraph run a little past its box. Sazba follows the rule measured in Photoshop:
  - the line's word spaces shrink by up to 4 % of the font's space for each gap between two
    glyphs of a word (a ligature is one glyph), counted in quarters of that budget, as many as
    stay within 2 % of the line's length;
  - a line further over sets the whole paragraph at 98 %, glyphs and spaces;
  - a paragraph of a single line shrinks its spaces and is never set at 98 %.

  Known differences: a line whose words are each one glyph has nothing to shrink in Sazba,
  while Photoshop still shrinks it by a fraction of a pixel; some paragraphs that break are
  drawn 1 % wider in Photoshop; and where two ways of breaking a paragraph cost about the
  same, the two composers may choose differently.

## License

Sazba is licensed under the MIT license.
