"""Type on a Path: one line of text along a curve."""

from pathlib import Path

import sazba as sb

HERE = Path(__file__).resolve().parent
FONTS = HERE.parent / "tests" / "fonts"

INK = (35, 40, 60)
RED = (205, 60, 45)

regular = sb.Font(FONTS / "NotoSans-Regular.ttf")
bold = sb.Font(FONTS / "NotoSans-Variable.ttf").instance(wght=700)

document = sb.Document(sb.Canvas(1000, 900))
paper = sb.Image(1000, 900, bytes((250, 246, 236, 255)) * (1000 * 900))
document.add(sb.Layer(paper, name="Paper"))

centered = sb.ParagraphStyle(alignment="center")

# An open path of two curves, each (start, control, control, end). `corner` is the top left corner
# of the path's bounds: placed there, the path's points are canvas points.
wave = sb.Path(
    [
        ((80, 220), (200, 60), (380, 60), (500, 180)),
        ((500, 180), (620, 300), (800, 300), (920, 140)),
    ]
)
title = sb.Text("Type follows the curve of its path", sb.CharacterStyle(bold, 50, color=RED))
effects = [sb.Stroke(size=4, color=(255, 255, 255), position="outside"), sb.DropShadow()]
on_wave = title.on_path(wave).paragraph(centered)
document.add(sb.Layer(on_wave, wave.corner, name="Wave", effects=effects))

# A badge: a closed circle starts at its top and runs clockwise. Markers, in pixels along it, say
# where the text goes: here the upper half, centered at the top.
SIZE = 360
ring = sb.Path.ellipse(SIZE, SIZE)
around = 3.14159 * SIZE
style = sb.CharacterStyle(bold, 40, color=INK, tracking=60)
upper = sb.Frame.Path(ring, start=0.75 * around, end=0.25 * around)
document.add(sb.Layer(sb.Text("ROUND AND", style, paragraphs=[centered], frame=upper), (100, 420)))

# Flipped, the text runs the other way on the other side: it reads left to right at the bottom.
# The circle is larger by the height of the capitals, so that both halves are on one band.
cap_height = bold.metrics().cap_height * 40
outer = SIZE + 2 * cap_height
wide_ring = sb.Path.ellipse(outer, outer)
around = 3.14159 * outer
lower = sb.Frame.Path(wide_ring, start=0.25 * around, end=0.75 * around, flip=True)
position = (100 - cap_height, 420 - cap_height)
document.add(sb.Layer(sb.Text("ROUND AGAIN", style, paragraphs=[centered], frame=lower), position))

# Straight lines with a corner, the text raised off them.
roof = sb.Path.polyline([(560, 700), (740, 580), (920, 700)])
raised = sb.CharacterStyle(regular, 30, color=INK, baseline_shift=8)
on_roof = sb.Text("climbing up, coming down", raised).on_path(roof).paragraph(centered)
document.add(sb.Layer(on_roof, roof.corner, name="Roof"))

document.save(HERE / "path_type.psd")
