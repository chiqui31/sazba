"""Paragraph Type: text wrapped in boxes, and what a paragraph style can set."""

from pathlib import Path

import sazba as sb

HERE = Path(__file__).resolve().parent
FONTS = HERE.parent / "tests" / "fonts"

INK = (35, 40, 60)
RED = (205, 60, 45)

regular = sb.Font(FONTS / "NotoSans-Regular.ttf")
bold = sb.Font(FONTS / "NotoSans-Variable.ttf").instance(wght=700)

document = sb.Document(sb.Canvas(1200, 1000))
paper = sb.Image(1200, 1000, bytes((250, 246, 236, 255)) * (1200 * 1000))
document.add(sb.Layer(paper, name="Paper"))

heading = sb.CharacterStyle(bold, 26, color=RED)
body = sb.CharacterStyle(regular, 20, color=INK)

PROSE = (
    "Typesetting arranges letters on a page. A good paragraph keeps its lines evenly spaced, "
    "without holes between the words, and hyphenates only when it helps: extraordinarily long "
    "words are the usual candidates."
)


def box(title: str, text: sb.Text, x: float, y: float) -> None:
    """Adds a heading at (`x`, `y`) and `text` under it."""
    document.add(sb.Layer(sb.Text(title, heading), (x, y)))
    document.add(sb.Layer(text, (x, y + 16), name=title))


# The same text ragged, then justified and hyphenated. The box's top left corner is placed.
ragged = sb.ParagraphStyle(hyphenation=sb.Hyphenation(enabled=False))
box("Left-aligned", sb.Text(PROSE, body).in_box(320, 260).paragraph(ragged), 60, 80)
justified = sb.ParagraphStyle(
    alignment="justify_left",
    hyphenation=sb.Hyphenation(words_longer_than=5, limit=2),
    word_spacing=(0.75, 1.0, 1.5),
    letter_spacing=(0.0, 0.0, 0.05),
)
box("Justified", sb.Text(PROSE, body).in_box(320, 260).paragraph(justified), 440, 80)
centered = sb.ParagraphStyle(alignment="center")
box("Centered", sb.Text(PROSE, body).in_box(320, 260).paragraph(centered), 820, 80)

# A style for each paragraph, in order; the last one goes on for those left.
first = sb.ParagraphStyle(space_after=12)
rest = sb.ParagraphStyle(first_line_indent=24)
quote = sb.ParagraphStyle(start_indent=40, end_indent=40, space_before=12, roman_hanging=True)
story = sb.Text(
    "The first paragraph has no indent, and some space below it.\n"
    "The second starts with an indent on its first line, as in most books.\n"
    "\u201cA quotation is set in from both sides, its quotation marks hanging.\u201d",
    body,
    paragraphs=[first, rest, quote],
)
box("Paragraph styles", story.in_box(460, 280), 60, 440)

# Japanese in columns: the kinsoku set keeps marks off the start of a column, the mojikumi set
# spaces the punctuation.
japanese = sb.Font(FONTS / "NotoSansJP-Regular.ttf")
columns = sb.Text(
    "吾輩は猫である。名前はまだ無い。どこで生れたかとんと見当がつかぬ。",
    sb.CharacterStyle(japanese, 28, color=INK, leading=44, language="japanese"),
    orientation="vertical",
)
strict = sb.ParagraphStyle(kinsoku="hard", mojikumi="yakumono_zenkaku")
box("Japanese columns", columns.in_box(240, 280).paragraph(strict), 580, 440)

# Arabic, right to left: justified lines lengthen their words with kashidas.
arabic = sb.Font(FONTS / "NotoSansArabic-Medium.ttf")
right_to_left = sb.ParagraphStyle(
    alignment="justify_right", direction="right_to_left", kashida_width="medium"
)
arabic_text = sb.Text(
    "الخط العربي جميل، وهذه فقرة قصيرة تملأ أسطرها عرض الإطار كله.",
    sb.CharacterStyle(arabic, 28, color=INK, language="arabic"),
)
box("Arabic", arabic_text.in_box(300, 280).paragraph(right_to_left), 860, 440)

# `layout` gives the lines without adding a layer: here, to put a rule under the text.
note = sb.Text("Sazba tells where each line goes, ", body).then(
    "before anything is drawn.", body.replace(underline=True)
)
note = note.in_box(500, 200)
layout = document.layout(note)
box("Reading the layout", note, 60, 860)
bottom = 876 + layout.lines[-1].baseline + 16
rule = sb.Image(500, 2, bytes((*RED, 255)) * (500 * 2))
document.add(sb.Layer(rule, (60, round(bottom)), name="Rule"))
for line in layout.lines:
    print(f"{line.baseline:6.1f}  {line.start:5.1f} to {line.end:5.1f}  {line.text!r}")

document.save(HERE / "paragraph_type.psd")
