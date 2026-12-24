# Examples

Each script writes a PSD file next to it, with its text kept as editable type layers:

| Script | What it shows |
|---|---|
| [point_type.py](point_type.py) | Point Type: kerning, tracking, OpenType features, several styles in one text, warps, rotation, effects |
| [paragraph_type.py](paragraph_type.py) | Paragraph Type: alignment, justification, hyphenation, indents, Japanese columns, Arabic |
| [area_type.py](area_type.py) | Area Type: text in an ellipse, a polygon and a curved shape, and the largest size that fits |
| [path_type.py](path_type.py) | Type on a Path: along a curve, round a circle, flipped, between markers |

Install the package, then run one:

```
pip install sazba
python examples/point_type.py
```

They use the fonts in `tests/fonts`. To edit the text in Photoshop, install those fonts first, or
change the paths to fonts you have.

The classes' docstrings give the settings and their ranges. Settings are immutable:
`style.replace(size=60)` gives a changed copy.

## Fitting text

`document.layout(text)` gives a text's lines, and whether some of it doesn't fit, without adding a
layer. A script can use it to try sizes and shapes until a text fits:

```python
size = 48
while document.layout(text).overflow and size > 8:
    size -= 1
    text = sb.Text("Hello", sb.CharacterStyle(font, size)).in_box(300, 200)
```

## Groups

Layers go in groups, which may hold other groups:

```python
texts = document.add_group(sb.Group("Texts"))
document.add(sb.Layer(text, (40, 300), group=texts))
```

## Pixels

`document.composite()` gives the whole picture, and `document.layer_pixels(i)` layer `i` as the
composite draws it, with its effects and opacity, and its place on the canvas. Pixels are RGBA,
8 bits each. With [Pillow](https://python-pillow.org):

```python
from PIL import Image

picture = document.composite()
Image.frombytes("RGBA", picture.size, picture.pixels).save("picture.png")

drawn = document.layer_pixels(0)
layer = Image.frombytes("RGBA", drawn.size, drawn.pixels)
canvas = Image.new("RGBA", picture.size)
canvas.paste(layer, (drawn.left, drawn.top))
```

## Warnings

Adding a layer issues Python warnings of the `SazbaWarning` category. `document.warnings` lists the
same ones, for a script that handles them itself and silences Python's:

```python
import warnings

warnings.simplefilter("ignore", sb.SazbaWarning)
for warning in document.warnings:
    print(warning.kind, warning.layer, warning)
```
