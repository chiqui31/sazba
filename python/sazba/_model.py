"""The settings: styles, frames, warps, effects, locks, canvases, texts and layers.

Each class has the fields of the Rust type of the same name, with Photoshop's defaults. They are
immutable: `replace` gives a copy with some fields changed. A choice is a snake_case string
(`"center"`, `"vertical"`); colors are `(red, green, blue)`, 0 to 255 each. Lengths are in
pixels, except for type sizes, leadings, baseline shifts, indents and paragraph spacing, which
are in the canvas's type unit (see `Canvas.type_unit`).

Settings are checked against Photoshop's ranges when a layer holding them is added to a document;
a choice that doesn't exist is refused at once.
"""

from __future__ import annotations

import dataclasses
import math
from collections.abc import Sequence
from dataclasses import dataclass, field
from typing import Any, ClassVar, Literal, TypeVar, get_args

from ._core import LANGUAGES, Font, GroupId, Image, Instance, Path, Shape

Color = tuple[int, int, int]


def _choose(owner: object, name: str, choices: Sequence[str]) -> None:
    """Refuses attribute `name` of `owner` unless it is one of `choices`."""
    value = getattr(owner, name)
    if value not in choices:
        listed = ", ".join(repr(c) for c in choices)
        owner_name = type(owner).__qualname__
        raise ValueError(f"{owner_name}.{name} must be one of {listed}, not {value!r}")


def _color(owner: object, name: str) -> None:
    """Stores attribute `name` of `owner` as a tuple, refusing it unless it is a color."""
    _tuple(owner, name)
    value = getattr(owner, name)
    if len(value) != 3 or not all(isinstance(v, int) and 0 <= v <= 255 for v in value):
        raise ValueError(
            f"{type(owner).__qualname__}.{name} must be (red, green, blue), each an integer from "
            f"0 to 255, not {value!r}"
        )


def _tuple(owner: object, name: str) -> None:
    """Stores attribute `name` of `owner`, a sequence, as a tuple."""
    object.__setattr__(owner, name, tuple(getattr(owner, name)))


_Settings = TypeVar("_Settings", bound="_Replace")


class _Replace:
    """`replace`, for the settings."""

    def replace(self: _Settings, **changes: Any) -> _Settings:
        """A copy with `changes` made."""
        return dataclasses.replace(self, **changes)  # type: ignore[type-var]


Caps = Literal["normal", "small_caps", "all_caps"]
Position = Literal["normal", "superscript", "subscript"]
CharacterAlignment = Literal[
    "default",
    "roman_baseline",
    "em_box_top",
    "em_box_center",
    "em_box_bottom",
    "icf_top",
    "icf_bottom",
]
JapaneseForms = Literal[
    "default",
    "traditional",
    "expert",
    "jis78",
    "jis83",
    "half_width",
    "third_width",
    "quarter_width",
    "full_width",
    "proportional_width",
]
Digits = Literal["default", "left_to_right_arabic", "right_to_left_arabic", "hindi", "farsi"]


@dataclass(frozen=True)
class CharacterStyle(_Replace):
    """How a span of text is set: Photoshop's Character panel and its type options.

    `font` is a `Font` (its default instance) or an `Instance`. `size` is 0.01 to 1296 points;
    `leading` is 0.01 to 5000 points, or `None` for automatic leading. `kerning` is `"metrics"`,
    `"optical"` or a manual amount in 1/1000 em (-1000 to 10,000); `tracking` is in 1/1000 em (-1000
    to 10,000); both are multiplied by the horizontal scale, but manual kerning down a column by the
    vertical one. The scales are 1 as designed, 0 to 10; in a column, the horizontal one widens the
    characters across it and the vertical one stretches them down it, turned or upright.
    `baseline_shift` is -1296 to 1296 points, up when positive. `stylistic_sets` lists set numbers,
    1 for `ss01` to 20 for `ss20`. `no_break` keeps consecutive characters with it on one line; when
    no line fits them, they and the text after them are hidden, with an `"overflow"` warning.
    `tsume` is 0 to 1; `diacritics` moves Arabic marks right and away from the baseline, in 1/1000
    em, each -1000 to 1000.
    """

    font: Font | Instance
    size: float
    leading: float | None = None
    kerning: Literal["metrics", "optical"] | int = "metrics"
    tracking: int = 0
    vertical_scale: float = 1.0
    horizontal_scale: float = 1.0
    baseline_shift: float = 0.0
    color: Color = (0, 0, 0)
    language: str = "english_usa"
    no_break: bool = False
    faux_bold: bool = False
    faux_italic: bool = False
    caps: Caps = "normal"
    position: Position = "normal"
    underline: bool = False
    strikethrough: bool = False
    ordinals: bool = False
    fractions: bool = False
    oldstyle_figures: bool = False
    ligatures: bool = True
    contextual_alternates: bool = True
    discretionary_ligatures: bool = False
    swash: bool = False
    stylistic_alternates: bool = False
    titling_alternates: bool = False
    stylistic_sets: Sequence[int] = ()
    tsume: float = 0.0
    tate_chu_yoko: bool = False
    standard_vertical_roman: bool = True
    alignment: CharacterAlignment = "default"
    proportional_metrics: bool = False
    kana: bool = False
    japanese_forms: JapaneseForms = "default"
    diacritics: tuple[int, int] = (0, 0)
    digits: Digits = "default"

    def __post_init__(self) -> None:
        if not isinstance(self.font, (Font, Instance)):
            raise TypeError("CharacterStyle.font must be a Font or an Instance")
        if isinstance(self.kerning, bool) or not isinstance(self.kerning, (str, int)):
            raise TypeError("CharacterStyle.kerning must be 'metrics', 'optical' or an integer")
        if isinstance(self.kerning, str):
            _choose(self, "kerning", ("metrics", "optical"))
        _choose(self, "language", LANGUAGES)
        _choose(self, "caps", get_args(Caps))
        _choose(self, "position", get_args(Position))
        _choose(self, "alignment", get_args(CharacterAlignment))
        _choose(self, "japanese_forms", get_args(JapaneseForms))
        _choose(self, "digits", get_args(Digits))
        _color(self, "color")
        _tuple(self, "stylistic_sets")
        _tuple(self, "diacritics")


@dataclass(frozen=True)
class Hyphenation(_Replace):
    """How a paragraph's words are hyphenated in a box: Photoshop's Hyphenation dialog.

    Words with more letters than `words_longer_than` (2 to 25) are hyphenated, keeping
    `after_first` and `before_last` letters (1 to 15) on either side of the hyphen; at most
    `limit` lines in a row end with one (0 for no limit, to 25). `zone` is in points, 0 to 8640.
    """

    enabled: bool = True
    words_longer_than: int = 6
    after_first: int = 2
    before_last: int = 2
    limit: int = 8
    zone: float = 36.0
    capitalized: bool = True


Alignment = Literal[
    "left", "center", "right", "justify_left", "justify_center", "justify_right", "justify_all"
]


Composer = Literal["single_line", "every_line"]
Kinsoku = Literal["none", "hard", "soft"]
KinsokuOrder = Literal["push_in_first", "push_out_first", "push_out_only"]
Mojikumi = Literal[
    "none",
    "yakumono_hankaku",
    "yakumono_zenkaku",
    "gyomatsu_yakumono_hankaku",
    "gyomatsu_yakumono_zenkaku",
]
LeadingType = Literal["bottom_to_bottom", "top_to_top"]
Burasagari = Literal["none", "regular", "force"]
Direction = Literal["left_to_right", "right_to_left"]
KashidaWidth = Literal["none", "short", "medium", "long", "stylistic"]


@dataclass(frozen=True)
class ParagraphStyle(_Replace):
    """How a paragraph is set: Photoshop's Paragraph panel and its Justification dialog.

    The indents and the space before and after are -1296 to 1296 points. Each spacing is a
    minimum, a desired and a maximum value: word spacing 0 to 10 (1 is the font's space), letter
    spacing -1 to 5 (of the space), glyph scaling 0.5 to 2. `auto_leading` is 0 to 5 times the
    size.
    """

    alignment: Alignment = "left"
    start_indent: float = 0.0
    end_indent: float = 0.0
    first_line_indent: float = 0.0
    space_before: float = 0.0
    space_after: float = 0.0
    hyphenation: Hyphenation = field(default_factory=Hyphenation)
    composer: Composer = "every_line"
    roman_hanging: bool = False
    word_spacing: tuple[float, float, float] = (0.8, 1.0, 1.33)
    letter_spacing: tuple[float, float, float] = (0.0, 0.0, 0.0)
    glyph_scaling: tuple[float, float, float] = (1.0, 1.0, 1.0)
    auto_leading: float = 1.2
    kinsoku: Kinsoku = "none"
    kinsoku_order: KinsokuOrder = "push_in_first"
    mojikumi: Mojikumi = "none"
    leading_type: LeadingType = "bottom_to_bottom"
    burasagari: Burasagari = "none"
    direction: Direction = "left_to_right"
    kashida_width: KashidaWidth = "medium"

    def __post_init__(self) -> None:
        _choose(self, "alignment", get_args(Alignment))
        _choose(self, "composer", get_args(Composer))
        _choose(self, "kinsoku", get_args(Kinsoku))
        _choose(self, "kinsoku_order", get_args(KinsokuOrder))
        _choose(self, "mojikumi", get_args(Mojikumi))
        _choose(self, "leading_type", get_args(LeadingType))
        _choose(self, "burasagari", get_args(Burasagari))
        _choose(self, "direction", get_args(Direction))
        _choose(self, "kashida_width", get_args(KashidaWidth))
        for name in ("word_spacing", "letter_spacing", "glyph_scaling"):
            _tuple(self, name)


FirstBaselineMode = Literal["ascent", "cap_height", "leading", "x_height"]


@dataclass(frozen=True)
class FirstBaseline(_Replace):
    """Where a box's first baseline goes, below its top: what sets the distance (`mode`) or, when
    more than 0, the distance itself in pixels (`offset`).

    `mode` is a measure of the first line's characters, the largest of them, each at its size:

    * `"ascent"`: the top of `d`, `Metrics.d_height`, with half the stroke faux bold adds. Not
      `Metrics.ascent`, whose value is different in most fonts;
    * `"cap_height"`: `Metrics.cap_height`;
    * `"leading"`: the line's leading;
    * `"x_height"`: `Metrics.x_height`.

    In vertical type the first column's center goes that far inside the box's right edge, less half
    the largest cap height, or with `"leading"` half the largest size.
    """

    mode: FirstBaselineMode = "ascent"
    offset: float = 0.0

    def __post_init__(self) -> None:
        _choose(self, "mode", get_args(FirstBaselineMode))


class Frame:
    """What text is set in: a point, a box, a closed shape or a path (Photoshop's Point Type,
    Paragraph Type, Area Type and Type on a Path)."""

    @dataclass(frozen=True)
    class Point(_Replace):
        """A point: a new line at every return only."""

        kind: ClassVar[str] = "point"

    @dataclass(frozen=True)
    class Box(_Replace):
        """A box `width` by `height` pixels: lines also wrap where they would run past its
        sides."""

        kind: ClassVar[str] = "box"
        width: float
        height: float
        first_baseline: FirstBaseline = field(default_factory=FirstBaseline)

    @dataclass(frozen=True)
    class Shape(_Replace):
        """A closed shape: a box whose lines are as long as the shape is wide there."""

        kind: ClassVar[str] = "shape"
        shape: Shape
        first_baseline: FirstBaseline = field(default_factory=FirstBaseline)

    @dataclass(frozen=True)
    class Path(_Replace):
        """A path: one line along it. `start` and `end` are the markers, in pixels along the
        path from its first point (`end` `None` for its end, or once round a closed path);
        `flip` runs the text the other way, on the path's other side."""

        kind: ClassVar[str] = "path"
        path: Path
        start: float = 0.0
        end: float | None = None
        flip: bool = False


WarpStyle = Literal[
    "arc",
    "arc_lower",
    "arc_upper",
    "arch",
    "bulge",
    "shell_lower",
    "shell_upper",
    "flag",
    "wave",
    "fish",
    "rise",
    "fisheye",
    "inflate",
    "squeeze",
    "twist",
]


Orientation = Literal["horizontal", "vertical"]


@dataclass(frozen=True)
class Warp(_Replace):
    """How type is warped: Photoshop's Warp Text dialog. `bend` and the distortions are
    percentages, -100 to 100; `orientation` says whether the style runs across the text box or
    down it."""

    style: WarpStyle
    bend: float
    horizontal_distortion: float = 0.0
    vertical_distortion: float = 0.0
    orientation: Orientation = "horizontal"

    def __post_init__(self) -> None:
        _choose(self, "style", get_args(WarpStyle))
        _choose(self, "orientation", get_args(Orientation))


@dataclass(frozen=True)
class Span(_Replace):
    """`text` in `style`."""

    text: str
    style: CharacterStyle


AntiAlias = Literal["none", "sharp", "crisp", "strong", "smooth"]


@dataclass(frozen=True, init=False)
class Text(_Replace):
    """Text: spans, each in its style, and the paragraphs' styles (one per paragraph, the last
    repeated; none for the default), how it is anti-aliased, its orientation, its frame, its
    warp and its transform.

    `transform` is `(xx, xy, yx, yy)`, as Photoshop's Free Transform makes it: the point `(x, y)`
    of the text, from the layer's position, is drawn at `(xx*x + yx*y, xy*x + yy*y)` from it. The
    text is set as without it, then drawn through it, after any warp. Each value is at most 100
    either way, and the determinant `xx*yy - xy*yx` at least 0.0001 either way.

    `Text(text, style)` is `text` in `style`, from a point; `then`, `in_box`, `in_shape`,
    `on_path`, `paragraph` and `rotated` give copies with more spans, a frame, a paragraph style
    or a turn.
    """

    spans: tuple[Span, ...]
    paragraphs: tuple[ParagraphStyle, ...]
    anti_alias: AntiAlias
    orientation: Orientation
    frame: Frame.Point | Frame.Box | Frame.Shape | Frame.Path
    warp: Warp | None
    transform: tuple[float, float, float, float]

    def __init__(
        self,
        text: str | Sequence[Span],
        style: CharacterStyle | None = None,
        *,
        paragraphs: Sequence[ParagraphStyle] = (),
        anti_alias: AntiAlias = "smooth",
        orientation: Orientation = "horizontal",
        frame: Frame.Point | Frame.Box | Frame.Shape | Frame.Path | None = None,
        warp: Warp | None = None,
        transform: tuple[float, float, float, float] = (1.0, 0.0, 0.0, 1.0),
    ) -> None:
        if isinstance(text, str):
            if style is None:
                raise TypeError("Text needs a style for its text")
            spans: tuple[Span, ...] = (Span(text, style),)
        else:
            if style is not None:
                raise TypeError("Text takes a style only with a string")
            spans = tuple(text)
        if not spans:
            raise ValueError("Text needs at least one span")

        def set_(name: str, value: object) -> None:
            object.__setattr__(self, name, value)

        set_("spans", spans)
        set_("paragraphs", tuple(paragraphs))
        set_("anti_alias", anti_alias)
        set_("orientation", orientation)
        set_("frame", Frame.Point() if frame is None else frame)
        set_("warp", warp)
        values = tuple(transform)
        if len(values) != 4 or not all(
            isinstance(v, (int, float)) and not isinstance(v, bool) for v in values
        ):
            raise TypeError(f"Text.transform must be 4 numbers, not {values!r}")
        set_("transform", tuple(float(v) for v in values))
        _choose(self, "anti_alias", get_args(AntiAlias))
        _choose(self, "orientation", get_args(Orientation))

    def replace(self, **changes: Any) -> Text:
        """A copy with `changes` made."""
        fields = {f.name: getattr(self, f.name) for f in dataclasses.fields(self)}
        fields.update(changes)
        return Text(fields.pop("spans"), **fields)

    @property
    def text(self) -> str:
        """The text of every span, in order."""
        return "".join(span.text for span in self.spans)

    def then(self, text: str, style: CharacterStyle) -> Text:
        """A copy with `text` in `style` added at the end."""
        return self.replace(spans=self.spans + (Span(text, style),))

    def in_box(self, width: float, height: float) -> Text:
        """A copy in a box `width` by `height` pixels (Paragraph Type)."""
        return self.replace(frame=Frame.Box(width, height))

    def in_shape(self, shape: Shape) -> Text:
        """A copy in `shape` (Area Type)."""
        return self.replace(frame=Frame.Shape(shape))

    def on_path(self, path: Path) -> Text:
        """A copy along `path` (Type on a Path), from its first point to its end or once round
        it."""
        return self.replace(frame=Frame.Path(path))

    def paragraph(self, style: ParagraphStyle) -> Text:
        """A copy with every paragraph in `style`."""
        return self.replace(paragraphs=(style,))

    def rotated(self, degrees: float) -> Text:
        """A copy turned `degrees` clockwise about where the layer is placed, after its
        transform."""
        sin, cos = math.sin(math.radians(degrees)), math.cos(math.radians(degrees))
        xx, xy, yx, yy = self.transform
        turned = (
            cos * xx - sin * xy,
            sin * xx + cos * xy,
            cos * yx - sin * yy,
            sin * yx + cos * yy,
        )
        return self.replace(transform=turned)


BlendMode = Literal["normal", "multiply", "screen", "overlay"]


@dataclass(frozen=True)
class ContourPoint(_Replace):
    """A point of a contour: an input coverage and the output it becomes, each 0 to 1;
    `corner` bends the curve sharply here."""

    input: float
    output: float
    corner: bool = False


@dataclass(frozen=True)
class Contour(_Replace):
    """A contour through 2 to 16 points, named `name` in the Contour picker. An effect's
    `contour` of `None` is linear."""

    name: str
    points: Sequence[ContourPoint]

    def __post_init__(self) -> None:
        _tuple(self, "points")


class Effect(_Replace):
    """A layer effect: a `DropShadow`, an `OuterGlow` or a `Stroke`."""

    kind: ClassVar[str]


@dataclass(frozen=True)
class DropShadow(Effect):
    """A drop shadow, with Photoshop's defaults: black, Multiply at 35 %, lit by the global
    light, 3 pixels away and 7 pixels wide."""

    kind: ClassVar[str] = "drop_shadow"
    enabled: bool = True
    blend: BlendMode = "multiply"
    color: Color = (0, 0, 0)
    opacity: float = 0.35
    angle: float = 90.0
    use_global_light: bool = True
    distance: float = 3.0
    spread: float = 0.0
    size: float = 7.0
    contour: Contour | None = None
    anti_alias: bool = False
    noise: float = 0.0
    knocks_out: bool = True

    def __post_init__(self) -> None:
        _choose(self, "blend", get_args(BlendMode))
        _color(self, "color")


GlowTechnique = Literal["softer", "precise"]


@dataclass(frozen=True)
class OuterGlow(Effect):
    """An outer glow, with Photoshop's defaults: white, Screen at 35 %, Softer, 7 pixels
    wide."""

    kind: ClassVar[str] = "outer_glow"
    enabled: bool = True
    blend: BlendMode = "screen"
    color: Color = (255, 255, 255)
    opacity: float = 0.35
    technique: GlowTechnique = "softer"
    spread: float = 0.0
    size: float = 7.0
    contour: Contour | None = None
    anti_alias: bool = False
    range: float = 0.5
    noise: float = 0.0

    def __post_init__(self) -> None:
        _choose(self, "blend", get_args(BlendMode))
        _choose(self, "technique", get_args(GlowTechnique))
        _color(self, "color")


StrokePosition = Literal["outside", "inside", "center"]


@dataclass(frozen=True)
class Stroke(Effect):
    """A stroke, with Photoshop's defaults: black, Normal at 100 %, 1 pixel inside."""

    kind: ClassVar[str] = "stroke"
    enabled: bool = True
    blend: BlendMode = "normal"
    color: Color = (0, 0, 0)
    opacity: float = 1.0
    size: float = 1.0
    position: StrokePosition = "inside"

    def __post_init__(self) -> None:
        _choose(self, "blend", get_args(BlendMode))
        _choose(self, "position", get_args(StrokePosition))
        _color(self, "color")


@dataclass(frozen=True)
class Lock(_Replace):
    """Which of a layer's lock buttons are on in the Layers panel. Type kept as text can't lock
    its transparent or image pixels, and a group can lock only `artboards` and `all`."""

    transparent_pixels: bool = False
    image_pixels: bool = False
    position: bool = False
    artboards: bool = False
    all: bool = False


@dataclass(frozen=True)
class Group(_Replace):
    """A layer group (a folder in the Layers panel): its name, opacity (0 to 1), visibility,
    whether it is `open`, showing its layers in the panel, and its locks. Its opacity fades its
    layers together.

    `Document.add_group` adds it, empty, and returns the `GroupId` that a layer, or another
    group, takes as its `group` to be in it. Without a name, it is named "Group" and its number. A
    group can lock only `artboards` and `all`, as in Photoshop.
    """

    name: str | None = None
    opacity: float = 1.0
    visible: bool = True
    open: bool = True
    lock: Lock = field(default_factory=Lock)
    group: GroupId | None = None


@dataclass(frozen=True)
class GlobalLight(_Replace):
    """The document's light, which effects using the global light take their angle from;
    `altitude` is 0 to 90 degrees."""

    angle: float = 120.0
    altitude: float = 30.0


TypeUnit = Literal["pixels", "points"]


@dataclass(frozen=True)
class Canvas(_Replace):
    """A document's size in pixels (1 to 30,000 a side), resolution in pixels per inch, type
    unit (`"pixels"` or `"points"`, converted at the resolution) and global light."""

    width: int
    height: int
    ppi: float = 72.0
    type_unit: TypeUnit = "pixels"
    global_light: GlobalLight = field(default_factory=GlobalLight)

    def __post_init__(self) -> None:
        _choose(self, "type_unit", get_args(TypeUnit))


@dataclass(frozen=True)
class Layer(_Replace):
    """A layer: its content (an `Image` or a `Text`), where it sits, its name, opacity (0 to 1),
    visibility, locks, effects and the `group` it is in (see `Document.add_group`).

    `position` is in pixels from the canvas's top left corner: an image's top left corner, in
    whole pixels, or text's point, or the top left corner of its box or of its shape's or path's
    bounds. Without a name, a type layer is named by its text, and a raster layer "Layer" and its
    number. An image is kept without the fully transparent rows and columns around it.
    """

    content: Image | Text
    position: tuple[float, float] = (0.0, 0.0)
    name: str | None = None
    opacity: float = 1.0
    visible: bool = True
    lock: Lock = field(default_factory=Lock)
    effects: Sequence[Effect] = ()
    group: GroupId | None = None

    def __post_init__(self) -> None:
        if not isinstance(self.content, (Image, Text)):
            raise TypeError("Layer.content must be an Image or a Text")
        _tuple(self, "position")
        _tuple(self, "effects")

    @staticmethod
    def image(image: Image, position: tuple[float, float] = (0.0, 0.0), **settings: Any) -> Layer:
        """A raster layer of `image` at `position`."""
        return Layer(image, position, **settings)

    @staticmethod
    def text(text: Text, position: tuple[float, float] = (0.0, 0.0), **settings: Any) -> Layer:
        """A type layer of `text` at `position`."""
        return Layer(text, position, **settings)


@dataclass(frozen=True)
class LayoutLine:
    """A line of a `Layout`, placed in pixels from the layer's position, before the text's warp and
    transform; on a path, as from a point, before it is bent.

    `text` holds its characters, with the spaces it ends on, without the return that ends it or
    the hyphen it was broken with, which `hyphenated` tells. Its text goes from `start` to `end`,
    left to right or down the column, by its characters' advances, without the spaces it ends on.
    `baseline` is how far its baseline is below the position or, in vertical type, how far the
    column's center is right of it.
    """

    text: str
    hyphenated: bool
    start: float
    end: float
    baseline: float


@dataclass(frozen=True)
class Layout:
    """A text's lines as a layer holding it sets them (see `Document.layout`): the `lines` shown,
    in the order of the text (columns, in vertical type), and whether text is hidden for not
    fitting in its frame (`overflow`)."""

    lines: tuple[LayoutLine, ...]
    overflow: bool

    def __post_init__(self) -> None:
        _tuple(self, "lines")


@dataclass(frozen=True)
class Metrics:
    """The vertical metrics of a font instance, in em: multiply by the type size in pixels.
    Distances below the baseline (`descent`, `underline_position`, the bottoms) are positive.

    `ascent`, `descent` and `line_gap` come from `source`: `"typo"` (OS/2), `"hhea"` or
    `"bounding_box"`. A box's first baseline goes by `d_height`, not `ascent` (see
    `FirstBaseline`). The heights are the tops of `X`, `x` and `d`; `em_box_top` is the top of
    one em centered on half the cap height the font declares. The underline's position is its
    center, placed against `underline_bbox_bottom` (see `underline_center`).
    """

    ascent: float
    descent: float
    line_gap: float
    source: str
    cap_height: float
    x_height: float
    d_height: float
    em_box_top: float
    underline_position: float
    underline_thickness: float
    bbox_bottom: float
    underline_bbox_bottom: float

    @property
    def underline_center(self) -> float | None:
        """The underline's center, below the baseline: halfway between its position and the
        bottom it is placed against. `None` when the position is below that bottom: no underline
        is drawn."""
        floor = self.underline_bbox_bottom
        if self.underline_position <= floor + 1e-4:
            return (self.underline_position + floor) / 2
        return None

    @property
    def strikethrough_center(self) -> float:
        """The strikethrough's center, above the baseline: half the x-height."""
        return self.x_height / 2


@dataclass(frozen=True)
class Warning:
    """Something in a layer that the PSD doesn't keep as given; the file is still written.

    `kind` is one of:

    * `"faux_style_in_variable_font"`: faux bold or italic in a variable font, which Photoshop
      doesn't apply;
    * `"ambiguous_returns"`: characters that don't say whether they end a paragraph or a line,
      written as paragraph ends;
    * `"missing_glyphs"`: characters their font has no glyph for, drawn as its missing-glyph box;
    * `"zero_width"`: Latin letters or digits their font gives no width;
    * `"zero_vertical_advance"`: upright characters in a column that their font gives no vertical
      advance, which Photoshop stacks once the text is edited;
    * `"unhyphenated"`: words in `language` that weren't hyphenated for lack of patterns;
    * `"overflow"`: text hidden for not fitting in its frame.

    `characters` lists the characters concerned, each with its index in the layer's text;
    `message` says what happens.
    """

    kind: str
    layer: str
    message: str
    characters: tuple[tuple[int, str], ...] = ()
    language: str | None = None

    def __post_init__(self) -> None:
        _tuple(self, "characters")

    def __str__(self) -> str:
        return self.message
