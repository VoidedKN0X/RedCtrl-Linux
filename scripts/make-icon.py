# The app icon in the Ctrl style: its glyph (a rounded speech bubble in the app's orchid with three
# indented thread lines, the shape of a comment thread) on the dark Ctrl tile (#3A3C42 to #232428).
# No Reddit logo, mascot or colours.
#   python3 -I scripts/make-icon.py data/icons/com.vknxworks.RedCtrl.png
import sys
from PIL import Image, ImageDraw
out = sys.argv[1]
S = 4 * 256
top, bot = (0x3A, 0x3C, 0x42), (0x23, 0x24, 0x28)
tile = Image.new('RGBA', (S, S))
d = ImageDraw.Draw(tile)
for y in range(S):
    f = y / (S - 1)
    d.line([(0, y), (S, y)], fill=tuple(round(top[i] + (bot[i] - top[i]) * f) for i in range(3)) + (255,))
glyph = Image.new('RGBA', (S, S), (0, 0, 0, 0))
g = ImageDraw.Draw(glyph)
c_top, c_bot = (0xF6, 0x9A, 0xE4), (0xE0, 0x4F, 0xC6)
# The bubble: 0.64 wide, 0.46 tall, with a tail at the bottom left.
w, h = int(S * 0.64), int(S * 0.46)
x0, y0 = (S - w) // 2, int(S * 0.2)
grad = Image.new('RGBA', (w, int(h * 1.35)))
gd = ImageDraw.Draw(grad)
for y in range(grad.height):
    f = y / (grad.height - 1)
    gd.line([(0, y), (w, y)], fill=tuple(round(c_top[i] + (c_bot[i] - c_top[i]) * f) for i in range(3)) + (255,))
m = Image.new('L', grad.size, 0)
md = ImageDraw.Draw(m)
md.rounded_rectangle([0, 0, w - 1, h - 1], radius=int(h * 0.3), fill=255)
md.polygon([(int(w * 0.16), h - 2), (int(w * 0.4), h - 2), (int(w * 0.14), int(h * 1.32))], fill=255)
glyph.paste(grad, (x0, y0), m)
# Three thread lines in the dark tone, each a step further in.
lh = int(h * 0.11)
for k, (indent, length) in enumerate([(0.12, 0.70), (0.24, 0.58), (0.36, 0.46)]):
    lx = x0 + int(w * indent)
    ly = y0 + int(h * (0.22 + 0.22 * k))
    g.rounded_rectangle([lx, ly, lx + int(w * length), ly + lh], radius=lh // 2, fill=(0x23, 0x24, 0x28, 255))
tile.alpha_composite(glyph)
mask = Image.new('L', (S, S), 0)
ImageDraw.Draw(mask).rounded_rectangle([0, 0, S - 1, S - 1], radius=58 * 4, fill=255)
tile.putalpha(mask)
tile.resize((256, 256), Image.LANCZOS).save(out)
