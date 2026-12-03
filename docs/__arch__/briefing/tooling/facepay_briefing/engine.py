import math
import os
import subprocess
from functools import lru_cache

from PIL import Image, ImageChops, ImageDraw, ImageFilter, ImageFont

from .paths import FONTS_DIR

OUT_W, OUT_H = 1920, 1080
DW, DH = 1920, 1080
WS = 1.25
SS = 2
FPS = 30

BG0 = (10, 14, 15)
BG1 = (17, 23, 26)
BG2 = (24, 33, 37)
BG3 = (30, 41, 46)
LINE = (38, 52, 58)
WIRE = (44, 62, 68)
TEXT = (233, 239, 236)
MUTED = (143, 161, 155)
DIM = (96, 112, 107)
JADE = (47, 215, 161)
AMBER = (245, 181, 68)
CORAL = (255, 106, 92)
CYAN = (76, 201, 224)
BONE = (214, 224, 220)
GREEN = JADE

if os.environ.get("ANIM_PALETTE") == "navy":
    BG0 = (8, 9, 28)
    BG1 = (15, 16, 46)
    BG2 = (23, 25, 66)
    BG3 = (31, 34, 86)
    LINE = (44, 49, 104)
    WIRE = (50, 58, 118)
    TEXT = (238, 240, 250)
    MUTED = (152, 160, 200)
    DIM = (100, 107, 152)
    JADE = (122, 168, 255)
    AMBER = (246, 196, 72)
    CORAL = (255, 98, 112)
    CYAN = (108, 204, 255)
    BONE = (214, 220, 242)
    GREEN = (64, 220, 152)

FONT_DIR = FONTS_DIR
FONTS = {
    "regular": "segoeui.ttf",
    "semibold": "seguisb.ttf",
    "bold": "segoeuib.ttf",
    "light": "segoeuil.ttf",
    "semilight": "segoeuisl.ttf",
}

@lru_cache(maxsize=None)
def font(kind, px):
    return ImageFont.truetype(FONT_DIR + FONTS[kind], max(1, int(round(px))))

def mix(a, b, t):
    t = max(0.0, min(1.0, t))
    return tuple(int(round(a[i] + (b[i] - a[i]) * t)) for i in range(3))

def clamp(v, lo=0.0, hi=1.0):
    return max(lo, min(hi, v))

def smooth(t):
    t = clamp(t)
    return t * t * (3 - 2 * t)

def ease_in_out(t):
    t = clamp(t)
    return 0.5 - 0.5 * math.cos(math.pi * t)

def ease_out(t):
    t = clamp(t)
    return 1 - (1 - t) ** 3

def window(t, t0, t1, fade_in=0.35, fade_out=0.35):
    if t < t0 or t > t1 + fade_out:
        return 0.0
    a = smooth((t - t0) / fade_in) if fade_in > 0 else 1.0
    if t > t1:
        a *= 1 - smooth((t - t1) / fade_out)
    return a

class Sprite:
    def __init__(self, rgba):
        self.rgb = rgba.convert("RGB")
        self.alpha = rgba.getchannel("A")
        self.w, self.h = rgba.size
        self._levels = {}

    def mask(self, a):
        level = int(round(clamp(a) * 48))
        if level not in self._levels:
            if level == 48:
                self._levels[level] = self.alpha
            else:
                k = level / 48
                self._levels[level] = self.alpha.point(lambda v: int(v * k))
        return self._levels[level]

    def paste(self, frame, x, y, a=1.0):
        if a <= 0.004:
            return
        frame.paste(self.rgb, (int(round(x)), int(round(y))), self.mask(a))

    def paste_center(self, frame, cx, cy, a=1.0):
        self.paste(frame, cx - self.w / 2, cy - self.h / 2, a)

class Canvas:
    """Draws in design units on a supersampled RGBA image; `finish` returns it at world scale."""

    def __init__(self, w, h, scale=WS, fill=(0, 0, 0, 0)):
        self.scale = scale
        self.k = scale * SS
        self.w, self.h = w, h
        self.img = Image.new("RGBA", (max(1, int(round(w * self.k))), max(1, int(round(h * self.k)))), fill)
        self.draw = ImageDraw.Draw(self.img)

    def p(self, v):
        return v * self.k

    def box(self, x, y, w, h):
        return [self.p(x), self.p(y), self.p(x + w), self.p(y + h)]

    def rrect(self, x, y, w, h, r, fill=None, outline=None, width=1.0):
        self.draw.rounded_rectangle(
            self.box(x, y, w, h),
            radius=self.p(r),
            fill=fill,
            outline=outline,
            width=max(1, int(round(self.p(width)))) if outline else 0,
        )

    def ellipse(self, x, y, w, h, fill=None, outline=None, width=1.0):
        self.draw.ellipse(
            self.box(x, y, w, h),
            fill=fill,
            outline=outline,
            width=max(1, int(round(self.p(width)))) if outline else 0,
        )

    def line(self, pts, fill, width=1.0):
        self.draw.line([(self.p(x), self.p(y)) for x, y in pts], fill=fill, width=max(1, int(round(self.p(width)))), joint="curve")

    def text(self, x, y, s, kind, size, fill, anchor="la"):
        self.draw.text((self.p(x), self.p(y)), s, font=font(kind, self.p(size)), fill=fill, anchor=anchor)

    def text_width(self, s, kind, size):
        f = font(kind, self.p(size))
        return f.getlength(s) / self.k

    def check(self, x, y, size, fill, width=2.2):
        pts = [(x, y + size * 0.55), (x + size * 0.38, y + size * 0.9), (x + size, y + size * 0.12)]
        self.line(pts, fill, width)

    def finish(self):
        out = self.img.resize(
            (max(1, int(round(self.w * self.scale))), max(1, int(round(self.h * self.scale)))),
            Image.LANCZOS,
        )
        return out

def glow_sprite(w, h, r, color, spread=26, strength=150, cutout=True):
    pad = spread * 2
    c = Canvas(w + pad * 2, h + pad * 2)
    m = Image.new("L", c.img.size, 0)
    d = ImageDraw.Draw(m)
    d.rounded_rectangle(c.box(pad, pad, w, h), radius=c.p(r), fill=strength)
    m = m.filter(ImageFilter.GaussianBlur(c.p(spread) / 2.2))
    if cutout:
        inner = Image.new("L", c.img.size, 0)
        ImageDraw.Draw(inner).rounded_rectangle(c.box(pad + 2, pad + 2, w - 4, h - 4), radius=c.p(r), fill=255)
        m = ImageChops.subtract(m, inner)
    img = Image.new("RGBA", c.img.size, color + (0,))
    img.putalpha(m)
    c.img = img
    return Sprite(c.finish()), pad

def dot_sprite(radius, color, glow=0, glow_strength=170, core=None):
    pad = max(glow * 2, 2)
    size = radius * 2 + pad * 2
    c = Canvas(size, size)
    if glow:
        m = Image.new("L", c.img.size, 0)
        d = ImageDraw.Draw(m)
        g = radius + glow * 0.35
        d.ellipse(c.box(size / 2 - g, size / 2 - g, g * 2, g * 2), fill=glow_strength)
        m = m.filter(ImageFilter.GaussianBlur(c.p(glow) / 2.0))
        layer = Image.new("RGBA", c.img.size, color + (0,))
        layer.putalpha(m)
        c.img = Image.alpha_composite(c.img, layer)
        c.draw = ImageDraw.Draw(c.img)
    c.ellipse(size / 2 - radius, size / 2 - radius, radius * 2, radius * 2, fill=color + (255,))
    if core:
        cr = radius * 0.5
        c.ellipse(size / 2 - cr, size / 2 - cr, cr * 2, cr * 2, fill=core + (255,))
    return Sprite(c.finish())

def square_sprite(side, color, rim, glow=0):
    pad = max(glow * 2, 2)
    size = side + pad * 2
    c = Canvas(size, size)
    if glow:
        m = Image.new("L", c.img.size, 0)
        ImageDraw.Draw(m).rounded_rectangle(c.box(pad - 3, pad - 3, side + 6, side + 6), radius=c.p(6), fill=150)
        m = m.filter(ImageFilter.GaussianBlur(c.p(glow) / 2.0))
        layer = Image.new("RGBA", c.img.size, rim + (0,))
        layer.putalpha(m)
        c.img = Image.alpha_composite(c.img, layer)
        c.draw = ImageDraw.Draw(c.img)
    c.rrect(pad, pad, side, side, 4, fill=color + (255,), outline=rim + (255,), width=2)
    c.rrect(pad + side * 0.28, pad + side * 0.18, side * 0.44, side * 0.5, 3, fill=rim + (200,))
    return Sprite(c.finish())

def pill_sprite(label, color, kind="semibold", size=17, fg=None, bg=None, check=False, cross=False, pad_x=14, h=34, border_alpha=150, fill_alpha=40):
    fg = fg or color
    probe = Canvas(10, 10)
    tw = probe.text_width(label, kind, size)
    icon = 22 if (check or cross) else 0
    w = tw + pad_x * 2 + icon
    c = Canvas(w, h)
    fill = (bg or mix(BG1, color, fill_alpha / 255)) + (236,)
    c.rrect(0.5, 0.5, w - 1, h - 1, h / 2, fill=fill, outline=color + (border_alpha,), width=1.4)
    x = pad_x
    if check:
        c.check(x, h / 2 - 6, 13, color, 2.4)
        x += icon
    if cross:
        s = 10
        cx, cy = x + 5, h / 2
        c.line([(cx - s / 2, cy - s / 2), (cx + s / 2, cy + s / 2)], color, 2.4)
        c.line([(cx - s / 2, cy + s / 2), (cx + s / 2, cy - s / 2)], color, 2.4)
        x += icon
    c.text(x, h / 2, label, kind, size, fg + (255,), anchor="lm")
    return Sprite(c.finish())

def ring(draw, cx, cy, r, color, width, scale=WS):
    if r <= 0:
        return
    draw.ellipse(
        [(cx - r) * scale, (cy - r) * scale, (cx + r) * scale, (cy + r) * scale],
        outline=color,
        width=max(1, int(round(width * scale))),
    )

class Path:
    def __init__(self, waypoints, radius=26, step=4):
        pts = [waypoints[0]]
        for i in range(1, len(waypoints) - 1):
            p0, p1, p2 = waypoints[i - 1], waypoints[i], waypoints[i + 1]
            d1 = (p1[0] - p0[0], p1[1] - p0[1])
            d2 = (p2[0] - p1[0], p2[1] - p1[1])
            l1 = math.hypot(*d1)
            l2 = math.hypot(*d2)
            r = min(radius, l1 / 2, l2 / 2)
            u1 = (d1[0] / l1, d1[1] / l1)
            u2 = (d2[0] / l2, d2[1] / l2)
            a = (p1[0] - u1[0] * r, p1[1] - u1[1] * r)
            b = (p1[0] + u2[0] * r, p1[1] + u2[1] * r)
            for k in range(0, 13):
                t = k / 12
                q0 = (a[0] + (p1[0] - a[0]) * t, a[1] + (p1[1] - a[1]) * t)
                q1 = (p1[0] + (b[0] - p1[0]) * t, p1[1] + (b[1] - p1[1]) * t)
                pts.append((q0[0] + (q1[0] - q0[0]) * t, q0[1] + (q1[1] - q0[1]) * t))
        pts.append(waypoints[-1])
        self.pts = pts
        self.cum = [0.0]
        for i in range(1, len(pts)):
            self.cum.append(self.cum[-1] + math.dist(pts[i - 1], pts[i]))
        self.length = self.cum[-1]

    def at(self, s):
        s = clamp(s, 0, self.length)
        lo, hi = 0, len(self.cum) - 1
        while lo < hi - 1:
            mid = (lo + hi) // 2
            if self.cum[mid] <= s:
                lo = mid
            else:
                hi = mid
        seg = self.cum[hi] - self.cum[lo]
        t = 0 if seg == 0 else (s - self.cum[lo]) / seg
        a, b = self.pts[lo], self.pts[hi]
        return (a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t)

    def slice(self, s0, s1):
        s0 = clamp(s0, 0, self.length)
        s1 = clamp(s1, 0, self.length)
        if s1 <= s0:
            return []
        out = [self.at(s0)]
        for i, c in enumerate(self.cum):
            if s0 < c < s1:
                out.append(self.pts[i])
        out.append(self.at(s1))
        return out

    def reversed(self):
        p = Path.__new__(Path)
        p.pts = list(reversed(self.pts))
        p.cum = [0.0]
        for i in range(1, len(p.pts)):
            p.cum.append(p.cum[-1] + math.dist(p.pts[i - 1], p.pts[i]))
        p.length = p.cum[-1]
        return p

def draw_polyline(draw, pts, color, width):
    if len(pts) < 2:
        return
    draw.line([(x * WS, y * WS) for x, y in pts], fill=color, width=max(1, int(round(width * WS))), joint="curve")

def background(seed_center=(0.42, 0.45)):
    small_w, small_h = 192, 108
    g = Image.new("RGB", (small_w, small_h))
    px = g.load()
    cx, cy = seed_center
    for y in range(small_h):
        for x in range(small_w):
            dx = (x / small_w - cx) * 1.25
            dy = (y / small_h - cy) * 1.0
            d = math.sqrt(dx * dx + dy * dy)
            t = smooth(clamp(d / 0.85))
            px[x, y] = mix(BG1, BG0, t)
    w, h = int(DW * WS), int(DH * WS)
    g = g.resize((w, h), Image.BICUBIC)
    grain = Image.effect_noise((w, h), 3)
    grain_rgb = Image.merge("RGB", (grain, grain, grain))
    g = ImageChops.add(g, grain_rgb, scale=1.0, offset=-128)
    dots = Image.new("L", (w, h), 0)
    d = ImageDraw.Draw(dots)
    step = 32 * WS
    r = 1.1 * WS
    yy = step / 2
    while yy < h:
        xx = step / 2
        while xx < w:
            d.ellipse([xx - r, yy - r, xx + r, yy + r], fill=255)
            xx += step
        yy += step
    dot_color = Image.new("RGB", (w, h), mix(BG1, LINE, 0.55))
    g.paste(dot_color, (0, 0), dots.point(lambda v: int(v * 0.32)))
    return g

def vignette(strength=170):
    sw, sh = 96, 54
    m = Image.new("L", (sw, sh))
    px = m.load()
    for y in range(sh):
        for x in range(sw):
            dx = (x + 0.5) / sw - 0.5
            dy = (y + 0.5) / sh - 0.5
            d = math.sqrt((dx * 1.0) ** 2 + (dy * 1.15) ** 2) / 0.72
            px[x, y] = int(strength * smooth(clamp((d - 0.55) / 0.6)))
    return m.resize((OUT_W, OUT_H), Image.BICUBIC)

def band_mask(top, height, strength, from_top=True):
    m = Image.new("L", (1, OUT_H), 0)
    px = m.load()
    for y in range(OUT_H):
        if from_top:
            t = 1 - (y - top) / height if top <= y <= top + height else (1 if y < top else 0)
        else:
            t = (y - top) / height if top <= y <= top + height else (1 if y > top + height else 0)
        px[0, y] = int(strength * smooth(clamp(t)))
    return m.resize((OUT_W, OUT_H))

class Camera:
    def __init__(self, keys):
        self.keys = keys

    def at(self, t):
        keys = self.keys
        if t <= keys[0][0]:
            k = keys[0]
            return k[1], k[2], k[3]
        for i in range(1, len(keys)):
            if t <= keys[i][0]:
                a, b = keys[i - 1], keys[i]
                u = ease_in_out((t - a[0]) / (b[0] - a[0]))
                return tuple(a[j] + (b[j] - a[j]) * u for j in (1, 2, 3))
        k = keys[-1]
        return k[1], k[2], k[3]

    def box(self, t):
        cx, cy, z = self.at(t)
        w, h = DW / z, DH / z
        x0 = clamp(cx - w / 2, 0, DW - w)
        y0 = clamp(cy - h / 2, 0, DH - h)
        return (x0 * WS, y0 * WS, (x0 + w) * WS, (y0 + h) * WS)

class Writer:
    def __init__(self, path, ffmpeg, crf=20):
        self.proc = subprocess.Popen(
            [
                ffmpeg, "-y", "-loglevel", "error",
                "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{OUT_W}x{OUT_H}", "-r", str(FPS), "-i", "-",
                "-c:v", "libx264", "-preset", "slow", "-crf", str(crf), "-tune", "animation",
                "-pix_fmt", "yuv420p", "-movflags", "+faststart", path,
            ],
            stdin=subprocess.PIPE,
        )

    def write(self, img):
        self.proc.stdin.write(img.tobytes())

    def close(self):
        self.proc.stdin.close()
        return self.proc.wait()
