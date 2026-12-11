"""Renders Riftwalker's four-point star (src/components/Logo.tsx) to a PNG
with its accent glow, without any imaging libraries.

The image is a whole 28-DIP Start button at 4x with the 16-DIP star in
the middle, so the taskbar can stretch it over the button uniformly.
"""

import struct
import zlib

SIZE = 112          # a 28-DIP button at 400% scale
STAR = 64           # 16 DIPs at 400% scale
SUB = 4             # supersampling per axis
GLOW_RADIUS = 8     # box blur radius in px; three passes ~ a 6px CSS drop-shadow at 4x

# Logo.tsx path, viewBox 0 0 24 24: four cubic segments.
SEGMENTS = [
    ((12, 1.5), (12.7, 7.1), (16.9, 11.3), (22.5, 12)),
    ((22.5, 12), (16.9, 12.7), (12.7, 16.9), (12, 22.5)),
    ((12, 22.5), (11.3, 16.9), (7.1, 12.7), (1.5, 12)),
    ((1.5, 12), (7.1, 11.3), (11.3, 7.1), (12, 1.5)),
]


def _polygon() -> list[tuple[float, float]]:
    scale = STAR / 24
    offset = (SIZE - STAR) / 2
    points = []
    for p0, p1, p2, p3 in SEGMENTS:
        for i in range(48):
            t = i / 48
            u = 1 - t
            x = u**3 * p0[0] + 3 * u * u * t * p1[0] + 3 * u * t * t * p2[0] + t**3 * p3[0]
            y = u**3 * p0[1] + 3 * u * u * t * p1[1] + 3 * u * t * t * p2[1] + t**3 * p3[1]
            points.append((offset + x * scale, offset + y * scale))
    return points


def _coverage() -> list[float]:
    """Per-pixel coverage of the star, 0..1, by scanline supersampling."""
    poly = _polygon()
    edges = list(zip(poly, poly[1:] + poly[:1]))
    hits = [0] * (SIZE * SIZE)

    for sy in range(SIZE * SUB):
        y = (sy + 0.5) / SUB
        xs = sorted(
            x0 + (y - y0) * (x1 - x0) / (y1 - y0)
            for (x0, y0), (x1, y1) in edges
            if (y0 <= y < y1) or (y1 <= y < y0)
        )
        row = int(y) * SIZE
        for a, b in zip(xs[::2], xs[1::2]):
            for sx in range(max(0, int(a * SUB + 0.5)), min(SIZE * SUB, int(b * SUB + 0.5))):
                hits[row + sx // SUB] += 1

    return [h / (SUB * SUB) for h in hits]


def _blur(values: list[float]) -> list[float]:
    def box(src: list[float], horizontal: bool) -> list[float]:
        out = [0.0] * len(src)
        r = GLOW_RADIUS
        for line in range(SIZE):
            get = (lambda i: src[line * SIZE + i]) if horizontal else (lambda i: src[i * SIZE + line])
            total = sum(get(i) for i in range(0, min(r + 1, SIZE)))
            for i in range(SIZE):
                idx = line * SIZE + i if horizontal else i * SIZE + line
                out[idx] = total / (2 * r + 1)
                if i + r + 1 < SIZE:
                    total += get(i + r + 1)
                if i - r >= 0:
                    total -= get(i - r)
        return out

    for _ in range(3):
        values = box(box(values, True), False)
    return values


_SHAPE = None


def render(accent: int, glow: int, boost: float = 2.5) -> bytes:
    """accent/glow as 0xAARRGGBB; boost scales the glow (hover uses more). Returns PNG bytes."""
    global _SHAPE
    if _SHAPE is None:
        cover = _coverage()
        _SHAPE = (cover, _blur(cover))
    cover, halo = _SHAPE

    def rgba(c):
        return (c >> 16) & 255, (c >> 8) & 255, c & 255, ((c >> 24) & 255) / 255

    ar, ag, ab, aa = rgba(accent)
    gr, gg, gb, ga = rgba(glow)
    # The CSS glow is a drop-shadow of the star itself: strengthen it a little
    # so it survives the taskbar's darker background.
    ga = min(1.0, ga * boost)

    raw = bytearray()
    for y in range(SIZE):
        raw.append(0)  # PNG filter: none
        for x in range(SIZE):
            i = y * SIZE + x
            fa = cover[i] * aa                  # star on top
            ba = min(1.0, halo[i] * ga)         # glow below
            out = fa + ba * (1 - fa)
            if out <= 0:
                raw += b"\0\0\0\0"
                continue
            mix = lambda f, b: round((f * fa + b * ba * (1 - fa)) / out)
            raw += bytes((mix(ar, gr), mix(ag, gg), mix(ab, gb), round(out * 255)))

    def chunk(kind: bytes, data: bytes) -> bytes:
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    header = struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", header)
            + chunk(b"IDAT", zlib.compress(bytes(raw), 9)) + chunk(b"IEND", b""))
