#!/usr/bin/env python3
"""Generate a crisp 1024x1024 RGBA PNG icon for myTube using stdlib only."""

import math
import struct
import sys
import zlib


def write_png(path: str, width: int, height: int, rgba: bytearray) -> None:
    def chunk(tag: bytes, data: bytes) -> bytes:
        body = tag + data
        return (
            struct.pack(">I", len(data))
            + body
            + struct.pack(">I", zlib.crc32(body) & 0xFFFFFFFF)
        )

    raw = bytearray()
    stride = width * 4
    for y in range(height):
        raw.append(0)
        start = y * stride
        raw.extend(rgba[start : start + stride])

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    png = (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", ihdr)
        + chunk(b"IDAT", zlib.compress(bytes(raw), level=6))
        + chunk(b"IEND", b"")
    )
    with open(path, "wb") as f:
        f.write(png)


def rounded_rect_sdf(px: float, py: float, half_w: float, half_h: float, r: float) -> float:
    qx = abs(px) - (half_w - r)
    qy = abs(py) - (half_h - r)
    out = math.hypot(max(qx, 0.0), max(qy, 0.0))
    inside = min(max(qx, qy), 0.0)
    return out + inside - r


def point_in_triangle(px: float, py: float, a, b, c) -> bool:
    def sign(p1, p2, p3):
        return (p1[0] - p3[0]) * (p2[1] - p3[1]) - (p2[0] - p3[0]) * (p1[1] - p3[1])

    p = (px, py)
    d1 = sign(p, a, b)
    d2 = sign(p, b, c)
    d3 = sign(p, c, a)
    has_neg = d1 < 0 or d2 < 0 or d3 < 0
    has_pos = d1 > 0 or d2 > 0 or d3 > 0
    return not (has_neg and has_pos)


def render_icon(size: int) -> bytearray:
    buf = bytearray(size * size * 4)
    tri_a = (0.37, 0.30)
    tri_b = (0.37, 0.70)
    tri_c = (0.71, 0.50)

    for y in range(size):
        ny = (y + 0.5) / size
        cy = ny - 0.5
        t = ny
        bg_r = int(242 * (1.0 - t) + 198 * t)
        bg_g = int(68 * (1.0 - t) + 34 * t)
        bg_b = int(58 * (1.0 - t) + 38 * t)

        for x in range(size):
            nx = (x + 0.5) / size
            cx = nx - 0.5
            sdf = rounded_rect_sdf(cx, cy, 0.42, 0.42, 0.11)
            if sdf > 0.004:
                continue

            alpha = 255 if sdf < -0.004 else int(max(0.0, min(1.0, (0.004 - sdf) / 0.008)) * 255)
            idx = (y * size + x) * 4

            if point_in_triangle(nx, ny, tri_a, tri_b, tri_c):
                buf[idx] = 255
                buf[idx + 1] = 255
                buf[idx + 2] = 255
                buf[idx + 3] = alpha
            else:
                buf[idx] = bg_r
                buf[idx + 1] = bg_g
                buf[idx + 2] = bg_b
                buf[idx + 3] = alpha

    return buf


def main() -> None:
    if len(sys.argv) != 2:
        raise SystemExit("Usage: generate_icon.py <output.png>")
    size = 1024
    rgba = render_icon(size)
    write_png(sys.argv[1], size, size, rgba)


if __name__ == "__main__":
    main()
