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
