import random

from PIL import Image, ImageDraw

from .engine import (
    AMBER, BG0, BG1, BG2, BG3, BONE, CORAL, CYAN, DIM, JADE, LINE, MUTED, OUT_H, OUT_W, TEXT, WIRE, WS,
    Camera, Canvas, Path, Sprite, background, clamp, dot_sprite, ease_in_out, ease_out, font, glow_sprite,
    mix, smooth, square_sprite, window,
)
from .scene import Caption, Overlay, Packet, icon, render_video

LANE_A, LANE_B = 430, 690
X_START, X_END = 390, 1636
GATES = [
    ("Живость", "MiniFASNet · порог 0,8", "live", 640),
    ("Поиск 1:N", "порог 0,40 · зазор 0,05", "search", 935),
    ("Улыбка", "5 кадров подряд · 15 с", "smile", 1230),
    ("Банк", "хватает ли средств", "bank", 1525),
]
CARD_W, CARD_H = 282, 92
CARD_A_Y = 236
CARD_B_Y = 792
COUNTS_A = [
    (6, ["отказов живости", "на живом лице"]),
    (6, ["4 неоднозначно", "2 не найден (после отзыва)"]),
    (7, ["улыбка не распознана", "деньги не списаны"]),
    (3, ["недостаточно средств", "отказ без списания"]),
]
COUNTS_B = [
    (9, ["из 11 атак", "остановила живость"]),
    (1, ["не найден в базе", "прошла живость"]),
    (1, ["узнан, но без улыбки", "списания нет"]),
    None,
]
APPROVED = 14

def card_sprite(lines, accent, lit):
    c = Canvas(CARD_W + 8, CARD_H + 8)
    c.rrect(4, 4, CARD_W, CARD_H, 14, fill=(mix(BG2, accent, 0.12) if lit else BG2) + (255,), outline=(accent if lit else LINE) + (255,), width=2 if lit else 1.4)
    avail = CARD_W - 96 - 14
    s1, s2 = 17, 15
    while c.text_width(lines[0], "semibold", s1) > avail:
        s1 -= 0.5
    while c.text_width(lines[1], "regular", s2) > avail:
        s2 -= 0.5
    c.text(4 + 96, 4 + CARD_H / 2 - 13, lines[0], "semibold", s1, TEXT + (255,), anchor="lm")
    c.text(4 + 96, 4 + CARD_H / 2 + 14, lines[1], "regular", s2, MUTED + (255,), anchor="lm")
    c.line([(4 + 82, 4 + 18), (4 + 82, 4 + CARD_H - 18)], mix(BG2, accent, 0.4) + (255,), 1.2)
    return Sprite(c.finish())

class Counter:
    def __init__(self, x, y, total, lines, accent=CORAL):
        self.x, self.y, self.total, self.accent = x, y, total, accent
        self.idle = card_sprite(lines, accent, False)
        self.lit = card_sprite(lines, accent, True)
        self.glow, self.gpad = glow_sprite(CARD_W, CARD_H, 14, accent, spread=26, strength=130)
        self.hits = []

    def value(self, t):
        return sum(1 for h in self.hits if h <= t)

    def draw(self, frame, d, t, show):
        if show <= 0:
            return
        self.idle.paste(frame, (self.x - 4) * WS, (self.y - 4) * WS, show)
        v = self.value(t)
        pulse = 0.0
        for h in self.hits:
            if h <= t <= h + 0.9:
                pulse = max(pulse, 1 - (t - h) / 0.9)
        lit_a = max(pulse, 0.55 if v > 0 else 0.0) * show
        if lit_a > 0:
            self.glow.paste(frame, (self.x - self.gpad) * WS, (self.y - self.gpad) * WS, pulse * 0.9 * show)
            self.lit.paste(frame, (self.x - 4) * WS, (self.y - 4) * WS, lit_a)
        col = mix(BG2, self.accent if v > 0 else DIM, show)
        scale = 1 + 0.18 * pulse
        d.text(((self.x + 43) * WS, (self.y + CARD_H / 2 + 2) * WS), str(v), font=font("semibold", 46 * WS * scale), fill=col, anchor="mm")

def portal_sprite(color, lit):
    c = Canvas(56, 86)
    c.rrect(6, 6, 44, 74, 12, fill=(mix(BG1, color, 0.10) if lit else BG1) + (200 if lit else 255,), outline=(color if lit else mix(BG1, MUTED, 0.45)) + (255,), width=2.4 if lit else 1.6)
    return Sprite(c.finish())

PORTAL_IDLE = portal_sprite(MUTED, False)
PORTAL_JADE = portal_sprite(JADE, True)
PORTAL_CORAL = portal_sprite(CORAL, True)
PORTAL_GLOW = {
    JADE: glow_sprite(44, 74, 12, JADE, spread=22, strength=150)[0],
    CORAL: glow_sprite(44, 74, 12, CORAL, spread=22, strength=170)[0],
}

def gate_label_sprite(name, rule, kind):
    w, h = 236, 66
    c = Canvas(w + 8, h + 8)
    c.rrect(4, 4, w, h, 16, fill=BG2 + (255,), outline=LINE + (255,), width=1.4)
    icon(c, kind, 4 + 14, 4 + 15, 36, mix(MUTED, JADE, 0.55), 2.2)
    c.text(4 + 62, 4 + 24, name, "semibold", 21, TEXT + (255,), anchor="lm")
    c.text(4 + 62, 4 + 47, rule, "regular", 14, MUTED + (255,), anchor="lm")
    return Sprite(c.finish())

GATE_LABELS = [gate_label_sprite(n, r, k) for n, r, k, _ in GATES]

def end_sprite(big_label, small, accent):
    w, h = 232, 104
    c = Canvas(w + 8, h + 8)
    c.rrect(4, 4, w, h, 16, fill=mix(BG2, accent, 0.10) + (255,), outline=accent + (255,), width=2)
    c.text(4 + 96, 4 + 38, big_label, "semibold", 19, TEXT + (255,), anchor="lm")
    c.text(4 + 96, 4 + 64, small, "regular", 15, MUTED + (255,), anchor="lm")
    c.line([(4 + 82, 4 + 18), (4 + 82, 4 + h - 18)], mix(BG2, accent, 0.4) + (255,), 1.2)
    return Sprite(c.finish())

END_A = end_sprite("одобрено", "оплат лицом", JADE)
END_B = end_sprite("списано", "по всем атакам", JADE)
END_GLOW = glow_sprite(232, 104, 16, JADE, spread=26, strength=130)

def lane_label(title, sub, y):
    return (title, sub, y)

def static_layer():
    c = Canvas(1920, 1080)
    for title, sub, y in [("Живой владелец", "оплаты лицом", LANE_A), ("Атака: фото", "на экране телефона", LANE_B)]:
        c.text(330, y - 14, title, "semibold", 24, TEXT + (255,), anchor="rm")
        c.text(330, y + 16, sub, "regular", 17, MUTED + (255,), anchor="rm")
    for _, _, _, gx in GATES:
        c.line([(gx, LANE_A + 44), (gx, 560 - 37)], mix(BG1, MUTED, 0.3) + (255,), 1.4)
        c.line([(gx, 560 + 37), (gx, LANE_B - 44)], mix(BG1, MUTED, 0.3) + (255,), 1.4)
    c.ellipse(X_START - 22, LANE_A - 22, 44, 44, fill=BG2 + (255,), outline=mix(BG1, CYAN, 0.6) + (255,), width=2)
    icon(c, "scan", X_START - 13, LANE_A - 13, 26, CYAN, 2)
    c.ellipse(X_START - 22, LANE_B - 22, 44, 44, fill=BG2 + (255,), outline=mix(BG1, BONE, 0.5) + (255,), width=2)
    c.rrect(X_START - 8, LANE_B - 12, 16, 24, 3, outline=BONE + (255,), width=2)
    return Sprite(c.finish())

STATIC = static_layer()
BG = background((0.5, 0.5))

COUNTERS_A = [Counter(gx - CARD_W / 2, CARD_A_Y, n, lines) for (n, lines), (_, _, _, gx) in zip(COUNTS_A, GATES)]
COUNTERS_B = [Counter(gx - CARD_W / 2, CARD_B_Y, c[0], c[1]) if c else None for c, (_, _, _, gx) in zip(COUNTS_B, GATES)]

SPEED = 440
OWNER_HEAD = dot_sprite(7, CYAN, glow=18, core=(245, 250, 248))
OWNER_TRAIL = [dot_sprite(max(1.4, 5.4 - i * 0.4), CYAN) for i in range(11)]
ATTACK_HEAD = square_sprite(15, (36, 44, 48), BONE, glow=14)
ATTACK_TRAIL = [dot_sprite(max(1.2, 4.6 - i * 0.36), BONE) for i in range(11)]

class LanePacket:
    def __init__(self, lane, t0, fate):
        self.lane, self.t0, self.fate = lane, t0, fate
        self.y = LANE_A if lane == "A" else LANE_B
        if fate is None:
            self.stop = X_END
        else:
            self.stop = GATES[fate][3] - 30
        self.t_arrive = self.t_at(self.stop)
        self.pass_times = []
        last = len(GATES) if fate is None else fate
        for k in range(last):
            self.pass_times.append((k, self.t_at(GATES[k][3])))
        self.deflect = None
        if fate is not None:
            gx = GATES[fate][3] - 30
            yy = CARD_A_Y + CARD_H if lane == "A" else CARD_B_Y
            self.deflect = Packet(Path([(gx, self.y), (gx, yy)]), self.t_arrive + 0.12, CORAL, None, speed=260, min_dur=0.45, head=dot_sprite(6.5, CORAL, glow=16, core=(255, 235, 230)), ping=False)
            self.hit_time = self.deflect.t1
        else:
            self.hit_time = self.t_arrive

    def x_at(self, t):
        dt = t - self.t0
        if dt <= 0:
            return X_START
        ramp = 0.35
        if dt < ramp:
            dist = SPEED * dt * dt / (2 * ramp)
        else:
            dist = SPEED * ramp / 2 + SPEED * (dt - ramp)
        return min(self.stop, X_START + dist)

    def t_at(self, x):
        dist = x - X_START
        ramp = 0.35
        d_ramp = SPEED * ramp / 2
        if dist <= d_ramp:
            return self.t0 + (2 * ramp * dist / SPEED) ** 0.5
        return self.t0 + ramp + (dist - d_ramp) / SPEED

    def draw(self, frame, t):
        if t < self.t0 or t > self.t_arrive + 0.2:
            return
        a = 1.0 if t <= self.t_arrive else 1 - (t - self.t_arrive) / 0.2
        head = OWNER_HEAD if self.lane == "A" else ATTACK_HEAD
        trail = OWNER_TRAIL if self.lane == "A" else ATTACK_TRAIL
        for i in range(len(trail) - 1, -1, -1):
            tt = t - (i + 1) * 0.018
            if tt < self.t0:
                continue
            trail[i].paste_center(frame, self.x_at(tt) * WS, self.y * WS, (0.5 - i * 0.04) * a)
        head.paste_center(frame, self.x_at(t) * WS, self.y * WS, a)

def schedule():
    rng = random.Random(20261201)
    fates_a = [0] * 6 + [1] * 6 + [2] * 7 + [3] * 3 + [None] * APPROVED
    rng.shuffle(fates_a)
    fates_b = [0] * 9 + [1] + [2]
    rng.shuffle(fates_b)
    packets = []
    t = 3.0
    for f in fates_a:
        packets.append(LanePacket("A", t, f))
        t += 0.40 + rng.random() * 0.12
    t = 3.6
    for f in fates_b:
        packets.append(LanePacket("B", t, f))
        t += 1.25 + rng.random() * 0.35
    return packets

PACKETS = schedule()
FLASHES = {}
for p in PACKETS:
    for k, tp in p.pass_times:
        FLASHES.setdefault((p.lane, k), []).append((tp, JADE))
    if p.fate is not None:
        FLASHES.setdefault((p.lane, p.fate), []).append((p.t_arrive, CORAL))
        target = (COUNTERS_A if p.lane == "A" else COUNTERS_B)[p.fate]
        target.hits.append(p.hit_time)
END_HITS = sorted(p.hit_time for p in PACKETS if p.lane == "A" and p.fate is None)

for i, c in enumerate(COUNTERS_A):
    assert len(c.hits) == COUNTS_A[i][0], (i, len(c.hits))
for i, c in enumerate(COUNTERS_B):
    if c:
        assert len(c.hits) == COUNTS_B[i][0]
assert len(END_HITS) == APPROVED
LAST = max(p.hit_time for p in PACKETS)

CAPTIONS = [
    Caption(1, "Каждая попытка проходит четыре проверки подряд. Отказ на любой из них, и деньги не трогаются", 0.6, 6.5),
    Caption(2, "Живой владелец: 14 оплат одобрено, остальные попытки остановлены на своём шаге", 6.5, 14.5),
    Caption(3, "Фото на экране телефона: 9 из 11 попыток остановила проверка живости. Списано 0", 14.5, 22.5, CORAL),
    Caption(4, "Слабое место: 2 атаки прошли живость, их остановили поиск и улыбка. Порог подберём на терминале", 22.5, 32.0, AMBER),
]
OVERLAY = Overlay(
    "Где система говорит «нет»",
    "Ручной прогон 2026-12-01. Одна точка - одна попытка, числа из журнала аудита и протокола",
    4,
    CAPTIONS,
    source="Улыбка: всего 8 отказов, один из них в окне атаки (нижняя дорожка)",
)
CAMERA = Camera([
    (0.0, 960, 540, 1.0),
    (8.0, 960, 548, 1.025),
    (16.0, 960, 552, 1.03),
    (24.0, 960, 545, 1.02),
    (30.0, 960, 540, 1.0),
])
DURATION = 32.0

def wires(d, progress, t):
    for y in (LANE_A, LANE_B):
        x1 = X_START + 22 + (X_END - X_START - 22) * progress
        d.line([((X_START + 22) * WS, y * WS), (x1 * WS, y * WS)], fill=WIRE, width=int(round(2.4 * WS)))

def frame_at(t):
    frame = BG.copy()
    d = ImageDraw.Draw(frame)
    intro = smooth((t - 0.2) / 1.2)
    wires(d, ease_in_out((t - 0.6) / 1.6), t)
    STATIC.paste(frame, 0, 0, intro)

    lit_lane = {"A": 0.0, "B": 0.0}
    for p in PACKETS:
        if p.t0 <= t <= p.t_arrive:
            lit_lane[p.lane] = 1.0
    for lane, y, col in (("A", LANE_A, CYAN), ("B", LANE_B, BONE)):
        last_t = max((p.t_arrive for p in PACKETS if p.lane == lane), default=0)
        k = 0.22 * window(t, 3.0, last_t, 0.8, 1.5)
        if k > 0:
            d.line([((X_START + 22) * WS, y * WS), (X_END * WS, y * WS)], fill=mix(WIRE, col, k), width=int(round(2.6 * WS)))

    for i, (name, rule, kind, gx) in enumerate(GATES):
        a = smooth((t - 0.5 - i * 0.18) / 0.6)
        GATE_LABELS[i].paste_center(frame, gx * WS, 560 * WS, a)
        for lane, y in (("A", LANE_A), ("B", LANE_B)):
            PORTAL_IDLE.paste_center(frame, gx * WS, y * WS, a)
            best = {JADE: 0.0, CORAL: 0.0}
            for tf, col in FLASHES.get((lane, i), []):
                if tf <= t <= tf + (0.5 if col == JADE else 1.1):
                    dur = 0.5 if col == JADE else 1.1
                    best[col] = max(best[col], 1 - (t - tf) / dur)
            for col, sp in ((JADE, PORTAL_JADE), (CORAL, PORTAL_CORAL)):
                if best[col] > 0:
                    PORTAL_GLOW[col].paste_center(frame, gx * WS, y * WS, best[col] * 0.9)
                    sp.paste_center(frame, gx * WS, y * WS, best[col])

    for i, c in enumerate(COUNTERS_A):
        c.draw(frame, d, t, smooth((t - 0.9 - i * 0.15) / 0.6))
    for i, c in enumerate(COUNTERS_B):
        if c:
            c.draw(frame, d, t, smooth((t - 1.0 - i * 0.15) / 0.6))

    end_a = smooth((t - 1.4) / 0.6)
    ex, ew, eh = X_END, 232, 104
    END_A.paste(frame, (ex - 4) * WS, (LANE_A - eh / 2 - 4) * WS, end_a)
    END_B.paste(frame, (ex - 4) * WS, (LANE_B - eh / 2 - 4) * WS, end_a)
    pulse = 0.0
    for h in END_HITS:
        if h <= t <= h + 0.9:
            pulse = max(pulse, 1 - (t - h) / 0.9)
    if pulse > 0:
        END_GLOW[0].paste(frame, (ex - END_GLOW[1]) * WS, (LANE_A - eh / 2 - END_GLOW[1]) * WS, pulse * 0.9)
    v = sum(1 for h in END_HITS if h <= t)
    if end_a > 0.01:
        d.text(((ex + 43) * WS, (LANE_A + 2) * WS), str(v), font=font("semibold", 46 * WS * (1 + 0.15 * pulse)), fill=mix(BG2, JADE, end_a), anchor="mm")
    zero_a = end_a * (0.55 + 0.45 * smooth((t - 21.0) / 1.0))
    if end_a > 0.01:
        d.text(((ex + 43) * WS, (LANE_B + 2) * WS), "0", font=font("semibold", 46 * WS), fill=mix(BG2, JADE, zero_a), anchor="mm")

    for p in PACKETS:
        p.draw(frame, t)
        if p.deflect and p.deflect.active(t):
            p.deflect.draw_wire(d, t)
            p.deflect.draw(frame, d, t)

    out = frame.resize((OUT_W, OUT_H), Image.BICUBIC, box=CAMERA.box(t))
    OVERLAY.apply(out, t, 1.0)
    return out

def render(path, ffmpeg):
    return render_video(path, ffmpeg, DURATION, frame_at)

def stills(directory, times):
    render_video(None, None, DURATION, frame_at, stills=times, still_dir=directory)
