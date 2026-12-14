#!/usr/bin/env python3
"""Synthetic pictures for the mock (no real photos): python3 -I tests/mock/make_media.py <dir>"""
import os, sys, math
from PIL import Image, ImageDraw
out = sys.argv[1]
os.makedirs(out, exist_ok=True)

def mountain(name, sky, hills, w=1200, h=800):
    im = Image.new('RGB', (w, h))
    d = ImageDraw.Draw(im)
    for y in range(h):
        f = y / h
        d.line([(0, y), (w, y)], fill=tuple(int(sky[0][i] + (sky[1][i] - sky[0][i]) * f) for i in range(3)))
    for k, col in enumerate(hills):
        base = h * (0.55 + 0.12 * k)
        pts = [(0, h)] + [(x, base - (0.18 - 0.05 * k) * h * (1 + math.sin(x / (90 + 40 * k) + k)) ) for x in range(0, w + 1, 20)] + [(w, h)]
        d.polygon(pts, fill=col)
    d.ellipse([w * 0.7, h * 0.15, w * 0.7 + 90, h * 0.15 + 90], fill=(255, 236, 180))
    im.save(os.path.join(out, name))

mountain('mountain.png', ((40, 70, 140), (250, 170, 120)), [(70, 60, 90), (45, 40, 70), (25, 25, 45)])
mountain('mountain2.png', ((20, 120, 160), (200, 230, 240)), [(60, 110, 90), (40, 80, 60), (20, 50, 40)])
mountain('mountain3.png', ((120, 40, 90), (250, 120, 100)), [(80, 40, 70), (50, 30, 50), (30, 20, 35)], 900, 1200)
mountain('banner.png', ((60, 20, 80), (200, 80, 180)), [(40, 20, 60)], 1200, 300)
mountain('poster.png', ((10, 10, 30), (60, 60, 120)), [(30, 30, 60)], 1280, 720)
mountain('link.png', ((30, 30, 30), (90, 90, 90)), [(60, 60, 60)], 1200, 630)
mountain('uploaded.png', ((200, 200, 220), (240, 240, 250)), [(120, 120, 140)], 800, 600)
for name, col in [('sub-gtk.png', (74, 144, 217)), ('sub-phone.png', (240, 108, 216)), ('sub-mtn.png', (90, 170, 110)), ('avatar.png', (230, 160, 60))]:
    im = Image.new('RGB', (256, 256), col)
    d = ImageDraw.Draw(im)
    d.ellipse([70, 50, 186, 166], fill=(255, 255, 255))
    d.rectangle([60, 180, 196, 256], fill=(255, 255, 255))
    im.save(os.path.join(out, name))
