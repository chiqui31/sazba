# Sazba

Sazba (Czech for *typesetting*) is a Rust library for text rendering from OpenType/TrueType fonts
with Photoshop-compatible typography (baseline, kerning, etc.) and PSD export

## Status

Early development.

## Python

The `sazba` Python package wraps the library, with the same classes and fields. Choices are
snake_case strings, colors `(red, green, blue)` tuples, and settings immutable (`replace` gives
a changed copy):

```python
import sazba as sb

font = sb.Font("Garamond.ttf")
style = sb.CharacterStyle(font, 48, color=(40, 40, 40), tracking=20)
text = sb.Text("Hello", style).in_box(300, 200).paragraph(sb.ParagraphStyle(alignment="center"))
document = sb.Document(sb.Canvas(800, 600))
document.add(sb.Layer(text, (40, 80), name="Title", effects=[sb.DropShadow()]))
document.save("hello.psd")
```

`document.layer_pixels(i)` gives layer `i`'s pixels as the composite draws them, with its effects
and opacity, and their place on the canvas. Copied into an empty image, they make the composite
of a document holding that layer alone:

```python
import numpy as np

drawn = document.layer_pixels(0)
canvas = np.zeros((600, 800, 4), np.uint8)
canvas[drawn.top:drawn.top + drawn.height, drawn.left:drawn.left + drawn.width] = (
    np.frombuffer(drawn.pixels, np.uint8).reshape(drawn.height, drawn.width, 4)
)
```

`document.layout(text)` gives a text's lines without adding a layer: each line's characters, where
it starts and ends, its baseline, and whether some of the text doesn't fit. A script can use it to
try sizes and shapes until a text fits.

Layers go in groups, which may hold other groups:

```python
texts = document.add_group(sb.Group("Texts"))
document.add(sb.Layer(text, (40, 300), group=texts))
```

To build it from this repository, install [maturin](https://www.maturin.rs) and run
`maturin develop --release` in a virtual environment.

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
