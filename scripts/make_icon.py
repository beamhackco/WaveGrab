"""Draws the WaveGrab icon and writes assets/wavegrab.ico (16-256 px) and
assets/icon-64.rgba (the window icon, raw RGBA). Needs Pillow.

    python scripts/make_icon.py
"""

import os
from PIL import Image, ImageDraw

HERE = os.path.dirname(os.path.abspath(__file__))
ASSETS = os.path.join(HERE, "..", "assets")
SIZES = [16, 20, 24, 32, 40, 48, 64, 96, 128, 256]
SS = 1024  # drawn this big, then scaled down for smooth edges

# Loki green: lightning green at the top fading to the throne's deep emerald.
TOP = (122, 236, 128)
BOTTOM = (14, 126, 66)
INK = (4, 32, 17, 255)


def render(size: int) -> Image.Image:
    small = size <= 24
    pad = 0 if small else round(SS * 0.035)
    img = Image.new("RGBA", (SS, SS), (0, 0, 0, 0))

    grad = Image.new("RGBA", (SS, SS))
    gd = ImageDraw.Draw(grad)
    for y in range(SS):
        t = y / (SS - 1)
        gd.line([(0, y), (SS, y)], fill=tuple(round(TOP[i] + (BOTTOM[i] - TOP[i]) * t) for i in range(3)) + (255,))
    mask = Image.new("L", (SS, SS), 0)
    ImageDraw.Draw(mask).rounded_rectangle(
        [pad, pad, SS - 1 - pad, SS - 1 - pad], radius=round(SS * (0.2 if small else 0.23)), fill=255
    )
    img.paste(grad, (0, 0), mask)

    # Waveform bars: fewer and thicker when the icon is tiny, so they stay readable.
    heights = [0.55, 1.0, 0.7] if small else [0.38, 0.72, 1.0, 0.6, 0.86, 0.42]
    n = len(heights)
    span = SS * (0.56 if small else 0.62)
    bar = span / (2 * n - 1)
    left = (SS - span) / 2
    cy = SS / 2
    d = ImageDraw.Draw(img)
    for i, h in enumerate(heights):
        x0 = left + i * 2 * bar
        half = SS * (0.30 if small else 0.29) * h
        d.rounded_rectangle([x0, cy - half, x0 + bar, cy + half], radius=bar / 2, fill=INK)
    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    os.makedirs(ASSETS, exist_ok=True)
    images = [render(s) for s in SIZES]
    ico = os.path.join(ASSETS, "wavegrab.ico")
    images[-1].save(ico, format="ICO", sizes=[(s, s) for s in SIZES], append_images=images[:-1])
    with open(os.path.join(ASSETS, "icon-64.rgba"), "wb") as f:
        f.write(render(64).tobytes())
    images[-1].save(os.path.join(ASSETS, "icon-256.png"))
    print("wrote", ico, os.path.getsize(ico), "bytes")


if __name__ == "__main__":
    main()
