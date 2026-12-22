"""Point Type: single lines placed at a point, and what a character style can set."""

from pathlib import Path

import sazba as sb

HERE = Path(__file__).resolve().parent
FONTS = HERE.parent / "tests" / "fonts"

INK = (35, 40, 60)
RED = (205, 60, 45)

regular = sb.Font(FONTS / "NotoSans-Regular.ttf")
variable = sb.Font(FONTS / "NotoSans-Variable.ttf")
black = variable.instance(wght=900)

document = sb.Document(sb.Canvas(1000, 1000))
paper = sb.Image(1000, 1000, bytes((250, 246, 236, 255)) * (1000 * 1000))
document.add(sb.Layer(paper, name="Paper"))

# A title in the heaviest weight of a variable font, with effects.
title = sb.Text("Point Type", sb.CharacterStyle(black, 120, color=RED, tracking=-10))
effects = [sb.Stroke(size=5, color=(255, 255, 255), position="outside"), sb.DropShadow(size=12)]
document.add(sb.Layer(title, (60, 150), effects=effects))

# The point is where the first baseline starts, so lines that share an x line up on the left.
style = sb.CharacterStyle(regular, 40, color=INK)
document.add(sb.Layer(sb.Text("AVATAR To: kerning from the font", style), (60, 240)))
optical = style.replace(kerning="optical")
document.add(sb.Layer(sb.Text("AVATAR To: optical kerning", optical), (60, 300)))
spaced = style.replace(caps="all_caps", tracking=200)
document.add(sb.Layer(sb.Text("All caps, spaced", spaced), (60, 360)))

# One text in several styles: each span has its own.
features = (
    sb.Text("Small Caps", style.replace(caps="small_caps"))
    .then(", ", style)
    .then("1/2", style.replace(fractions=True))
    .then(", H", style)
    .then("2", style.replace(position="subscript"))
    .then("O, 1", style)
    .then("st", style.replace(position="superscript"))
    .then(", ", style)
    .then("underlined", style.replace(underline=True, color=RED))
    .then(", ", style)
    .then("struck", style.replace(strikethrough=True))
)
document.add(sb.Layer(features, (60, 440)))

# Lines of one text, centered on the point.
centered = sb.ParagraphStyle(alignment="center")
lines = sb.Text("Three lines\ncentered on\ntheir point", style.replace(leading=46))
document.add(sb.Layer(lines.paragraph(centered), (220, 540)))

# Turned about the point.
document.add(sb.Layer(sb.Text("Rotated", style.replace(size=64)).rotated(-20), (420, 640)))

# Vertical type: the point is the top of the column's center.
japanese = sb.Font(FONTS / "NotoSansJP-Regular.ttf")
column_style = sb.CharacterStyle(japanese, 48, color=INK, language="japanese")
column = sb.Text("吾輩は「猫」", column_style, orientation="vertical")
document.add(sb.Layer(column, (900, 520)))

# Warp Text.
warped = sb.CharacterStyle(black, 80, color=RED)
for text, warp, position in [
    ("Arc", sb.Warp("arc", 60), (80, 890)),
    ("Flag", sb.Warp("flag", 60), (330, 890)),
    ("Bulge", sb.Warp("bulge", 50), (590, 890)),
]:
    document.add(sb.Layer(sb.Text(text, warped, warp=warp), position))

document.save(HERE / "point_type.psd")
