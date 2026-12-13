"""Generate FloatPlay's multi-size crisp pixel-cat application icon (assets/icon.ico)."""

import argparse
import io
import os
import struct
from PIL import Image, ImageDraw

# Exact FloatPlay palette & CAT_PALETTE from src/assets/sprites.rs and src/ui/theme.rs
BG_COLOR = (0x15, 0x18, 0x22, 0xFF)   # Midnight Indigo (#151822)
RIM_COLOR = (0x2C, 0xE5, 0xC5, 0xFF)  # Signature Mint-Teal (#2CE5C5)

PALETTE = {
    ".": (0, 0, 0, 0),
    "G": (0xFF, 0x9F, 0x43, 0xFF),  # warm ginger coat
    "D": (0xD9, 0x6B, 0x27, 0xFF),  # deeper ginger tabby stripes
    "C": (0xFF, 0xF0, 0xD6, 0xFF),  # cream belly / paws / muzzle / tail tip
    "P": (0xFF, 0x8F, 0xAB, 0xFF),  # pink inner ear & nose
    "M": (0x2C, 0xE5, 0xC5, 0xFF),  # Mint-Teal scarf
    "T": (0x18, 0xB5, 0x9B, 0xFF),  # deeper teal scarf fold
    "W": (0xFF, 0xFF, 0xFF, 0xFF),  # eye white
    "K": (0x10, 0x1B, 0x24, 0xFF),  # eye pupil
    "Y": (0xFF, 0xE0, 0x66, 0xFF),  # golden collar bell
}

# Exact full-body CAT_IDLE trimmed to cols 1..=16 (16px wide) and rows 0..=14 (15px tall)
CAT_IDLE_16X15 = [
    ".......DG....DG.",
    ".......DPG..DPG.",
    ".......GGGGGGGG.",
    "......GDDGGGGDGG",
    "......GGGGGGWKGG",
    "......GGGGGCWKCG",
    "CC.....GGGGCCCP.",
    "G.....TMMMMMTM..",
    "DG...TGGMMYMM...",
    ".G...GGGGGGGG...",
    ".GGGGGGGCCCGG...",
    "..GGGGGGCCCGG...",
    "...GGGGGGGG.....",
    "...GG....GG.....",
    "...CC....CC.....",
]

# Dedicated crisp 22x20 full-body cat for 32x32 icon (no fractional scaling)
CAT_32_22X20 = [
    "..........DG.....DG...",
    "..........DPG...DPG...",
    ".........GDDGGGGGDGG..",
    ".........GDDGGGGDDGG..",
    ".........GGGGGGGWKGG..",
    ".........GGGGGGCWKCG..",
    ".........GGGGGGCWKCG..",
    ".CC......GGGGGGCCCCP..",
    ".GG.......GGGGGGCCC...",
    ".DG.....TMMMMMMMTM....",
    "..G....TTGGGMMYYMM....",
    "..GG...GGGGGGGGGGG....",
    "..GGGGGGGGGGCCCCGG....",
    "...GGGGGGGGGCCCCGG....",
    "...GGGGGGGGGCCCCGG....",
    "....GGGGGGGGCCCCG.....",
    ".....GGGGGGGGGGG......",
    ".....GGG.....GGG......",
    ".....GCC.....GCC......",
    "......CC......CC......",
]

# Dedicated crisp 12x11 full-body cat for 16x16 icon
CAT_16_12X11 = [
    "....DG..DG..",
    "....DPGGDPG.",
    "...GDDGGGGGG",
    "...GGGGGWKGG",
    "C..GGGGCWKCP",
    "GG.TTMMMMMT.",
    ".G.GGGGMMYG.",
    ".GGGGGGCCCG.",
    "..GGGGGCCCG.",
    "...GG....GG.",
    "...CC....CC.",
]


def _sdf_rounded_box(px: float, py: float, cx: float, cy: float, bx: float, by: float, r: float) -> float:
    """Signed distance to rounded box (negative inside, positive outside)."""
    qx = abs(px - cx) - (bx - r)
    qy = abs(py - cy) - (by - r)
    dx = max(qx, 0.0)
    dy = max(qy, 0.0)
    return (dx * dx + dy * dy) ** 0.5 + min(max(qx, qy), 0.0) - r


def make_badge(size: int, inset: int, radius: float, rim: float, supersample: int = 4) -> Image.Image:
    """Render a crisp Midnight Indigo rounded-square badge with Mint-Teal rim."""
    img = Image.new("RGBA", (size, size), (0, 0, 0, 0))
    px_buf = img.load()
    cx = size / 2.0
    cy = size / 2.0
    bx = (size - 2 * inset) / 2.0
    by = (size - 2 * inset) / 2.0
    n_samples = supersample * supersample

    for y in range(size):
        for x in range(size):
            r_sum = g_sum = b_sum = a_sum = 0.0
            for sy in range(supersample):
                py = y + (sy + 0.5) / supersample
                for sx in range(supersample):
                    px = x + (sx + 0.5) / supersample
                    d = _sdf_rounded_box(px, py, cx, cy, bx, by, radius)
                    if d <= -rim:
                        c = BG_COLOR
                    elif d <= 0.0:
                        c = RIM_COLOR
                    else:
                        continue
                    r_sum += c[0]
                    g_sum += c[1]
                    b_sum += c[2]
                    a_sum += c[3]
            if a_sum > 0.0:
                ri = int(round(r_sum / a_sum * 255.0))
                gi = int(round(g_sum / a_sum * 255.0))
                bi = int(round(b_sum / a_sum * 255.0))
                ai = int(round(a_sum / n_samples))
                px_buf[x, y] = (ri, gi, bi, ai)
    return img


def draw_sprite(img: Image.Image, rows: list[str], ox: int, oy: int, scale: int) -> None:
    """Stamp pixel-art sprite onto `img` with exact integer scaling."""
    px_buf = img.load()
    for r, row in enumerate(rows):
        for c, ch in enumerate(row):
            rgba = PALETTE.get(ch, (0, 0, 0, 0))
            if rgba[3] == 0:
                continue
            x0 = ox + c * scale
            y0 = oy + r * scale
            for dy in range(scale):
                for dx in range(scale):
                    px_buf[x0 + dx, y0 + dy] = rgba


def validate_sprites() -> None:
    for name, rows, w, h in [
        ("CAT_IDLE_16X15", CAT_IDLE_16X15, 16, 15),
        ("CAT_32_22X20", CAT_32_22X20, 22, 20),
        ("CAT_16_12X11", CAT_16_12X11, 12, 11),
    ]:
        assert len(rows) == h, f"{name} height {len(rows)} != {h}"
        for idx, row in enumerate(rows):
            assert len(row) == w, f"{name} row {idx} len {len(row)} != {w}"


def render_size(spec: tuple) -> Image.Image:
    size, inset, radius, rim, rows, ox, oy, scale = spec
    img = make_badge(size, inset, radius, rim, supersample=4)
    draw_sprite(img, rows, ox, oy, scale)
    return img


def encode_dib_32(img: Image.Image) -> bytes:
    """Encode 32-bit bottom-up BGRA BITMAPINFOHEADER + XOR + 1-bit AND mask for .ico."""
    w, h = img.size
    rgba = img.tobytes("raw", "RGBA")
    xor_rows = bytearray()
    and_stride = ((w + 31) // 32) * 4
    and_rows = bytearray()

    for y in range(h - 1, -1, -1):
        row_off = y * w * 4
        and_row = bytearray(and_stride)
        for x in range(w):
            i = row_off + x * 4
            r, g, b, a = rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]
            if a == 0:
                xor_rows.extend((0, 0, 0, 0))
            else:
                xor_rows.extend((b, g, r, a))
            if a < 128:
                and_row[x // 8] |= 1 << (7 - (x % 8))
        and_rows.extend(and_row)

    header = struct.pack(
        "<IIIHHIIIIII",
        40,                  # biSize
        w,                   # biWidth
        h * 2,               # biHeight (XOR + AND)
        1,                   # biPlanes
        32,                  # biBitCount
        0,                   # biCompression (BI_RGB)
        len(xor_rows) + len(and_rows),  # biSizeImage
        0, 0, 0, 0,
    )
    return header + bytes(xor_rows) + bytes(and_rows)


def encode_png(img: Image.Image) -> bytes:
    buf = io.BytesIO()
    img.save(buf, format="PNG", optimize=True)
    return buf.getvalue()


def pack_ico(images: list[Image.Image], out_path: str) -> None:
    """Write a valid multi-size Windows .ico directly without Pillow deduplication bugs."""
    entries = []
    payloads = []
    for img in images:
        w, h = img.size
        assert w == h
        if w >= 256:
            data = encode_png(img)
        else:
            data = encode_dib_32(img)
        entries.append((w, h, len(data)))
        payloads.append(data)

    offset = 6 + 16 * len(entries)
    out = bytearray()
    out.extend(struct.pack("<HHH", 0, 1, len(entries)))
    for (w, h, sz) in entries:
        bw = 0 if w >= 256 else w
        bh = 0 if h >= 256 else h
        out.extend(struct.pack("<BBBBHHII", bw, bh, 0, 0, 1, 32, sz, offset))
        offset += sz
    for data in payloads:
        out.extend(data)

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    with open(out_path, "wb") as f:
        f.write(out)


def make_contact_sheet(images: list[Image.Image], out_path: str) -> None:
    """Create a dark-background contact sheet of all icon sizes scaled cleanly via NEAREST."""
    cell_w = 160
    cell_h = 190
    cols = len(images)
    sheet = Image.new("RGBA", (cols * cell_w + 24, cell_h + 24), (0x1B, 0x1E, 0x28, 0xFF))
    draw = ImageDraw.Draw(sheet)

    for idx, img in enumerate(images):
        s = img.size[0]
        target = min(128, max(64, s))
        disp = img if s == target else img.resize((target, target), Image.Resampling.NEAREST)
        cx = 12 + idx * cell_w + cell_w // 2
        cy = 12 + 86
        x0 = cx - target // 2
        y0 = cy - target // 2
        sheet.alpha_composite(disp, (x0, y0))
        draw.text((cx - 22, 168), f"{s}x{s}", fill=(0xF0, 0xF3, 0xFA, 0xFF))

    os.makedirs(os.path.dirname(out_path), exist_ok=True)
    sheet.save(out_path, format="PNG")


def main() -> None:
    parser = argparse.ArgumentParser(description="Generate FloatPlay application icon.")
    parser.add_argument(
        "--preview-dir",
        default=None,
        help="Optional directory for PNG preview and contact sheet output.",
    )
    args = parser.parse_args()

    validate_sprites()
    # Ordered small -> large: (size, inset, radius, rim, sprite_rows, ox, oy, scale)
    specs = [
        (16,  0,  4.0, 1.0, CAT_16_12X11,   2,  3, 1),
        (24,  1,  5.0, 1.0, CAT_IDLE_16X15, 4,  5, 1),
        (32,  1,  7.0, 1.0, CAT_32_22X20,   5,  6, 1),
        (48,  2,  9.0, 2.0, CAT_IDLE_16X15, 8,  9, 2),
        (64,  3, 12.0, 2.0, CAT_IDLE_16X15, 8, 10, 3),
        (128, 6, 24.0, 3.0, CAT_IDLE_16X15, 16, 19, 6),
        (256, 12, 48.0, 6.0, CAT_IDLE_16X15, 40, 46, 11),
    ]
    images = [render_size(sp) for sp in specs]

    repo_root = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
    ico_path = os.path.join(repo_root, "assets", "icon.ico")
    pack_ico(images, ico_path)

    if args.preview_dir:
        os.makedirs(args.preview_dir, exist_ok=True)
        brand_png = os.path.join(args.preview_dir, "brand_icon.png")
        sheet_png = os.path.join(args.preview_dir, "icon_contact_sheet.png")
        images[-1].save(brand_png, format="PNG")
        make_contact_sheet(images, sheet_png)
        print(f"Wrote {ico_path} ({os.path.getsize(ico_path)} bytes), preview {brand_png}, sheet {sheet_png}")
    else:
        print(f"Wrote {ico_path} ({os.path.getsize(ico_path)} bytes)")


if __name__ == "__main__":
    main()
