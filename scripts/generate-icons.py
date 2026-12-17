#!/usr/bin/env python3
"""Generate Echo Notes app icons without external image libraries."""

import math
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
ICONS = os.path.join(ROOT, "src-tauri", "icons")


def clamp(v, lo=0.0, hi=1.0):
    return max(lo, min(hi, v))


def blend(buf, i, r, g, b, a):
    """Composite straight-alpha (r,g,b,a) over pixel i in a flat RGBA buffer."""
    a = clamp(a)
    if a <= 0:
        return
    da = buf[i + 3]
    oa = a + da * (1.0 - a)
    if oa <= 0:
        return
    k = da * (1.0 - a)
    buf[i] = (r * a + buf[i] * k) / oa
    buf[i + 1] = (g * a + buf[i + 1] * k) / oa
    buf[i + 2] = (b * a + buf[i + 2] * k) / oa
    buf[i + 3] = oa


def rounded_rect(buf, w, h, x0, y0, x1, y1, radius, color, alpha=1.0):
    for y in range(max(0, int(y0)), min(h, int(math.ceil(y1)))):
        for x in range(max(0, int(x0)), min(w, int(math.ceil(x1)))):
            cx = clamp(x + 0.5, x0 + radius, x1 - radius)
            cy = clamp(y + 0.5, y0 + radius, y1 - radius)
            dx = x + 0.5 - cx
            dy = y + 0.5 - cy
            if dx * dx + dy * dy <= radius * radius + 0.01:
                blend(buf, (y * w + x) * 4, color[0], color[1], color[2], alpha)


def vertical_gradient_rect(buf, w, h, x0, y0, x1, y1, radius, top, bottom):
    for y in range(max(0, int(y0)), min(h, int(math.ceil(y1)))):
        t = clamp((y - y0) / max(1.0, y1 - y0))
        color = [top[i] + (bottom[i] - top[i]) * t for i in range(3)]
        for x in range(max(0, int(x0)), min(w, int(math.ceil(x1)))):
            cx = clamp(x + 0.5, x0 + radius, x1 - radius)
            cy = clamp(y + 0.5, y0 + radius, y1 - radius)
            dx = x + 0.5 - cx
            dy = y + 0.5 - cy
            if dx * dx + dy * dy <= radius * radius + 0.01:
                blend(buf, (y * w + x) * 4, color[0], color[1], color[2], 1.0)


def circle_glow(buf, w, h, cx, cy, radius, color, strength):
    for y in range(max(0, int(cy - radius)), min(h, int(cy + radius) + 1)):
        for x in range(max(0, int(cx - radius)), min(w, int(cx + radius) + 1)):
            dx = x + 0.5 - cx
            dy = y + 0.5 - cy
            d = math.sqrt(dx * dx + dy * dy)
            if d < radius:
                a = strength * (1.0 - d / radius) ** 2
                blend(buf, (y * w + x) * 4, color[0], color[1], color[2], a)


def render(size):
    ss = 4 if size <= 256 else 2
    w = h = size * ss
    buf = [0.0] * (w * h * 4)
    radius = w * 0.225
    vertical_gradient_rect(
        buf, w, h, 0, 0, w, h, radius, (0.115, 0.112, 0.20), (0.028, 0.028, 0.045)
    )
    # Soft indigo bloom behind the waveform.
    circle_glow(buf, w, h, w * 0.5, h * 0.52, w * 0.42, (0.32, 0.36, 0.95), 0.28)
    circle_glow(buf, w, h, w * 0.5, h * 0.50, w * 0.25, (0.55, 0.60, 1.0), 0.20)

    # Waveform bars.
    heights = [0.20, 0.38, 0.62, 0.38, 0.20]
    bar_w = w * 0.085
    gap = w * 0.048
    total = len(heights) * bar_w + (len(heights) - 1) * gap
    start_x = (w - total) / 2.0
    cy = h * 0.50
    for i, hf in enumerate(heights):
        x0 = start_x + i * (bar_w + gap)
        x1 = x0 + bar_w
        bh = h * hf
        y0 = cy - bh / 2.0
        y1 = cy + bh / 2.0
        t = i / (len(heights) - 1)
        color = [
            0.647 + (0.388 - 0.647) * t,
            0.706 + (0.400 - 0.706) * t,
            0.988 + (0.945 - 0.988) * t,
        ]
        rounded_rect(buf, w, h, x0, y0, x1, y1, bar_w / 2.0, color, 1.0)

    # Inner hairline border just inside the rounded edge.
    border = [0.56, 0.60, 0.98]
    for y in range(h):
        for x in range(w):
            cx = clamp(x + 0.5, radius, w - radius)
            cy2 = clamp(y + 0.5, radius, h - radius)
            dx = x + 0.5 - cx
            dy = y + 0.5 - cy2
            d = math.sqrt(dx * dx + dy * dy)
            if radius - 2.2 * ss <= d <= radius:
                blend(buf, (y * w + x) * 4, border[0], border[1], border[2], 0.16)

    # Box downsample to the target size.
    out = bytearray(size * size * 4)
    inv = 1.0 / (ss * ss)
    for y in range(size):
        for x in range(size):
            r = g = b = a = 0.0
            for sy in range(ss):
                base = ((y * ss + sy) * w + x * ss) * 4
                for sx in range(ss):
                    idx = base + sx * 4
                    r += buf[idx]
                    g += buf[idx + 1]
                    b += buf[idx + 2]
                    a += buf[idx + 3]
            o = (y * size + x) * 4
            out[o] = int(clamp(r * inv) * 255 + 0.5)
            out[o + 1] = int(clamp(g * inv) * 255 + 0.5)
            out[o + 2] = int(clamp(b * inv) * 255 + 0.5)
            out[o + 3] = int(clamp(a * inv) * 255 + 0.5)
    return bytes(out)


def png_bytes(rgba, size):
    raw = bytearray()
    stride = size * 4
    for y in range(size):
        raw.append(0)
        raw.extend(rgba[y * stride : (y + 1) * stride])

    def chunk(tag, data):
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", size, size, 8, 6, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


def ico_bytes(images):
    entries = []
    payload = bytearray()
    offset = 6 + 16 * len(images)
    for size, rgba in images:
        if size >= 256:
            data = png_bytes(rgba, size)
            entries.append((size, len(data), offset))
            payload.extend(data)
            offset += len(data)
        else:
            xor = bytearray()
            for y in range(size - 1, -1, -1):
                for x in range(size):
                    i = (y * size + x) * 4
                    xor.extend((rgba[i + 2], rgba[i + 1], rgba[i], rgba[i + 3]))
            and_mask = bytearray()
            row_bytes = ((size + 31) // 32) * 4
            for _ in range(size):
                and_mask.extend(b"\x00" * row_bytes)
            header = struct.pack(
                "<IiiHHIIiiII",
                40,
                size,
                size * 2,
                1,
                32,
                0,
                len(xor) + len(and_mask),
                0,
                0,
                0,
                0,
            )
            data = header + bytes(xor) + bytes(and_mask)
            entries.append((size, len(data), offset))
            payload.extend(data)
            offset += len(data)

    out = bytearray(struct.pack("<HHH", 0, 1, len(images)))
    for size, length, off in entries:
        dim = 0 if size >= 256 else size
        out.extend(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, length, off))
    out.extend(payload)
    return bytes(out)


def icns_bytes(images):
    entries = bytearray()
    for typ, size in ((b"ic08", 256), (b"ic09", 512)):
        data = png_bytes(images[size], size)
        entries.extend(typ + struct.pack(">I", len(data) + 8) + data)
    return b"icns" + struct.pack(">I", len(entries) + 8) + bytes(entries)


def main():
    os.makedirs(ICONS, exist_ok=True)
    sizes = [16, 24, 32, 48, 64, 128, 256, 512]
    images = {size: render(size) for size in sizes}

    for size in sizes:
        with open(os.path.join(ICONS, f"{size}x{size}.png"), "wb") as f:
            f.write(png_bytes(images[size], size))

    with open(os.path.join(ICONS, "32x32.png"), "wb") as f:
        f.write(png_bytes(images[32], 32))
    with open(os.path.join(ICONS, "128x128.png"), "wb") as f:
        f.write(png_bytes(images[128], 128))
    with open(os.path.join(ICONS, "128x128@2x.png"), "wb") as f:
        f.write(png_bytes(images[256], 256))
    with open(os.path.join(ICONS, "icon.png"), "wb") as f:
        f.write(png_bytes(images[512], 512))

    ico_sizes = [16, 24, 32, 48, 64, 128, 256]
    with open(os.path.join(ICONS, "icon.ico"), "wb") as f:
        f.write(ico_bytes([(s, images[s]) for s in ico_sizes]))

    with open(os.path.join(ICONS, "icon.icns"), "wb") as f:
        f.write(icns_bytes(images))

    print("Generated icons in", ICONS)


if __name__ == "__main__":
    main()
