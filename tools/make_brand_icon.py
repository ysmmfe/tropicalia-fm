"""Draws Tropicália FM's own wheel icon (assets/icon.png, 256x256 RGBA) from geometry only: a striped retro sunset
over the sea inside a round badge. No third-party artwork. Run: python tools/make_brand_icon.py assets/icon.png"""
import sys
from PIL import Image, ImageDraw

S = 256
SS = 4  # supersampling for smooth edges
W = S * SS


def lerp(a, b, t):
    return tuple(round(a[i] + (b[i] - a[i]) * t) for i in range(len(a)))


def main(out):
    img = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    sky = Image.new("RGBA", (W, W))
    d = ImageDraw.Draw(sky)
    top, bottom = (36, 18, 64, 255), (255, 94, 98, 255)  # night violet to coral
    for y in range(W):
        d.line([(0, y), (W, y)], fill=lerp(top, bottom, y / (W - 1)))
    # sun: yellow to orange disc, cut by horizontal gaps in its lower half (retro sunset)
    sun = Image.new("RGBA", (W, W), (0, 0, 0, 0))
    sd = ImageDraw.Draw(sun)
    cx, cy, r = W // 2, int(W * 0.54), int(W * 0.30)
    for y in range(cy - r, cy + r):
        t = (y - (cy - r)) / (2 * r)
        sd.line([(0, y), (W, y)], fill=lerp((255, 214, 92, 255), (255, 120, 64, 255), t))
    mask = Image.new("L", (W, W), 0)
    md = ImageDraw.Draw(mask)
    md.ellipse([cx - r, cy - r, cx + r, cy + r], fill=255)
    gap, y = int(W * 0.012), cy - int(r * 0.15)
    step = int(W * 0.045)
    while y < cy + r:
        md.rectangle([0, y, W, y + gap], fill=0)
        gap += int(W * 0.004)
        y += step
    sky.paste(sun, (0, 0), mask)
    # sea: teal band with two light wave lines
    sea_top = int(W * 0.66)
    sd = ImageDraw.Draw(sky)
    for y in range(sea_top, W):
        sd.line([(0, y), (W, y)], fill=lerp((20, 150, 150, 255), (8, 70, 92, 255), (y - sea_top) / (W - sea_top)))
    for k, yy in enumerate((0.73, 0.82)):
        y0 = int(W * yy)
        pts = []
        for x in range(0, W + 1, SS * 2):
            import math
            pts.append((x, y0 + math.sin(x / W * math.pi * 6 + k) * W * 0.012))
        sd.line(pts, fill=(200, 255, 240, 230), width=int(W * 0.018), joint="curve")
    # round badge with a cream ring
    badge = Image.new("L", (W, W), 0)
    ImageDraw.Draw(badge).ellipse([int(W * 0.04), int(W * 0.04), int(W * 0.96), int(W * 0.96)], fill=255)
    img.paste(sky, (0, 0), badge)
    ring = ImageDraw.Draw(img)
    ring.ellipse([int(W * 0.04), int(W * 0.04), int(W * 0.96), int(W * 0.96)], outline=(255, 241, 214, 255),
                 width=int(W * 0.035))
    img.resize((S, S), Image.LANCZOS).save(out, optimize=True)


if __name__ == "__main__":
    main(sys.argv[1] if len(sys.argv) > 1 else "assets/icon.png")
