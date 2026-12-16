"""Draws Larnax's icon, in the app's phosphor green on black.

Two designs, by size:
  128 px and up   LAR / NAX stacked like two lines on a terminal screen,
                  a rule between them, a cursor after the X, code rain behind
  64 px and down  LX: the L in phosphor green, the X pale and lit with
                  Xbox green (the full name is unreadable this small)

Writes, next to this script:
  larnax.png         1024 px master (README, anything big)
  larnax-256.png     Linux desktop icon
  larnax.ico         Windows (16, 20, 24, 32, 40, 48, 64, 128, 256)
  larnax.icns        macOS
and crates/larnax-gui/assets/icon-window.png, the window icon the app loads
(the small design: it shows in title bars and taskbars, at 16 to 64 px).

Needs Python 3 with Pillow. Run: python packaging/icon/make_icon.py [--preview sheet.png]
"""

import random
import sys
from pathlib import Path

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
FONTS = ROOT / "crates/larnax-gui/assets/fonts"
BOLD = str(FONTS / "JetBrainsMonoNL-ExtraBold.ttf")
RAIN_FONT = str(FONTS / "MPLUS1Code-Rain.ttf")

BG = (2, 6, 4)
GREEN = (51, 255, 102)
BRIGHT = (157, 255, 184)
HEAD = (212, 255, 224)
XBOX = (16, 124, 16)

RAIN_CHARS = "アイウエオカキクケコサシスセソタチツテトナニヌネノハヒフヘホマミムメモヤユヨラリルレロワン0123456789"

S = 1024  # design grid
RADIUS = 180
LARGEST_SMALL = 64  # sizes up to this use the LX design


def rgba(c, a=255):
    return (*c, a)


def layer():
    return Image.new("RGBA", (S, S), (0, 0, 0, 0))


def tile(border):
    t = layer()
    ImageDraw.Draw(t).rounded_rectangle(
        (0, 0, S - 1, S - 1), RADIUS, fill=rgba(BG), outline=rgba(XBOX), width=border
    )
    return t


def clip(img):
    """Keeps everything inside the rounded tile."""
    mask = Image.new("L", (S, S), 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, S - 1, S - 1), RADIUS, fill=255)
    img.putalpha(ImageChops.multiply(img.getchannel("A"), mask))
    return img


def glow(img, radius, times=2):
    """`img` over a blurred copy of itself, added `times` times."""
    blurred = img.filter(ImageFilter.GaussianBlur(radius))
    out = layer()
    for _ in range(times):
        out = Image.alpha_composite(out, blurred)
    return Image.alpha_composite(out, img)


def text(txt, size, xy, colour):
    t = layer()
    ImageDraw.Draw(t).text(xy, txt, font=ImageFont.truetype(BOLD, size), fill=rgba(colour), anchor="mm")
    return t


def rain(alpha, seed, size=54):
    """Columns of mirrored katakana (as in the app), brightest at the head."""
    t = layer()
    font = ImageFont.truetype(RAIN_FONT, size)
    rnd = random.Random(seed)
    cols = int(S / (size * 1.45))
    step = S / cols
    for c in range(cols):
        length = rnd.randint(4, 12)
        head = rnd.randint(2, 16)
        for i in range(length):
            row = head - i
            if row < 0:
                break
            glyph = Image.new("RGBA", (size + 16, size + 16), (0, 0, 0, 0))
            a = 235 if i == 0 else int(110 * (1 - i / length)) + 20
            ImageDraw.Draw(glyph).text((6, 0), rnd.choice(RAIN_CHARS), font=font, fill=rgba(GREEN, int(a * alpha)))
            t.alpha_composite(glyph.transpose(Image.FLIP_LEFT_RIGHT), (int(c * step + step * 0.15), int(row * size * 1.22)))
    return t


def shade_centre(img, box, amount):
    """Darkens an oval in the middle so the lettering stands clear of the rain."""
    v = Image.new("L", (S, S), 0)
    ImageDraw.Draw(v).ellipse(box, fill=amount)
    v = v.filter(ImageFilter.GaussianBlur(90))
    shade = Image.new("RGBA", (S, S), rgba(BG))
    shade.putalpha(v)
    img.alpha_composite(shade)


def large():
    """LAR / NAX, a rule between, a cursor after."""
    t = tile(18)
    t.alpha_composite(rain(0.45, seed=11))
    shade_centre(t, (80, 120, 944, 904), 220)
    marks = layer()
    d = ImageDraw.Draw(marks)
    d.rectangle((150, 518, 874, 530), fill=rgba(XBOX))
    d.rectangle((790, 800, 870, 840), fill=rgba(HEAD))
    words = Image.alpha_composite(text("LAR", 330, (512, 370), GREEN), text("NAX", 330, (512, 680), GREEN))
    t.alpha_composite(glow(Image.alpha_composite(words, marks), 16))
    return clip(t)


def small():
    """LX, the X pale with an Xbox-green halo. No rain: it would be noise."""
    t = tile(28)
    halo = text("X", 640, (700, 540), XBOX).filter(ImageFilter.GaussianBlur(40))
    t.alpha_composite(halo)
    t.alpha_composite(halo)
    letters = Image.alpha_composite(text("L", 640, (330, 540), GREEN), text("X", 640, (700, 540), BRIGHT))
    t.alpha_composite(glow(letters, 18))
    return clip(t)


def main():
    big, little = large(), small()

    def at(px):
        return (little if px <= LARGEST_SMALL else big).resize((px, px), Image.LANCZOS)

    big.save(HERE / "larnax.png")
    at(256).save(HERE / "larnax-256.png")
    little.resize((128, 128), Image.LANCZOS).save(ROOT / "crates/larnax-gui/assets/icon-window.png")
    ico_sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
    frames = [at(px) for px in ico_sizes]
    # Pillow's ICO writer takes the frames to use from append_images.
    frames[-1].save(HERE / "larnax.ico", format="ICO", sizes=[(px, px) for px in ico_sizes], append_images=frames[:-1])
    big.save(HERE / "larnax.icns", format="ICNS", append_images=[at(px) for px in (16, 32, 64, 128, 256, 512)])
    # A sheet of every size, for looking at: --preview <file.png>.
    if "--preview" in sys.argv:
        sheet = Image.new("RGBA", (1100, 300), (30, 30, 30, 255))
        x = 10
        for px in (16, 24, 32, 48, 64, 128, 256):
            sheet.alpha_composite(at(px), (x, 20))
            x += px + 14
        sheet.save(sys.argv[sys.argv.index("--preview") + 1])


if __name__ == "__main__":
    main()
