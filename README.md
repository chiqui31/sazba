# Sazba

Sazba (Czech for *typesetting*) is a Rust library for text rendering from OpenType/TrueType fonts
with Photoshop-compatible typography (baseline, kerning, etc.) and PSD export

## Status

Early development.

## When Photoshop updates a text layer

Sazba saves each type layer with the pixels it draws, and Photoshop shows those pixels until it
updates the layer: when the layer is edited, or when it runs Update All Text Layers as it opens
the file. Photoshop then sets the text again with its own engine and redraws the layer. Sazba
keeps the two as close as it can, but some layers may come out a little different:

- **Pixels.** Sazba draws glyphs with its own rasterizer and anti-aliasing, so the pixels along
  their edges differ slightly.
- **Line breaks in Paragraph Type and Area Type.** Sazba hyphenates US English with built-in
  patterns, and other languages only with the patterns registered for them, where Photoshop has
  its own dictionaries. Hyphenation choices, and lines weighed or squeezed a little
  differently, can break some paragraphs at other places.
- **Text cut short on a path.** When text is too long for its path, Photoshop may space the
  characters it keeps a little closer or wider, and keep one character more or fewer.
- **Upright characters in vertical type.** In a font without vertical metrics, Sazba gives each
  upright character a cell one em tall, where Photoshop spaces them further apart.

## License

Sazba is licensed under the MIT license.
