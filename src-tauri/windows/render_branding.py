"""Rebuild the native Setup bitmap assets with Pillow, FontTools and Brotli."""

from io import BytesIO
from math import sin
from pathlib import Path
from random import Random

from fontTools.ttLib import TTFont
from PIL import Image, ImageDraw, ImageFont


HERE = Path(__file__).resolve().parent
PROJECT = HERE.parent.parent
WHITE = "#FFFFFF"
GRAPHITE = "#242529"
GREEN = "#81C784"
MINT = "#A5D6A7"
SCALE = 3


def unbounded(path, size, weight=695):
    source = PROJECT / "node_modules" / "@fontsource-variable" / "unbounded" / "files" / path
    with TTFont(source) as face:
        face.flavor = None
        font_data = BytesIO()
        face.save(font_data)
        font_data.seek(0)
    font = ImageFont.truetype(font_data, size * SCALE)
    font.set_variation_by_axes([weight])
    return font


def xy(x, y):
    return round(x * SCALE), round(y * SCALE)


def mark(image, origin, size):
    with Image.open(HERE.parent / "icons" / "128x128@2x.png") as original:
        logo = original.convert("RGBA").resize(xy(size, size), Image.Resampling.LANCZOS)
        image.paste(logo, xy(*origin), logo)


def bitmap(size):
    image = Image.new("RGB", xy(*size), WHITE)
    return image, ImageDraw.Draw(image)


def render_sidebar():
    size = (164, 314)
    image, draw = bitmap(size)
    wave = [
        (x, 140 + 20 * sin(x / 35 - .5) + 10 * sin(x / 17 + .65))
        for x in range(size[0] + 1)
    ]
    shape = wave + [(164, 314), (0, 314)]
    draw.polygon([xy(*point) for point in shape], fill=GRAPHITE)
    draw.line([xy(x, y + 3) for x, y in wave], fill=GREEN, width=2 * SCALE)
    generator = Random(104)
    for _ in range(33):
        x = generator.randrange(9, 159)
        edge = wave[x][1]
        y = edge + generator.uniform(-31, 83)
        radius = generator.uniform(.35, 1.15)
        color = MINT if y > edge else GREEN
        draw.ellipse([xy(x - radius, y - radius), xy(x + radius, y + radius)], fill=color)
    mark(image, (52, 29), 60)
    heading = unbounded("unbounded-latin-wght-normal.woff2", 16)
    draw.text(xy(82, 103), "eekrCraft", font=heading, fill=GRAPHITE, anchor="mm")
    image.resize(size, Image.Resampling.LANCZOS).save(HERE / "setup-sidebar.bmp")


def render_header():
    size = (150, 57)
    image, draw = bitmap(size)
    curve = [(x, 53 + 5 * sin(x / 25) - 13 * (x / 150) ** 3) for x in range(151)]
    draw.polygon([xy(*point) for point in curve + [(150, 57), (0, 57)]], fill=GREEN)
    mark(image, (5, 8), 36)
    heading = unbounded("unbounded-latin-wght-normal.woff2", 13)
    draw.text(xy(47, 26), "eekrCraft", font=heading, fill=GRAPHITE, anchor="lm")
    image.resize(size, Image.Resampling.LANCZOS).save(HERE / "setup-header.bmp")


if __name__ == "__main__":
    render_sidebar()
    render_header()
