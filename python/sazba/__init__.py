"""Sazba: Photoshop-compatible text layout and rendering, with layered PSD export.

Fonts, paths, shapes, hyphenation patterns, images and documents are held in Rust; the settings
are plain Python classes (see their docstrings), read when a layer is added to a document.

    import sazba as sb

    font = sb.Font("Garamond.ttf")
    text = sb.Text("Hello", sb.CharacterStyle(font, 48)).in_box(300, 200)
    document = sb.Document(sb.Canvas(800, 600))
    document.add(sb.Layer(text, (40, 80), name="Title"))
    document.save("hello.psd")
"""

from ._core import (
    LANGUAGES,
    Document,
    Font,
    FontError,
    GroupId,
    HyphenationPatterns,
    Image,
    Instance,
    Path,
    SazbaWarning,
    Shape,
    __version__,
)
from ._model import (
    Canvas,
    CharacterStyle,
    Contour,
    ContourPoint,
    DropShadow,
    Effect,
    FirstBaseline,
    Frame,
    GlobalLight,
    Group,
    Hyphenation,
    Layer,
    Layout,
    LayoutLine,
    Lock,
    Metrics,
    OuterGlow,
    ParagraphStyle,
    Span,
    Stroke,
    Text,
    Warp,
)

__all__ = [
    "LANGUAGES",
    "Canvas",
    "CharacterStyle",
    "Contour",
    "ContourPoint",
    "Document",
    "DropShadow",
    "Effect",
    "FirstBaseline",
    "Font",
    "FontError",
    "Frame",
    "GlobalLight",
    "Group",
    "GroupId",
    "Hyphenation",
    "HyphenationPatterns",
    "Image",
    "Instance",
    "Layer",
    "Layout",
    "LayoutLine",
    "Lock",
    "Metrics",
    "OuterGlow",
    "ParagraphStyle",
    "Path",
    "SazbaWarning",
    "Shape",
    "Span",
    "Stroke",
    "Text",
    "Warp",
    "__version__",
]
