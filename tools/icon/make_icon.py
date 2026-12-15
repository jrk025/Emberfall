"""Draws Emberfall's icon: an ember's flame in an iron ring.

    python tools/icon/make_icon.py

writes crates/game/emberfall.ico. Everything is drawn here; nothing of the
original game is used. Needs numpy and Pillow.
"""

import io
import struct
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFilter

SIZES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
BIG = 1024
OUT = Path(__file__).parents[2] / "crates" / "game" / "emberfall.ico"

# Outlines of the flames as Bezier curves, in a square from 0 to 1.
OUTER = [
    ((0.50, 0.87), (0.27, 0.87), (0.20, 0.68), (0.28, 0.52)),
    ((0.28, 0.52), (0.31, 0.46), (0.33, 0.42), (0.32, 0.34)),
    ((0.32, 0.34), (0.39, 0.38), (0.41, 0.43), (0.41, 0.48)),
    ((0.41, 0.48), (0.50, 0.37), (0.51, 0.23), (0.45, 0.08)),
    ((0.45, 0.08), (0.62, 0.17), (0.70, 0.32), (0.67, 0.47)),
    ((0.67, 0.47), (0.70, 0.45), (0.72, 0.41), (0.72, 0.36)),
    ((0.72, 0.36), (0.83, 0.57), (0.79, 0.87), (0.50, 0.87)),
]
INNER = [
    ((0.50, 0.84), (0.36, 0.84), (0.32, 0.71), (0.39, 0.60)),
    ((0.39, 0.60), (0.43, 0.63), (0.45, 0.64), (0.46, 0.66)),
    ((0.46, 0.66), (0.52, 0.57), (0.54, 0.49), (0.52, 0.39)),
    ((0.52, 0.39), (0.64, 0.51), (0.70, 0.84), (0.50, 0.84)),
]


def mask(curves, size=BIG):
    """The inside of the closed line of `curves`, as numbers from 0 to 1."""
    points = []
    for a, b, c, d in curves:
        for t in np.linspace(0, 1, 60, endpoint=False):
            u = 1 - t
            points.append(
                tuple(
                    size * (u**3 * a[i] + 3 * u * u * t * b[i] + 3 * u * t * t * c[i] + t**3 * d[i])
                    for i in range(2)
                )
            )
    image = Image.new("L", (size, size))
    ImageDraw.Draw(image).polygon(points, fill=255)
    return np.asarray(image, float) / 255


def blur(values, radius):
    image = Image.fromarray((values.clip(0, 1) * 255).astype(np.uint8))
    return np.asarray(image.filter(ImageFilter.GaussianBlur(radius)), float) / 255


def ramp(at, stops):
    """Colors for the values `at`, between the `stops` (value, color)."""
    xs = [x for x, _ in stops]
    return np.stack([np.interp(at, xs, [c[i] for _, c in stops]) for i in range(3)], -1)


def draw(thick):
    """The whole picture; a `thick` ring is for small sizes."""
    y, x = np.mgrid[0:BIG, 0:BIG] / BIG
    from_middle = np.hypot(x - 0.5, y - 0.5)
    outer_edge, inner_edge = 0.485, 0.425 if thick else 0.44

    # A dark stone disc, lit from below by the flame.
    light = np.exp(-(((x - 0.5) / 0.30) ** 2 + ((y - 0.66) / 0.30) ** 2))
    color = ramp(light, [(0, (12, 9, 10)), (0.5, (46, 14, 9)), (1, (96, 27, 10))])

    # The iron ring: lit from above, and red from within.
    across = (from_middle - inner_edge) / (outer_edge - inner_edge)
    on_ring = (across >= 0) & (across <= 1)
    round_ = np.sqrt(np.clip(1 - (2 * across - 1) ** 2, 0, 1))
    above = (0.5 - y) / 0.5 * (2 * across - 1)
    shade = np.clip(0.30 + 0.28 * round_ + 0.42 * above, 0, 1)
    iron = ramp(shade, [(0, (14, 11, 12)), (0.5, (78, 68, 66)), (1, (172, 156, 146))])
    glow = np.clip((y - 0.45) * 1.6, 0, 1) * np.clip(1 - across, 0, 1)
    iron += glow[..., None] * np.array([120, 34, 4])
    color = np.where(on_ring[..., None], iron, color)

    # The flame: deep red at its edge, then orange, nearly white inside.
    outer, inner = mask(OUTER), mask(INNER)
    halo = blur(outer, BIG * 0.045) * (from_middle < inner_edge)
    color += halo[..., None] * np.array([150, 42, 6]) * 0.75
    depth = blur(outer, BIG * 0.03) * outer
    heat = np.clip((depth - 0.45) / 0.55, 0, 1) * (0.35 + 0.65 * np.clip((y - 0.1) / 0.6, 0, 1))
    fire = ramp(heat, [(0, (150, 20, 6)), (0.45, (222, 70, 10)), (1, (250, 138, 24))])
    color += (fire - color) * outer[..., None]
    soft = blur(inner, BIG * 0.012)
    core = ramp(np.clip((y - 0.40) / 0.42, 0, 1), [(0, (255, 150, 30)), (1, (255, 240, 178))])
    color += (core - color) * (soft * outer)[..., None]

    alpha = np.clip((outer_edge - from_middle) * BIG, 0, 1)
    whole = np.dstack([color.clip(0, 255), alpha * 255]).astype(np.uint8)
    return Image.fromarray(whole, "RGBA")


def main():
    thick, slim = draw(True), draw(False)
    pictures = []
    for size in SIZES:
        small = (thick if size < 48 else slim).resize((size, size), Image.LANCZOS)
        data = io.BytesIO()
        small.save(data, "PNG", optimize=True)
        pictures.append(data.getvalue())
    at = 6 + 16 * len(SIZES)
    head = struct.pack("<3H", 0, 1, len(SIZES))
    for size, data in zip(SIZES, pictures):
        # 0 stands for 256.
        head += struct.pack("<4B2H2I", size % 256, size % 256, 0, 0, 1, 32, len(data), at)
        at += len(data)
    OUT.write_bytes(head + b"".join(pictures))
    print(f"{OUT}: {at} bytes")


if __name__ == "__main__":
    main()
