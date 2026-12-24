# Sazba

Sazba (Czech for *typesetting*) is a Python package that sets text with Photoshop's typography and
writes layered PSD files whose text stays editable in Photoshop. It doesn't need Photoshop, and is
written in Rust.

```
pip install sazba
```

```python
import sazba as sb

font = sb.Font("Garamond.ttf")  # any TrueType or OpenType font file
text = sb.Text("Hello", sb.CharacterStyle(font, 48)).in_box(300, 200)

document = sb.Document(sb.Canvas(800, 600))
document.add(sb.Layer(text, (40, 80), effects=[sb.DropShadow()]))
document.save("hello.psd")
```

See [examples](https://github.com/chiqui31/sazba/tree/main/examples) for more.

## Features

- Point Type, Paragraph Type, Area Type and Type on a Path, horizontal or vertical, with Warp Text
- Kerning, tracking, OpenType features, variable fonts, justification and hyphenation
- Latin, Arabic, Hebrew, Chinese, Japanese, Korean, Thai and other scripts
- Layer groups, drop shadows, outer glows and strokes
- PSD files, or pixels to use in other programs

## Good to know

- Sazba needs Python 3.10 or later and has no dependencies. There are wheels for Windows (x86-64),
  macOS and Linux with glibc (x86-64 and ARM); elsewhere, pip builds it from source, which takes
  [Rust](https://rustup.rs) 1.85 or later.
- It is in beta: the API may still change before version 1.0.
- When a text layer is edited, or when Photoshop updates it as it opens the file, Photoshop sets
  the text again with its own engine. The result is close, but edge pixels differ slightly, and
  some line breaks or character positions may change.

## License

Sazba is licensed under the MIT license.<br>
Photoshop is a trademark of Adobe; Sazba isn't affiliated with Adobe or endorsed by it.
