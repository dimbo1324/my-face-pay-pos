import math

from PIL import Image, ImageDraw

from .paths import ANIM_ICONS

from .engine import (
    AMBER, BG0, BG1, BG2, BG3, BONE, CORAL, CYAN, DH, DIM, DW, FPS, JADE, LINE, MUTED, OUT_H, OUT_W,
    TEXT, WIRE, WS, Canvas, Sprite, band_mask, clamp, dot_sprite, draw_polyline, ease_in_out, ease_out,
    glow_sprite, mix, pill_sprite, ring, smooth, vignette, window,
)

ICON_DIR = ANIM_ICONS
ICON_NAMES = {
    "shield": "shield-check", "scan": "scan-face", "search": "search", "chain": "link", "card": "credit-card",
    "vectors": "waypoints", "db": "database", "bank": "landmark", "gate": "lock", "smile": "smile",
    "undo": "undo-2", "erase": "user-x", "eye": "eye", "warn": "triangle-alert", "okcircle": "circle-check",
    "xcircle": "circle-x", "user": "user-plus", "live": "scan-eye", "users": "users", "lock": "lock",
    "phone": "smartphone", "activity": "activity", "gauge": "gauge", "building": "building-2",
    "history": "history", "help": "circle-help",
}
_ICON_CACHE = {}

def _icon_mask(kind):
    if kind not in _ICON_CACHE:
        _ICON_CACHE[kind] = Image.open(ICON_DIR + ICON_NAMES.get(kind, kind) + ".png").getchannel("A")
    return _ICON_CACHE[kind]

def icon(c, kind, x, y, s, col, w=2.2):
    """A Lucide pictogram inside an s×s box at (x, y), design units, tinted with col."""
    size = max(1, int(round(c.p(s))))
    m = _icon_mask(kind).resize((size, size), Image.LANCZOS)
    rgb = col[:3]
    alpha = col[3] if len(col) > 3 else 255
    if alpha < 255:
        m = m.point(lambda v: v * alpha // 255)
    layer = Image.new("RGBA", (size, size), rgb + (0,))
    layer.putalpha(m)
    c.img.alpha_composite(layer, (int(round(c.p(x))), int(round(c.p(y)))))

class Node:
    def __init__(self, key, x, y, w, h, title, sub, icon_kind, accent=JADE, statuses=None):
        self.key, self.x, self.y, self.w, self.h = key, x, y, w, h
        self.title, self.sub, self.icon_kind, self.accent = title, sub, icon_kind, accent
        self.idle = Sprite(self._render(False, None))
        self.lit = {None: Sprite(self._render(True, None))}
        for st in statuses or []:
            self.lit[st] = Sprite(self._render(True, st))
        self.glow, self.gpad = glow_sprite(w, h, 16, accent, spread=30, strength=140)

    def _render(self, lit, status):
        pad = 4
        c = Canvas(self.w + pad * 2, self.h + pad * 2)
        top = mix(BG2, BG3, 0.6) if lit else BG2
        c.rrect(pad, pad, self.w, self.h, 16, fill=top + (255,), outline=(self.accent if lit else LINE) + (255,), width=2.2 if lit else 1.6)
        bs = 54
        bx, by = pad + 20, pad + (self.h - bs) / 2
        badge_fill = mix(BG2, self.accent, 0.22 if lit else 0.08)
        c.rrect(bx, by, bs, bs, 14, fill=badge_fill + (255,), outline=mix(BG2, self.accent, 0.7 if lit else 0.3) + (255,), width=1.4)
        icon(c, self.icon_kind, bx + 9, by + 9, bs - 18, self.accent if lit else mix(MUTED, self.accent, 0.35), 2.3)
        tx = bx + bs + 18
        c.text(tx, pad + self.h / 2 - 15, self.title, "semibold", 25, TEXT + (255,), anchor="lm")
        if status:
            c.check(tx, pad + self.h / 2 + 12, 13, self.accent, 2.4)
            c.text(tx + 21, pad + self.h / 2 + 19, status, "semibold", 18, self.accent + (255,), anchor="lm")
        else:
            c.text(tx, pad + self.h / 2 + 19, self.sub, "regular", 18, (MUTED if lit else DIM) + (255,), anchor="lm")
        return c.finish()

    def paste_idle(self, frame, a=1.0, dy=0.0):
        self.idle.paste(frame, (self.x - 4) * WS, (self.y - 4 + dy) * WS, a)

    def paste_lit(self, frame, a, status=None):
        if a <= 0.004:
            return
        self.glow.paste(frame, (self.x - self.gpad) * WS, (self.y - self.gpad) * WS, a * 0.85)
        self.lit[status].paste(frame, (self.x - 4) * WS, (self.y - 4) * WS, a)

    def left(self):
        return (self.x, self.y + self.h / 2)

    def right(self):
        return (self.x + self.w, self.y + self.h / 2)

class Packet:
    def __init__(self, path, t0, color=CYAN, label=None, speed=560, min_dur=0.7, head=None, light=True, ping=True, linger=0.25):
        self.path, self.t0, self.color = path, t0, color
        self.dur = max(min_dur, path.length / speed)
        self.t1 = t0 + self.dur
        self.label = pill_sprite(label, color, size=16, h=30, pad_x=12) if label else None
        self.head = head or dot_sprite(7, color, glow=20, core=(245, 250, 248))
        self.trail = [dot_sprite(max(1.4, 5.6 - i * 0.36), color) for i in range(13)]
        self.light, self.ping, self.linger = light, ping, linger

    def s(self, t):
        u = clamp((t - self.t0) / self.dur)
        return self.path.length * ease_in_out(u)

    def active(self, t):
        return self.t0 - 0.05 <= t <= self.t1 + 1.6

    def draw_wire(self, draw, t):
        if not self.light or t < self.t0:
            return
        s = self.s(t)
        fade = 1.0 if t <= self.t1 else 1 - smooth((t - self.t1) / 1.4)
        if fade <= 0:
            return
        draw_polyline(draw, self.path.slice(0, s), mix(WIRE, self.color, 0.42 * fade), 3.0)
        if t <= self.t1 + 0.4:
            hot = 1.0 if t <= self.t1 else 1 - (t - self.t1) / 0.4
            draw_polyline(draw, self.path.slice(s - 150, s), mix(WIRE, self.color, 0.85 * hot), 3.4)

    def draw(self, frame, draw, t):
        if t < self.t0:
            return
        if t <= self.t1 + self.linger:
            a_head = 1.0 if t <= self.t1 else 1 - (t - self.t1) / self.linger
            for i in range(len(self.trail) - 1, -1, -1):
                tt = t - (i + 1) * 0.016
                if tt < self.t0 or tt > self.t1:
                    continue
                x, y = self.path.at(self.s(tt))
                self.trail[i].paste_center(frame, x * WS, y * WS, (0.55 - i * 0.04) * a_head)
            x, y = self.path.at(self.s(t))
            self.head.paste_center(frame, x * WS, y * WS, a_head)
            if self.label:
                u = (t - self.t0) / self.dur
                la = smooth(u / 0.12) * (1 - smooth((u - 0.86) / 0.14)) if u <= 1 else 0
                self.label.paste_center(frame, x * WS, (y - 30) * WS, la)
        if self.ping and self.t1 <= t <= self.t1 + 0.7:
            u = (t - self.t1) / 0.7
            ex, ey = self.path.at(self.path.length)
            ring(draw, ex, ey, 6 + 38 * ease_out(u), mix(BG1, self.color, 0.85 * (1 - u)), 2.2)

class Caption:
    def __init__(self, n, text, t0, t1, accent=JADE):
        self.t0, self.t1 = t0, t1
        c = Canvas(1700, 70, scale=1.0)
        c.ellipse(0, 9, 52, 52, fill=mix(BG1, accent, 0.18) + (255,), outline=accent + (255,), width=2)
        c.text(26, 35, str(n), "semibold", 24, accent + (255,), anchor="mm")
        c.text(74, 35, text, "regular", 30, TEXT + (255,), anchor="lm")
        self.sprite = Sprite(c.finish())

class Overlay:
    def __init__(self, title, subtitle, steps, captions, accent=JADE, source=None):
        self.vig = vignette(185)
        self.top = band_mask(70, 120, 210, from_top=True)
        self.bottom = band_mask(860, 140, 235, from_top=False)
        self.black = Image.new("RGB", (OUT_W, OUT_H), BG0)
        c = Canvas(1300, 110, scale=1.0)
        c.text(0, 40, title, "semibold", 44, TEXT + (255,), anchor="ls")
        c.text(2, 84, subtitle, "regular", 21, MUTED + (255,), anchor="ls")
        self.title = Sprite(c.finish())
        self.steps = steps
        self.captions = captions
        self.accent = accent
        self.source = None
        if source:
            c = Canvas(900, 30, scale=1.0)
            c.text(900, 15, source, "regular", 16, DIM + (255,), anchor="rm")
            self.source = Sprite(c.finish())

    def step_at(self, t):
        cur = 0
        for i, cap in enumerate(self.captions):
            if t >= cap.t0:
                cur = i + 1
        return cur

    def apply(self, out, t, title_a=1.0):
        out.paste(self.black, (0, 0), self.vig)
        out.paste(self.black, (0, 0), self.top)
        out.paste(self.black, (0, 0), self.bottom)
        self.title.paste(out, 72, 44, title_a)
        d = ImageDraw.Draw(out)
        n = len(self.captions)
        cur = self.step_at(t)
        seg, gap = 34, 8
        x0 = OUT_W - 72 - n * seg - (n - 1) * gap
        for i in range(n):
            x = x0 + i * (seg + gap)
            if i + 1 < cur:
                col = mix(BG1, self.accent, 0.55)
            elif i + 1 == cur:
                col = self.accent
            else:
                col = LINE
            d.rounded_rectangle([x, 62, x + seg, 68], radius=3, fill=mix(BG0, col, title_a))
        for cap in self.captions:
            a = window(t, cap.t0, cap.t1, 0.45, 0.35)
            if a > 0:
                dy = (1 - ease_out(min(1.0, (t - cap.t0) / 0.6))) * 14
                cap.sprite.paste(out, 72, 960 + dy, a)
        if self.source:
            self.source.paste(out, OUT_W - 72 - 900, 1040, 0.9 * title_a)

def render_video(path, ffmpeg, duration, frame_fn, stills=None, still_dir=None):
    from .engine import Writer
    total = int(round(duration * FPS))
    writer = Writer(path, ffmpeg) if path else None
    wanted = {int(round(s * FPS)): s for s in (stills or [])}
    for i in range(total):
        t = i / FPS
        if writer is None and i not in wanted:
            continue
        out = frame_fn(t)
        if writer:
            writer.write(out)
        if i in wanted and still_dir:
            out.save(f"{still_dir}/t{wanted[i]:05.1f}.png")
    if writer:
        return writer.close()
    return 0
