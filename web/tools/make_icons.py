#!/usr/bin/env python3
"""Génère les icônes de la PWA dans web/static/icons, sans dépendance externe.

Dessin : trois tétrominos imbriqués sur fond sombre. Rendu en suréchantillonnage
puis réduit, pour des bords lisses.
"""
import struct
import sys
import zlib
from pathlib import Path

SS = 3  # facteur de suréchantillonnage
BG_TOP, BG_BOTTOM = (28, 33, 56), (11, 13, 20)
PURPLE, ORANGE, CYAN = (192, 132, 252), (251, 146, 60), (34, 211, 238)
# Mosaïque 4 × 3 : un T, un L et un T couché.
PIECES = [
    (PURPLE, [(0, 0), (1, 0), (2, 0), (1, 1)]),
    (ORANGE, [(0, 1), (0, 2), (1, 2), (2, 2)]),
    (CYAN, [(3, 0), (3, 1), (3, 2), (2, 1)]),
]


def mix(a, b, t):
    return tuple(round(x + (y - x) * t) for x, y in zip(a, b))


def fill_rrect(rows, x0, y0, x1, y1, radius, color_at):
    """Remplit un rectangle arrondi ; `color_at(t)` donne la couleur de haut (0) en bas (1)."""
    x0, y0, x1, y1 = round(x0), round(y0), round(x1), round(y1)
    for y in range(max(y0, 0), min(y1, len(rows))):
        dy = min(y - y0, y1 - 1 - y) + 0.5
        inset = 0
        if dy < radius:
            inset = radius - (radius * radius - (radius - dy) ** 2) ** 0.5
        a, b = round(x0 + inset), round(x1 - inset)
        if b > a:
            rgba = bytes(color_at((y - y0) / max(1, y1 - y0 - 1))) + b"\xff"
            rows[y][a * 4:b * 4] = rgba * (b - a)


def render(size, corner, cell):
    big = size * SS
    rows = [bytearray(big * 4) for _ in range(big)]
    fill_rrect(rows, 0, 0, big, big, corner * big, lambda t: mix(BG_TOP, BG_BOTTOM, t))

    c = cell * big
    ox, oy = (big - 4 * c) / 2, (big - 3 * c) / 2
    pad = c * 0.06
    for color, cells in PIECES:
        light, dark = mix(color, (255, 255, 255), 0.3), mix(color, (0, 0, 0), 0.3)
        for cx, cy in cells:
            x, y = ox + cx * c, oy + cy * c
            fill_rrect(rows, x + pad, y + pad, x + c - pad, y + c - pad, c * 0.2,
                       lambda t: mix(light, dark, t))
            shine = mix(light, (255, 255, 255), 0.35)
            fill_rrect(rows, x + c * 0.2, y + c * 0.15, x + c * 0.8, y + c * 0.28, c * 0.06,
                       lambda t: shine)

    # Réduction par moyenne, en alpha prémultiplié pour ne pas assombrir les bords.
    out = []
    for y in range(size):
        line = bytearray()
        block = rows[y * SS:(y + 1) * SS]
        for x in range(size):
            r = g = b = a = 0
            for row in block:
                for i in range(x * SS * 4, (x + 1) * SS * 4, 4):
                    alpha = row[i + 3]
                    r += row[i] * alpha
                    g += row[i + 1] * alpha
                    b += row[i + 2] * alpha
                    a += alpha
            if a:
                line += bytes((r // a, g // a, b // a, a // (SS * SS)))
            else:
                line += b"\0\0\0\0"
        out.append(bytes(line))
    return out


def write_png(path, rows):
    size = len(rows)

    def chunk(kind, data):
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    raw = b"".join(b"\0" + row for row in rows)
    png = (b"\x89PNG\r\n\x1a\n"
           + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
           + chunk(b"IDAT", zlib.compress(raw, 9))
           + chunk(b"IEND", b""))
    path.write_bytes(png)
    print(f"{path.name}: {size}×{size}, {len(png)} octets")


def main():
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path(__file__).resolve().parent.parent / "static" / "icons"
    out.mkdir(parents=True, exist_ok=True)
    # Icônes classiques : coins arrondis transparents.
    write_png(out / "icon-192.png", render(192, 0.22, 0.17))
    write_png(out / "icon-512.png", render(512, 0.22, 0.17))
    # Plein cadre : le système découpe lui-même la forme (zone sûre au centre).
    write_png(out / "maskable-512.png", render(512, 0, 0.145))
    write_png(out / "apple-touch-icon.png", render(180, 0, 0.17))


if __name__ == "__main__":
    main()
