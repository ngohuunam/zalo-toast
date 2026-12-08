#!/usr/bin/env python3
"""Generate original Zalo Toast artwork; Python stdlib only, no external assets.

A white Z in a violet toast/chat tile with an amber notification dot.
Each ICO image is a bottom-up 32-bit BGRA DIB with an AND transparency mask.
Run from any directory; output is always beside this script.
"""
from pathlib import Path
import math
import struct

SIZES = (16, 32, 48, 256)


def polygon(x, y, points):
    inside = False
    j = len(points) - 1
    for i, (xi, yi) in enumerate(points):
        xj, yj = points[j]
        if (yi > y) != (yj > y) and x < (xj - xi) * (y - yi) / (yj - yi) + xi:
            inside = not inside
        j = i
    return inside


def pixel(x, y):
    # Rounded-square toast tile, with a small chat tail at its lower right.
    dx, dy = max(abs(x - .49) - .29, 0), max(abs(y - .46) - .29, 0)
    tile = dx * dx + dy * dy <= .13 ** 2
    tail = polygon(x, y, ((.57, .76), (.81, .91), (.79, .64)))
    if not (tile or tail):
        return (0, 0, 0, 0)
    color = (int(79 + 28 * (1 - y)), int(42 + 17 * (1 - y)), int(157 + 38 * (1 - y)), 255)
    if polygon(x, y, ((.25, .25), (.72, .25), (.72, .36), (.43, .61), (.72, .61), (.72, .72), (.25, .72), (.25, .61), (.54, .36), (.25, .36))):
        color = (255, 255, 255, 255)
    if math.hypot(x - .79, y - .20) < .13:
        color = (52, 28, 100, 255)
    if math.hypot(x - .79, y - .20) < .092:
        color = (255, 194, 73, 255)
    return color


def dib(size):
    scale = 4
    rgba = []
    for y in range(size):
        row = []
        for x in range(size):
            samples = [pixel((x + (sx + .5) / scale) / size,
                             (y + (sy + .5) / scale) / size)
                       for sy in range(scale) for sx in range(scale)]
            alpha = sum(p[3] for p in samples)
            rgb = [round(sum(p[c] * p[3] for p in samples) / alpha) if alpha else 0
                   for c in range(3)]
            row.append((*rgb, round(alpha / len(samples))))
        rgba.append(row)
    xor = bytes(c for row in reversed(rgba) for r, g, b, a in row for c in (b, g, r, a))
    stride = ((size + 31) // 32) * 4
    mask = bytearray()
    for row in reversed(rgba):
        bits = bytearray(stride)
        for x, (_, _, _, a) in enumerate(row):
            if a == 0:
                bits[x // 8] |= 0x80 >> (x % 8)
        mask.extend(bits)
    return struct.pack('<IiiHHIIiiII', 40, size, size * 2, 1, 32, 0, len(xor), 0, 0, 0, 0) + xor + mask


def main():
    images = [(size, dib(size)) for size in SIZES]
    offset = 6 + 16 * len(images)
    directory = bytearray(struct.pack('<HHH', 0, 1, len(images)))
    for size, image in images:
        directory.extend(struct.pack('<BBBBHHII', size % 256, size % 256, 0, 0, 1, 32, len(image), offset))
        offset += len(image)
    output = Path(__file__).with_name('zalo-toast.ico')
    output.write_bytes(directory + b''.join(image for _, image in images))
    print(f'{output}: {output.stat().st_size} bytes')
    for size, image in images:
        print(f'{size}x{size}: {len(image)} DIB bytes')


if __name__ == '__main__':
    main()
