# Sazba

Sazba (Czech for *typesetting*) sets text with Photoshop's typography, renders it, and writes
layered PSD files whose text stays editable in Photoshop. It is a Rust library with a Python
package, and doesn't need Photoshop.

- **Text**: Point Type, Paragraph Type, Area Type and Type on a Path, horizontal or vertical, with
  Warp Text, rotation and other transforms.
- **Characters**: metrics, optical and manual kerning, tracking, scales, baseline shift, OpenType
  features, variable fonts, faux bold and italic, underline and strikethrough.
- **Paragraphs**: alignment, justification, indents, hyphenation, Single-line and Every-line
  Composer.
- **Scripts**: Latin, Arabic and Hebrew, Chinese, Japanese and Korean, Thai and others, with
  kinsoku, mojikumi, Tate-Chu-Yoko and kashidas.
- **Documents**: type and raster layers in groups, with opacity, locks, drop shadows, outer glows
  and strokes, saved as PSD or composited to pixels.

It is in beta: the API may still change before version 1.0. The
[changelog](https://github.com/chiqui31/sazba/blob/main/CHANGELOG.md) lists what changes.

## Installation

```
pip install sazba
```

The package needs Python 3.10 or later and has no dependencies. There are wheels for Windows
(x86-64), macOS and Linux with glibc (x86-64 and ARM); elsewhere, pip builds it from source, which
takes [Rust](https://rustup.rs) 1.85 or later.

## Python

Choices are snake_case strings, colors `(red, green, blue)` tuples, and settings immutable
(`replace` gives a changed copy):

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

Adding a layer warns, with a `SazbaWarning`, about what may need a look, such as characters the
font has no glyph for or text that doesn't fit in its box. `document.warnings` lists the same
warnings, for a script that handles them itself and silences Python's:

```python
import warnings

warnings.simplefilter("ignore", sb.SazbaWarning)
for warning in document.warnings:
    print(warning.kind, warning.layer, warning)
```

Layers go in groups, which may hold other groups:

```python
texts = document.add_group(sb.Group("Texts"))
document.add(sb.Layer(text, (40, 300), group=texts))
```

The scripts in [examples](https://github.com/chiqui31/sazba/tree/main/examples) show each kind of
text. The classes' docstrings give the settings and their ranges.

## Rust

The Python classes mirror the crate's types. To use it, add it from its repository:

```
cargo add sazba --git https://github.com/chiqui31/sazba
```

`cargo doc --open` shows its documentation, which starts with an example.

## Development

The library is in `src`, the Python package in `python`. To build and install the package in a
virtual environment, and run every test:

```
pip install maturin
maturin develop --release --extras test,lint
cargo test
pytest python/tests
```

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

Sazba is licensed under the MIT license. Its Python wheels include the licenses of the libraries
and data they hold.

Photoshop is a trademark of Adobe. Sazba isn't affiliated with Adobe or endorsed by it.
