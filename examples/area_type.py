"""Area Type: text set inside closed shapes."""

from pathlib import Path

import sazba as sb

HERE = Path(__file__).resolve().parent
FONTS = HERE.parent / "tests" / "fonts"

INK = (35, 40, 60)

regular = sb.Font(FONTS / "NotoSans-Regular.ttf")
bold = sb.Font(FONTS / "NotoSans-Variable.ttf").instance(wght=700)

document = sb.Document(sb.Canvas(1200, 760))
paper = sb.Image(1200, 760, bytes((250, 246, 236, 255)) * (1200 * 760))
document.add(sb.Layer(paper, name="Paper"))

PROSE = (
    "Each line is as long as the shape is wide where the line sits, so the text takes the shape "
    "of what holds it. Words wrap and hyphenate as in a box, and what doesn't fit is hidden. "
)


def largest(text: sb.Text, shape: sb.Shape) -> sb.Text:
    """`text` in `shape`, at the largest whole size at which it all fits without a hyphen."""
    best = None
    for size in range(8, 73):
        spans = [sb.Span(s.text, s.style.replace(size=size)) for s in text.spans]
        candidate = text.replace(spans=spans).in_shape(shape)
        layout = document.layout(candidate)
        if layout.overflow or any(line.hyphenated for line in layout.lines):
            continue
        best = candidate
    if best is None:
        raise ValueError("the text doesn't fit at any size")
    return best


# A speech balloon: centered in an ellipse, as large as fits. The top left corner of the shape's
# bounds is what the layer's position places.
balloon = sb.Shape.ellipse(340, 260)
centered = sb.ParagraphStyle(alignment="center")
loud = sb.CharacterStyle(bold, 20)
speech = sb.Text("Wait! Did you hear that? It came from under the bridge!", loud)
document.add(sb.Layer(largest(speech.paragraph(centered), balloon), (60, 60), name="Balloon"))

# A polygon: centered in a triangle.
triangle = sb.Shape.polygon([(180, 0), (360, 320), (0, 320)])
body = sb.CharacterStyle(regular, 15, color=INK)
in_triangle = sb.Text(PROSE * 2, body).in_shape(triangle).paragraph(centered)
document.add(sb.Layer(in_triangle, (440, 40), name="Triangle"))

# A shape of curves, each (start, control, control, end): centered in a heart. A line cut by the
# notch goes on from one lobe to the other.
heart = sb.Shape(
    [
        ((160, 80), (130, -20), (0, -20), (0, 110)),
        ((0, 110), (0, 200), (110, 250), (160, 320)),
        ((160, 320), (210, 250), (320, 200), (320, 110)),
        ((320, 110), (320, -20), (190, -20), (160, 80)),
    ]
)
red = body.replace(size=16.5, color=(205, 60, 45))
in_heart = sb.Text(PROSE * 2, red).in_shape(heart).paragraph(centered)
document.add(sb.Layer(in_heart, (840, 60), name="Heart"))

# Columns in a shape: vertical type, from its right edge leftward.
japanese = sb.Font(FONTS / "NotoSansJP-Regular.ttf")
columns = sb.Text(
    "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。" * 2,
    sb.CharacterStyle(japanese, 22, color=INK, language="japanese"),
    orientation="vertical",
)
strict = sb.ParagraphStyle(kinsoku="hard")
circle = sb.Shape.ellipse(300, 300)
document.add(sb.Layer(columns.in_shape(circle).paragraph(strict), (80, 420), name="Columns"))

# Several paragraphs in an L, the last one justified.
heading = sb.ParagraphStyle(space_after=6)
corner = sb.Shape.polygon([(0, 0), (240, 0), (240, 150), (660, 150), (660, 300), (0, 300)])
steps = sb.Text(
    "Set the text.\nPlace the shape.\n" + PROSE * 2,
    body.replace(size=18),
    paragraphs=[heading, heading, sb.ParagraphStyle(alignment="justify_left")],
)
document.add(sb.Layer(steps.in_shape(corner), (480, 420), name="Corner"))

document.save(HERE / "area_type.psd")
