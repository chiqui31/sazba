"""The Python package: its classes, their checks, and documents written from them."""

import warnings
from importlib.metadata import version
from pathlib import Path as FilePath

import pytest
import sazba as sb

FONTS = FilePath(__file__).resolve().parents[2] / "tests" / "fonts"


@pytest.fixture(scope="module")
def noto() -> sb.Font:
    return sb.Font(FONTS / "NotoSans-Regular.ttf")


def white(width: int, height: int) -> sb.Image:
    return sb.Image(width, height, b"\xff" * (4 * width * height))


def test_the_version_is_the_installed_package_s():
    assert sb.__version__ == version("sazba")


def test_fonts_are_read_from_files_or_bytes(noto):
    assert noto.postscript_name == "NotoSans-Regular"
    assert noto.family == "Noto Sans" and noto.kind == "truetype"
    data = (FONTS / "NotoSans-Regular.ttf").read_bytes()
    from_bytes = sb.Font(data)
    assert from_bytes.postscript_name == noto.postscript_name and from_bytes.path is None
    assert from_bytes == from_bytes and from_bytes != noto
    assert sb.Font.faces(data) == ["NotoSans-Regular"]
    assert noto.has_glyph("A") and noto.missing("aあb") == [(1, "あ")]
    with pytest.raises(sb.FontError):
        sb.Font(b"not a font")
    with pytest.raises(FileNotFoundError):
        sb.Font(FONTS / "missing.ttf")


def test_a_variable_font_has_instances():
    font = sb.Font(FONTS / "NotoSans-Variable.ttf")
    assert [axis[0] for axis in font.axes] == ["wght", "wdth"]
    bold = font.instance(wght=700)
    assert dict(bold.values)["wght"] == 700 and bold.font == font
    assert dict(font.named_instance("Bold").values)["wght"] == 700
    assert "Bold" in font.named_instances


def test_settings_are_immutable_and_replaced(noto):
    style = sb.CharacterStyle(noto, 24)
    bigger = style.replace(size=30)
    assert style.size == 24 and bigger.size == 30 and bigger.font == noto
    with pytest.raises(AttributeError):
        style.size = 12
    text = sb.Text("Hamburg", style).then(" Kiel", bigger).in_box(200, 100)
    assert text.text == "Hamburg Kiel" and len(text.spans) == 2
    assert isinstance(text.frame, sb.Frame.Box) and text.frame.width == 200


def test_a_choice_that_does_not_exist_is_refused_at_once(noto):
    with pytest.raises(ValueError, match="small_caps"):
        sb.CharacterStyle(noto, 24, caps="smallcaps")
    with pytest.raises(ValueError, match="english_usa"):
        sb.CharacterStyle(noto, 24, language="english")
    with pytest.raises(ValueError):
        sb.ParagraphStyle(alignment="middle")
    with pytest.raises(TypeError):
        sb.CharacterStyle("NotoSans", 24)
    with pytest.raises(TypeError):
        sb.Layer("text")


def test_settings_out_of_range_are_refused_when_added(noto):
    document = sb.Document(sb.Canvas(100, 100))
    with pytest.raises(ValueError, match="type size"):
        document.add(sb.Layer(sb.Text("a", sb.CharacterStyle(noto, 5000))))
    with pytest.raises(TypeError, match="CharacterStyle.size"):
        document.add(sb.Layer(sb.Text("a", sb.CharacterStyle(noto, "big"))))
    with pytest.raises(ValueError):
        sb.Document(sb.Canvas(0, 100))
    assert document.names == []


def test_a_document_is_written_with_its_layers(noto, tmp_path):
    psd_tools = pytest.importorskip("psd_tools")
    document = sb.Document(sb.Canvas(400, 300, ppi=144, type_unit="points"))
    document.add(sb.Layer(white(400, 300), name="Paper", lock=sb.Lock(all=True)))
    style = sb.CharacterStyle(noto, 18, color=(200, 30, 30), tracking=20)
    centered = sb.ParagraphStyle(alignment="center")
    text = sb.Text("Hamburg Bremen Kiel", style).in_box(300, 200).paragraph(centered)
    document.add(sb.Layer(text, (40, 40), effects=[sb.DropShadow(), sb.Stroke(size=2)]))
    ring = sb.Text("Round the harbor", sb.CharacterStyle(noto, 12))
    ring = ring.on_path(sb.Path.ellipse(200, 120))
    document.add(sb.Layer(ring, (100, 150), opacity=0.5))
    area = sb.Text("Inside", sb.CharacterStyle(noto, 12)).in_shape(sb.Shape.ellipse(120, 80))
    document.add(sb.Layer(area, (10, 10), visible=False))
    assert document.names == ["Paper", "Hamburg Bremen Kiel", "Round the harbor", "Inside"]
    out = tmp_path / "out.psd"
    document.save(out)
    psd = psd_tools.PSDImage.open(out)
    assert [(layer.name, layer.kind) for layer in psd] == [
        ("Paper", "pixel"),
        ("Hamburg Bremen Kiel", "type"),
        ("Round the harbor", "type"),
        ("Inside", "type"),
    ]
    assert psd.size == (400, 300)
    minified = tmp_path / "small.psd"
    document.save_minified(minified)
    assert minified.stat().st_size < out.stat().st_size


def test_the_composite_is_the_layers_merged(noto):
    document = sb.Document(sb.Canvas(60, 40))
    document.add(sb.Layer(white(60, 40)))
    document.add(sb.Layer(sb.Text("H", sb.CharacterStyle(noto, 30)), (10, 30)))
    image = document.composite()
    assert image.size == (60, 40) and len(image.pixels) == 60 * 40 * 4
    assert min(image.pixels[0::4]) < 50 and image.pixels[:4] == b"\xff\xff\xff\xff"


@pytest.mark.filterwarnings("ignore::sazba.SazbaWarning")
def test_warnings_name_the_layer_and_what_happens(noto):
    document = sb.Document(sb.Canvas(100, 100))
    style = sb.CharacterStyle(noto, 20)
    document.add(sb.Layer(sb.Text("word " * 40, style).in_box(50, 30), name="Long"))
    document.add(sb.Layer(sb.Text("ab\x0ccd", style), name="Feed"))
    overflow, returns = document.warnings
    assert overflow.kind == "overflow" and overflow.layer == "Long" and str(overflow)
    assert returns.kind == "ambiguous_returns" and returns.characters == ((2, "\x0c"),)
    document.add(sb.Layer(sb.Text("é 日本", style), name="Kanji"))
    (missing,) = document.warnings[2:]
    assert missing.kind == "missing_glyphs" and missing.characters == ((2, "日"), (3, "本"))
    assert str(missing).endswith(": '日' U+65E5 at index 2, '本' U+672C at index 3")
    assert str(returns).endswith(": U+000C at index 2")


def test_adding_a_layer_issues_its_warnings(noto):
    document = sb.Document(sb.Canvas(100, 100))
    style = sb.CharacterStyle(noto, 20)
    with pytest.warns(sb.SazbaWarning) as issued:
        document.add(sb.Layer(sb.Text("日\x0c", style), name="Both"))
    assert [str(w.message) for w in issued] == [str(w) for w in document.warnings]
    assert len(issued) == 2 and all(w.filename == __file__ for w in issued)
    with warnings.catch_warnings():
        warnings.simplefilter("error", sb.SazbaWarning)
        document.add(sb.Layer(sb.Text("fine", style)))
        with pytest.raises(sb.SazbaWarning, match="U\\+672C at index 0"):
            document.add(sb.Layer(sb.Text("本", style), name="Kanji"))
    assert document.names == ["Both", "fine", "Kanji"] and len(document.warnings) == 3


def test_type_cannot_lock_its_pixels_unless_rasterized(noto):
    document = sb.Document(sb.Canvas(100, 100))
    text = sb.Text("a", sb.CharacterStyle(noto, 20))
    layer = sb.Layer(text, (10, 50), lock=sb.Lock(image_pixels=True))
    with pytest.raises(ValueError):
        document.add(layer)
    document.add_rasterized(layer)
    assert document.names == ["a"]


def test_styles_carry_every_setting(noto, tmp_path):
    style = sb.CharacterStyle(
        noto,
        20,
        leading=30,
        kerning=-20,
        caps="small_caps",
        underline=True,
        stylistic_sets=(1, 3),
        language="german_1996",
        diacritics=(10, -10),
    )
    paragraph = sb.ParagraphStyle(
        alignment="justify_left",
        hyphenation=sb.Hyphenation(words_longer_than=4),
        word_spacing=(0.7, 1.0, 1.5),
        direction="left_to_right",
    )
    text = sb.Text("Ein langer Satz mit Wörtern", style, paragraphs=[paragraph]).in_box(120, 200)
    warped = sb.Text("Bent", sb.CharacterStyle(noto, 20), warp=sb.Warp("arc", 40))
    columns = {"orientation": "vertical", "anti_alias": "crisp"}
    vertical = sb.Text("縦", sb.CharacterStyle(noto, 20), **columns)
    document = sb.Document(sb.Canvas(200, 200))
    for t in (text, warped, vertical):
        document.add(sb.Layer(t, (20, 40)))
    no_set = text.replace(spans=(sb.Span("a", style.replace(stylistic_sets=(21,))),))
    with pytest.raises(ValueError, match="stylistic_sets"):
        sb.Document(sb.Canvas(200, 200)).add(sb.Layer(no_set))
    document.save(tmp_path / "styles.psd")


def test_hyphenation_patterns_are_given_by_language(noto):
    patterns = sb.HyphenationPatterns.parse("UTF-8\n1ba\n")
    document = sb.Document(sb.Canvas(100, 100))
    document.set_hyphenation("german", patterns)
    with pytest.raises(ValueError):
        document.set_hyphenation("klingon", patterns)


def test_settings_copy_and_hash_as_values(noto):
    import copy
    import dataclasses

    font = sb.Font(FONTS / "NotoSans-Variable.ttf")
    style = sb.CharacterStyle(font.instance(wght=600), 20)
    text = sb.Text("Kiel", style).on_path(sb.Path.ellipse(50, 50))
    assert copy.deepcopy(text) == text and copy.deepcopy(text).spans[0].style.font is style.font
    assert dataclasses.asdict(style)["size"] == 20
    assert len({text, text.replace(), sb.Text("Kiel", style).on_path(sb.Path.ellipse(50, 50))}) == 1
    assert hash(sb.Image(1, 1, b"\0\0\0\0")) == hash(sb.Image(1, 1, b"\0\0\0\0"))


def test_colors_and_kerning_are_checked_at_once(noto):
    with pytest.raises(ValueError, match="CharacterStyle.color"):
        sb.CharacterStyle(noto, 20, color=(300, 0, 0))
    with pytest.raises(ValueError, match="Stroke.color"):
        sb.Stroke(color=(0, 0))
    with pytest.raises(TypeError, match="kerning"):
        sb.CharacterStyle(noto, 20, kerning=True)


def test_fonts_give_their_metrics(noto):
    metrics = noto.metrics()
    assert 0.5 < metrics.cap_height < metrics.d_height < metrics.ascent < 1.2
    assert metrics.source == "typo" and metrics.underline_center is not None
    bold = sb.Font(FONTS / "NotoSans-Variable.ttf").instance(wght=900)
    assert not bold.is_default and bold.metrics().cap_height > 0


def test_text_turns_and_takes_a_transform(noto):
    text = sb.Text("Kiel", sb.CharacterStyle(noto, 30))
    turned = text.rotated(90).rotated(-90)
    assert all(abs(a - b) < 1e-12 for a, b in zip(turned.transform, (1, 0, 0, 1), strict=False))
    assert text.rotated(90).transform[1] == pytest.approx(1.0)
    with pytest.raises(TypeError, match="Text.transform"):
        text.replace(transform=(1, 0, 0))
    document = sb.Document(sb.Canvas(100, 100))
    with pytest.raises(ValueError, match="transform"):
        document.add(sb.Layer(text.replace(transform=(1, 0, 0, 0)), (10, 50)))
    document.add(sb.Layer(text.rotated(45), (10, 50)))


def test_layer_pixels_pasted_into_an_empty_canvas_make_the_composite(noto):
    document = sb.Document(sb.Canvas(120, 80))
    text = sb.Text("Kiel", sb.CharacterStyle(noto, 30, color=(200, 40, 30))).rotated(-15)
    stroke = sb.Stroke(size=2, position="outside")
    document.add(sb.Layer(text, (-5, 50), opacity=0.7, effects=(stroke,)))
    drawn = document.layer_pixels(-1)
    assert drawn.left >= 0 and drawn.top >= 0 and repr(drawn).startswith("Image(")
    pasted = bytearray(120 * 80 * 4)
    row = drawn.width * 4
    for y in range(drawn.height):
        at = ((drawn.top + y) * 120 + drawn.left) * 4
        pasted[at : at + row] = drawn.pixels[y * row : (y + 1) * row]
    assert bytes(pasted) == document.composite().pixels
    with pytest.raises(IndexError):
        document.layer_pixels(1)


def test_no_break_keeps_words_on_one_line(noto):
    def pixels(no_break):
        style = sb.CharacterStyle(noto, 20)
        text = sb.Text("aaaa ", style).then("bbb ccc", style.replace(no_break=no_break))
        document = sb.Document(sb.Canvas(120, 80))
        document.add(sb.Layer(text.in_box(100, 80)))
        return document.composite().pixels

    assert pixels(True) != pixels(False)


def test_equal_paths_hash_alike():
    a, b = (sb.Path.polyline([(zero, 0), (10, 5)]) for zero in (0.0, -0.0))
    assert a == b and hash(a) == hash(b)


def test_layout_gives_the_lines_a_layer_sets(noto):
    document = sb.Document(sb.Canvas(400, 200))
    style = sb.CharacterStyle(noto, 20)
    text = sb.Text("Under the bridge\nInternationalization", style)
    layout = document.layout(text.in_box(130, 200))
    assert not layout.overflow and document.names == []
    assert [line.text for line in layout.lines][:2] == ["Under the ", "bridge"]
    assert any(line.hyphenated for line in layout.lines)
    assert "".join(line.text for line in layout.lines) == text.text.replace("\n", "")
    assert all(0 <= line.start < line.end <= 130 * 1.02 for line in layout.lines)
    steps = [b.baseline - a.baseline for a, b in zip(layout.lines, layout.lines[1:], strict=False)]
    assert steps == pytest.approx([24] * len(steps))
    assert document.layout(text.in_box(130, 30)).overflow


def test_layers_go_in_groups(noto, tmp_path):
    psd_tools = pytest.importorskip("psd_tools")
    document = sb.Document(sb.Canvas(200, 100))
    document.add(sb.Layer(white(200, 100), name="Page"))
    texts = document.add_group(sb.Group("Texts", opacity=0.5))
    notes = document.add_group(sb.Group(open=False, visible=False, group=texts))
    assert notes != texts and len({texts, notes, texts}) == 2
    style = sb.CharacterStyle(noto, 40)
    document.add(sb.Layer(sb.Text("Kiel", style), (20, 60), group=texts))
    document.add(sb.Layer(sb.Text("note", style), (20, 60), group=notes))
    assert document.names == ["Page", "Kiel", "note"]
    # The group's opacity fades its layer.
    assert max(document.layer_pixels(1).pixels[3::4]) == 128
    path = tmp_path / "groups.psd"
    document.save(path)
    page, group = psd_tools.PSDImage.open(path)
    assert (page.name, group.name, group.opacity) == ("Page", "Texts", 128)
    inner, kiel = group
    assert (inner.name, inner.visible, kiel.name) == ("Group 2", False, "Kiel")
    assert [layer.name for layer in inner] == ["note"]
    other = sb.Document(sb.Canvas(10, 10))
    with pytest.raises(ValueError, match="isn't one of this document"):
        other.add(sb.Layer(white(1, 1), group=texts))
    with pytest.raises(TypeError, match="Layer.group"):
        document.add(sb.Layer(white(1, 1), group="Texts"))
