#!/usr/bin/env python3
# Colima Desk's own: written for the README and website pictures (MIT).
"""Place an app window picture on a background (a picture, such as a macOS wallpaper read on the Mac, or a soft brand gradient), for the README and the website.

A Mac capture (screencapture -l, with its shadow) keeps its own rounded corners and shadow. A flat capture (Linux, or -o) gets rounded
corners and a shadow drawn here. Optional caption pill above the window. Output width fixed (default 2400 px).
"""
import argparse
from PIL import Image, ImageDraw, ImageFilter, ImageFont

THEMES = {
    # (top-left, bottom-right, glow 1, glow 2, caption fill, caption text)
    "light": ((222, 242, 235), (214, 228, 247), (120, 205, 178, 150), (150, 185, 245, 130), (255, 255, 255, 150), (20, 40, 38)),
    "dark": ((10, 34, 34), (16, 22, 52), (20, 120, 100, 140), (60, 70, 170, 120), (255, 255, 255, 40), (240, 248, 246)),
}

def gradient(w, h, a, b):
    g = Image.new("RGB", (w, h))
    px = g.load()
    for y in range(h):
        for x in range(0, w, 1):
            t = (x / w + y / h) / 2
            px[x, y] = tuple(int(a[i] + (b[i] - a[i]) * t) for i in range(3))
    return g

def glow(size, center, radius, color):
    layer = Image.new("RGBA", size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    cx, cy = center
    d.ellipse((cx - radius, cy - radius, cx + radius, cy + radius), fill=color)
    return layer.filter(ImageFilter.GaussianBlur(radius * 0.6))

def has_shadow(img):
    if img.mode != "RGBA":
        return False
    return img.getpixel((0, 0))[3] == 0 and img.getpixel((img.width // 2, 2))[3] < 255

def frame_flat(img, radius, scale):
    img = img.convert("RGBA")
    mask = Image.new("L", img.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, img.width - 1, img.height - 1), radius, fill=255)
    img.putalpha(mask)
    pad = int(110 * scale)
    out = Image.new("RGBA", (img.width + 2 * pad, img.height + 2 * pad), (0, 0, 0, 0))
    sh = Image.new("RGBA", out.size, (0, 0, 0, 0))
    ImageDraw.Draw(sh).rounded_rectangle((pad, pad + int(18 * scale), pad + img.width, pad + img.height + int(18 * scale)), radius, fill=(0, 0, 0, 95))
    out = Image.alpha_composite(out, sh.filter(ImageFilter.GaussianBlur(30 * scale)))
    # hairline border, like a real window
    border = Image.new("RGBA", img.size, (0, 0, 0, 0))
    ImageDraw.Draw(border).rounded_rectangle((0, 0, img.width - 1, img.height - 1), radius, outline=(0, 0, 0, 50), width=max(1, int(scale)))
    out.alpha_composite(Image.alpha_composite(img, border), (pad, pad))
    return out

def main():
    p = argparse.ArgumentParser()
    p.add_argument("input")
    p.add_argument("output")
    p.add_argument("--theme", choices=THEMES, default="light")
    p.add_argument("--caption")
    p.add_argument("--width", type=int, default=2400)
    p.add_argument("--font", default="crates/castle_kit/assets/fonts/Inter-SemiBold.ttf")
    p.add_argument("--background", help="a picture for the background (cover-cropped) instead of the gradient")
    p.add_argument("--margin", type=float, default=0.06, help="side margin as a share of the width")
    a = p.parse_args()

    win = Image.open(a.input).convert("RGBA")
    scale = win.width / 1400
    if not has_shadow(win):
        win = frame_flat(win, int(16 * scale), scale)

    W = a.width
    bbox = win.getchannel("A").point(lambda v: 255 if v > 200 else 0).getbbox()  # the window itself, without its shadow
    inner = int(W * (1 - 2 * a.margin))
    k = inner / (bbox[2] - bbox[0])
    win = win.resize((int(win.width * k), int(win.height * k)), Image.LANCZOS)
    bx, by = int(bbox[0] * k), int(bbox[1] * k)
    bh = int((bbox[3] - bbox[1]) * k)
    top = int(W * 0.045)
    cap_h = 0
    tl, br, g1, g2, cap_fill, cap_text = THEMES[a.theme]
    font = None
    if a.caption:
        font = ImageFont.truetype(a.font, int(W * 0.0155))
        cap_h = int(W * 0.06)
    H = top + cap_h + bh + int(W * 0.055)
    bg = gradient(W // 4, H // 4, tl, br).resize((W, H), Image.BICUBIC).convert("RGBA")
    bg = Image.alpha_composite(bg, glow((W, H), (int(W * 0.18), int(H * 0.15)), int(W * 0.28), g1))
    bg = Image.alpha_composite(bg, glow((W, H), (int(W * 0.85), int(H * 0.9)), int(W * 0.3), g2))
    if a.background:
        pic = Image.open(a.background).convert("RGB")
        k2 = max(W / pic.width, H / pic.height)
        pic = pic.resize((int(pic.width * k2) + 1, int(pic.height * k2) + 1), Image.LANCZOS)
        x0, y0 = (pic.width - W) // 2, (pic.height - H) // 2
        bg = pic.crop((x0, y0, x0 + W, y0 + H)).convert("RGBA")
        if a.theme == "light":
            cap_fill, cap_text = (255, 255, 255, 170), (20, 30, 40)
        else:
            cap_fill, cap_text = (18, 22, 30, 185), (245, 248, 250)
    if a.caption:
        d = ImageDraw.Draw(bg)
        tw = d.textlength(a.caption, font=font)
        ph, pw = int(W * 0.032), int(tw + W * 0.04)
        x0, y0 = (W - pw) // 2, top
        # frosted glass under the pill, so the words read on a busy wallpaper
        box = (x0, y0, x0 + pw, y0 + ph)
        m = Image.new("L", bg.size, 0)
        ImageDraw.Draw(m).rounded_rectangle(box, ph // 2, fill=255)
        bg = Image.composite(bg.filter(ImageFilter.GaussianBlur(W * 0.012)), bg, m)
        pill = Image.new("RGBA", bg.size, (0, 0, 0, 0))
        ImageDraw.Draw(pill).rounded_rectangle((x0, y0, x0 + pw, y0 + ph), ph // 2, fill=cap_fill, outline=(255, 255, 255, 90), width=2)
        bg = Image.alpha_composite(bg, pill)
        ImageDraw.Draw(bg).text((W // 2, y0 + ph // 2), a.caption, font=font, fill=cap_text, anchor="mm")
    y = top + cap_h if a.caption else int(W * 0.055)
    if not a.caption:
        H = y + bh + int(W * 0.055)
    layer = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    layer.paste(win, (int(W * a.margin) - bx, y - by), win)
    bg = bg.crop((0, 0, W, H)) if bg.height >= H else bg.resize((W, H))
    bg = Image.alpha_composite(bg, layer)
    bg.convert("RGB").save(a.output, optimize=True)

if __name__ == "__main__":
    main()
