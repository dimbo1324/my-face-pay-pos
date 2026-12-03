"""Deck 1 scheme: the path of one payment, each block marked with its real state (navy palette)."""
import os

os.environ["ANIM_PALETTE"] = "navy"

from PIL import Image, ImageDraw

from .engine import (
    AMBER, BG0, BG1, BG2, BONE, CORAL, CYAN, DH, DIM, DW, GREEN, JADE, LINE, MUTED, OUT_H, OUT_W, TEXT, WIRE,
    WS, Camera, Canvas, Path, Sprite, background, clamp, dot_sprite, ease_out, font, mix, pill_sprite, ring,
    smooth, window,
)
from .scene import Caption, Node, Overlay, Packet, icon, render_video

AMOUNT = "$ 1 250,50"

BUS_X = 680
BUS_TOP, BUS_BOT = 206, 832
SVC_X, SVC_W, ROW_H = 740, 320, 92
STORE_X, STORE_W = 1110, 270
EXT_X, EXT_W = 1476, 318
ROWS = {"worker": 214, "identity": 338, "payment": 462, "audit": 586, "log": 710}
MID = ROWS["payment"] + ROW_H / 2

def cy(row):
    return ROWS[row] + ROW_H / 2

gateway = Node("gateway", 346, MID - 55, 270, 110, "gateway", "mTLS · nonce · лимиты", "shield", statuses=["запрос допущен", "оплата допущена"])
worker = Node("worker", SVC_X, ROWS["worker"], SVC_W, ROW_H, "biometric-worker", "SFace · MiniFASNet", "scan", statuses=["вектор и живость"])
identity = Node("identity", SVC_X, ROWS["identity"], SVC_W, ROW_H, "identity-service", "поиск 1:N · пороги", "search", statuses=["найден"])
payment = Node("payment", SVC_X, ROWS["payment"], SVC_W, ROW_H, "payment-adapter", "продажа · отмена", "card", statuses=["продажа"])
audit = Node("audit", SVC_X, ROWS["audit"], SVC_W, ROW_H, "audit-service", "журнал решений", "chain", statuses=["событие записано"])
logterm = Node("log", SVC_X, ROWS["log"], SVC_W, ROW_H, "log-terminal", "консоль оператора", "activity", statuses=["шаги видны"])
qdrant = Node("qdrant", STORE_X, ROWS["identity"], STORE_W, ROW_H, "Qdrant", "векторы лиц", "vectors", statuses=["кандидаты"])
postgres = Node("postgres", STORE_X, ROWS["audit"], STORE_W, ROW_H, "PostgreSQL", "аудит · клиенты", "db", statuses=["звено цепочки"])
monitor = Node("monitor", STORE_X, ROWS["log"], STORE_W, ROW_H, "Мониторинг", "Prometheus · Grafana", "gauge", statuses=["метрики"])
bank = Node("bank", EXT_X, ROWS["payment"], EXT_W, ROW_H, "Симулятор банка", "списание · возврат", "bank", statuses=["одобрено"])

class DashedNode(Node):
    def _render(self, lit, status):
        pad = 4
        c = Canvas(self.w + pad * 2, self.h + pad * 2)
        col = CORAL if lit else mix(LINE, CORAL, 0.35)
        c.rrect(pad, pad, self.w, self.h, 16, fill=(mix(BG1, CORAL, 0.08) if lit else BG1) + (255,))
        dashed_rect(c, pad, pad, self.w, self.h, col + (255,), 1.8 if not lit else 2.2)
        bs = 54
        bx, by = pad + 20, pad + (self.h - bs) / 2
        c.rrect(bx, by, bs, bs, 14, fill=mix(BG1, CORAL, 0.14 if lit else 0.05) + (255,), outline=mix(BG1, CORAL, 0.6 if lit else 0.25) + (255,), width=1.4)
        icon(c, self.icon_kind, bx + 9, by + 9, bs - 18, CORAL if lit else mix(MUTED, CORAL, 0.3), 2.3)
        tx = bx + bs + 18
        c.text(tx, pad + self.h / 2 - 15, self.title, "semibold", 25, (TEXT if lit else mix(TEXT, BG1, 0.25)) + (255,), anchor="lm")
        c.text(tx, pad + self.h / 2 + 19, status or self.sub, "regular", 18, (CORAL if status else DIM) + (255,), anchor="lm")
        return c.finish()

def dashed_rect(c, x, y, w, h, col, width, dash=12, gap=8, r=16):
    def run(x0, y0, x1, y1):
        length = abs(x1 - x0) + abs(y1 - y0)
        s = 0.0
        while s < length:
            e = min(length, s + dash)
            u0, u1 = s / length, e / length
            c.line([(x0 + (x1 - x0) * u0, y0 + (y1 - y0) * u0), (x0 + (x1 - x0) * u1, y0 + (y1 - y0) * u1)], col, width)
            s += dash + gap
    run(x + r, y, x + w - r, y)
    run(x + r, y + h, x + w - r, y + h)
    run(x, y + r, x, y + h - r)
    run(x + w, y + r, x + w, y + h - r)
    for cx, cy_, a0 in [(x + r, y + r, 180), (x + w - r, y + r, 270), (x + w - r, y + h - r, 0), (x + r, y + h - r, 90)]:
        c.draw.arc(c.box(cx - r, cy_ - r, 2 * r, 2 * r), a0, a0 + 90, fill=col, width=max(1, int(round(c.p(width)))))

processing = DashedNode("proc", EXT_X, ROWS["audit"], EXT_W, ROW_H, "Процессинг банка", "ISO 8583 · не подключён", "building", statuses=["не подключён"])
NODES = [gateway, worker, identity, payment, audit, logterm, qdrant, postgres, monitor, bank, processing]

PHONE = (60, MID - 190, 190, 380)
SCREEN = (71, MID - 150, 168, 300)

def phone_sprite(lit, accent):
    x, y, w, h = PHONE
    c = Canvas(w + 8, h + 8)
    c.rrect(4, 4, w, h, 34, fill=mix(BG0, BG2, 0.5) + (255,), outline=(accent if lit else LINE) + (255,), width=2.4 if lit else 1.8)
    c.rrect(4 + 11, 4 + 40, w - 22, h - 80, 16, fill=BG0 + (255,))
    c.rrect(4 + w / 2 - 26, 4 + 18, 52, 8, 4, fill=mix(BG2, LINE, 0.6) + (255,))
    c.ellipse(4 + w / 2 - 13, 4 + h - 28, 26, 9, fill=mix(BG2, LINE, 0.4) + (255,))
    return Sprite(c.finish())

PHONE_IDLE = phone_sprite(False, JADE)
PHONE_LIT = {JADE: phone_sprite(True, JADE), AMBER: phone_sprite(True, AMBER), GREEN: phone_sprite(True, GREEN)}

def screen_sprite(state):
    sw, sh = SCREEN[2], SCREEN[3]
    c = Canvas(sw, sh)
    cx = sw / 2
    if state == "ok":
        c.ellipse(cx - 40, 46, 80, 80, fill=mix(BG0, GREEN, 0.16) + (255,), outline=GREEN + (255,), width=3)
        c.check(cx - 19, 67, 38, GREEN, 4.6)
        c.text(cx, 162, "Оплата одобрена", "semibold", 17, TEXT + (255,), anchor="mm")
        c.text(cx, 192, AMOUNT, "semibold", 21, GREEN + (255,), anchor="mm")
        return Sprite(c.finish())
    colors = {"idle": DIM, "found": JADE, "check": CYAN, "smile": AMBER, "pay": CYAN}
    col = colors[state]
    c.ellipse(cx - 46, 16, 92, 120, outline=col + (255,), width=3)
    face = mix(BG0, col, 0.55)
    c.ellipse(cx - 19, 40, 38, 46, outline=face + (255,), width=2.2)
    c.draw.arc(c.box(cx - 36, 92, 72, 58), 200, 340, fill=face + (255,), width=int(c.p(2.2)))
    texts = {
        "idle": ["Посмотрите", "в камеру"],
        "found": ["Лицо найдено"],
        "check": ["Проверяем…"],
        "smile": ["Улыбнитесь,", "чтобы оплатить"],
        "pay": ["Оплачиваем…"],
    }
    lines = texts[state]
    for i, line in enumerate(lines):
        c.text(cx, 168 + i * 22, line, "semibold", 16.5, (col if state != "idle" else MUTED) + (255,), anchor="mm")
    if state in ("found", "pay"):
        c.text(cx, 194, "лучший кадр выбран" if state == "found" else AMOUNT, "regular", 13.5, MUTED + (255,), anchor="mm")
    return Sprite(c.finish())

SCREENS = {k: screen_sprite(k) for k in ["idle", "found", "check", "smile", "pay", "ok"]}
SCREEN_TIMES = [("idle", 0.0), ("found", 3.8), ("check", 7.6), ("smile", 24.0), ("pay", 28.6), ("ok", 43.8)]

P_T_G = Path([(PHONE[0] + PHONE[2], MID), (gateway.x, MID)])

def to_service(row):
    if cy(row) == MID:
        return Path([(gateway.x + gateway.w, MID), (SVC_X, MID)])
    return Path([(gateway.x + gateway.w, MID), (BUS_X, MID), (BUS_X, cy(row)), (SVC_X, cy(row))], radius=26)

def bus_to(row_from, row_to):
    return Path([(SVC_X, cy(row_from)), (BUS_X, cy(row_from)), (BUS_X, cy(row_to)), (SVC_X, cy(row_to))], radius=26)

def to_store(row):
    return Path([(SVC_X + SVC_W, cy(row)), (STORE_X, cy(row))])

TO_BANK = Path([(SVC_X + SVC_W, MID), (EXT_X, MID)])

REPLY = GREEN
AUDIT = BONE
PACKETS = [
    Packet(P_T_G, 7.7, CYAN, "кроп и широкий кадр", speed=120, min_dur=0.9),
    Packet(to_service("worker"), 12.4, CYAN, "extract"),
    Packet(to_service("worker").reversed(), 15.6, REPLY, "вектор и живость"),
    Packet(to_service("identity"), 17.8, CYAN, "identify"),
    Packet(to_store("identity"), 19.2, CYAN, None, min_dur=0.6),
    Packet(to_store("identity").reversed(), 20.3, REPLY, None, min_dur=0.6),
    Packet(to_service("identity").reversed(), 21.5, REPLY, "найден"),
    Packet(P_T_G.reversed(), 23.0, REPLY, "найден", speed=120, min_dur=0.9),
    Packet(P_T_G, 28.6, CYAN, f"оплата {AMOUNT}", speed=120, min_dur=0.9),
    Packet(to_service("payment"), 33.0, CYAN, "sale"),
    Packet(TO_BANK, 34.4, CYAN, "списание", min_dur=0.8),
    Packet(TO_BANK.reversed(), 36.6, REPLY, "одобрено", min_dur=0.8),
    Packet(bus_to("payment", "audit"), 38.6, AUDIT, "событие аудита"),
    Packet(to_store("audit"), 39.7, AUDIT, None, min_dur=0.6),
    Packet(to_service("payment").reversed(), 42.0, REPLY, "одобрено"),
    Packet(bus_to("audit", "log"), 42.3, AUDIT, None),
    Packet(P_T_G.reversed(), 42.9, REPLY, "одобрено", speed=120, min_dur=0.9),
]

ACTIVE = [
    (gateway, 8.3, 12.2, "запрос допущен"),
    (worker, 13.0, 17.6, "вектор и живость"),
    (identity, 18.5, 23.0, "найден"),
    (qdrant, 19.8, 21.4, "кандидаты"),
    (gateway, 29.3, 33.6, "оплата допущена"),
    (payment, 33.7, 38.4, "продажа"),
    (bank, 35.1, 38.2, "одобрено"),
    (processing, 36.0, 38.6, "не подключён"),
    (audit, 39.3, 42.0, "событие записано"),
    (postgres, 40.2, 42.0, "звено цепочки"),
    (logterm, 43.0, 46.4, "шаги видны"),
    (monitor, 43.4, 46.4, "метрики"),
]

PHONE_ACTIVE = [(3.4, 7.6, JADE), (23.6, 28.4, AMBER), (43.4, 46.6, GREEN)]

OK, ASK, NO = "ok", "ask", "no"
BADGES = [
    ("phone", OK, 4.6),
    ("gateway", OK, 9.2),
    ("bus", OK, 12.8),
    ("worker", OK, 14.2),
    ("identity", OK, 19.4),
    ("qdrant", OK, 20.4),
    ("payment", OK, 34.2),
    ("bank", OK, 35.8),
    ("proc", NO, 36.5),
    ("audit", OK, 39.8),
    ("postgres", OK, 40.6),
    ("log", OK, 43.6),
    ("monitor", OK, 44.0),
]
TAGS = [
    ("phone", "NEW9220 не проверен", 5.4),
    ("worker", "порог живости", 15.0),
    ("identity", "пороги не откалиброваны", 21.0),
    ("proc", "схема и токен", 37.2),
]
SOUND_MARKS = [(36.5, "no"), (43.8, "ok")]

def anchor_of(key):
    if key == "phone":
        x, y, w, h = PHONE
        return x + w - 6, y + 6, (x + w / 2, 742)
    if key == "bus":
        return BUS_X, BUS_TOP - 2, None
    n = {n.key: n for n in NODES}[key]
    return n.x + n.w - 4, n.y + 4, (n.x + n.w, n.y + n.h + 4)

STATE_COLOR = {OK: GREEN, ASK: AMBER, NO: CORAL}

def badge_sprite(kind, r=14):
    col = STATE_COLOR[kind]
    c = Canvas(2 * r + 8, 2 * r + 8)
    c.ellipse(4, 4, 2 * r, 2 * r, fill=col + (255,), outline=BG0 + (255,), width=2.6)
    cx = cy_ = r + 4
    ink = BG0 + (255,)
    if kind == OK:
        c.check(cx - 7, cy_ - 6.5, 14, ink, 2.8)
    elif kind == NO:
        s = 5.6
        c.line([(cx - s, cy_ - s), (cx + s, cy_ + s)], ink, 2.8)
        c.line([(cx - s, cy_ + s), (cx + s, cy_ - s)], ink, 2.8)
    else:
        c.text(cx, cy_ + 1, "?", "bold", 19, ink, anchor="mm")
    return Sprite(c.finish())

BADGE = {k: badge_sprite(k) for k in (OK, ASK, NO)}
BADGE_SMALL = {k: badge_sprite(k, 11) for k in (OK, ASK, NO)}

def tag_sprite(label):
    probe = Canvas(10, 10)
    tw = probe.text_width(label, "semibold", 14)
    w, h = tw + 44, 25
    c = Canvas(w, h)
    c.rrect(0.5, 0.5, w - 1, h - 1, h / 2, fill=mix(BG1, AMBER, 0.14) + (240,), outline=AMBER + (170,), width=1.3)
    c.ellipse(4, 3.5, 18, 18, fill=AMBER + (255,))
    c.text(13, 13, "?", "bold", 13, BG0 + (255,), anchor="mm")
    c.text(30, h / 2, label, "semibold", 14, AMBER + (255,), anchor="lm")
    return Sprite(c.finish()), w

TAG_SPRITES = {label: tag_sprite(label) for _, label, _ in TAGS}

def chip(label):
    return pill_sprite(label, JADE, size=16, h=32, check=True, pad_x=12, fill_alpha=34)

GW_CHIPS_1 = [chip(s) for s in ["сертификат терминала", "одноразовый nonce", "время запроса", "лимит запросов"]]
GW_CHIPS_2 = [chip(s) for s in ["решение этого терминала", "не старше 120 с", "только один раз"]]

def chips_at():
    out = []
    for i, sp in enumerate(GW_CHIPS_1):
        out.append((sp, gateway.x, gateway.y + gateway.h + 18 + i * 40, 9.4 + i * 0.6, 12.2))
    for i, sp in enumerate(GW_CHIPS_2):
        out.append((sp, gateway.x, gateway.y + gateway.h + 18 + i * 40, 30.0 + i * 0.6, 33.4))
    return out

CHIPS = chips_at()

def draw_static_wires(d, progress=1.0):
    segs = [
        [(PHONE[0] + PHONE[2], MID), (gateway.x, MID)],
        [(gateway.x + gateway.w, MID), (BUS_X, MID)],
        [(SVC_X + SVC_W, MID), (EXT_X, MID)],
    ]
    for row in ROWS:
        segs.append([(BUS_X, cy(row)), (SVC_X, cy(row))])
    for row in ["identity", "audit", "log"]:
        segs.append([(SVC_X + SVC_W, cy(row)), (STORE_X, cy(row))])
    for (x0, y0), (x1, y1) in segs:
        if progress > 0:
            d.line([(x0 * WS, y0 * WS), ((x0 + (x1 - x0) * progress) * WS, (y0 + (y1 - y0) * progress) * WS)], fill=WIRE, width=int(round(2.4 * WS)))
    if progress >= 1:
        bx = 1432
        y = MID
        col = mix(WIRE, CORAL, 0.35)
        while y < cy("audit") - 4:
            d.line([(bx * WS, y * WS), (bx * WS, min(y + 10, cy("audit")) * WS)], fill=col, width=int(round(2.2 * WS)))
            y += 17
        x = bx
        while x < EXT_X - 2:
            d.line([(x * WS, cy("audit") * WS), (min(x + 10, EXT_X) * WS, cy("audit") * WS)], fill=col, width=int(round(2.2 * WS)))
            x += 17

def frame_layer():
    c = Canvas(DW, DH)
    dashed_rect(c, 316, 170, 1100, 690, mix(BG1, JADE, 0.32) + (255,), 1.5, dash=10, gap=9, r=22)
    c.rrect(336, 158, 168, 26, 8, fill=BG0 + (255,))
    c.text(348, 171, "СЕРВЕР FACEPAY", "semibold", 15, mix(MUTED, JADE, 0.3) + (255,), anchor="lm")
    dashed_rect(c, 1450, 426, 372, 310, mix(BG1, MUTED, 0.28) + (255,), 1.5, dash=10, gap=9, r=22)
    c.rrect(1470, 414, 74, 26, 8, fill=BG0 + (255,))
    c.text(1482, 427, "БАНК", "semibold", 15, MUTED + (255,), anchor="lm")
    return Sprite(c.finish())

def labels_sprite():
    c = Canvas(DW, DH)
    c.text(BUS_X - 20, 236, "NATS", "semibold", 22, TEXT + (255,), anchor="rm")
    c.text(BUS_X - 20, 262, "JetStream", "regular", 16, MUTED + (255,), anchor="rm")
    c.text((PHONE[0] + PHONE[2] + gateway.x) / 2, MID + 20, "mTLS", "regular", 15, MUTED + (255,), anchor="mm")
    c.text(PHONE[0] + PHONE[2] / 2, PHONE[1] + PHONE[3] + 28, "Терминал", "semibold", 25, TEXT + (255,), anchor="mm")
    c.text(PHONE[0] + PHONE[2] / 2, PHONE[1] + PHONE[3] + 56, "Android · YuNet", "regular", 17, MUTED + (255,), anchor="mm")
    for row in ROWS:
        c.ellipse(BUS_X - 5, cy(row) - 5, 10, 10, fill=mix(BG1, JADE, 0.5) + (255,))
    return Sprite(c.finish())

def bus_sprite():
    c = Canvas(60, BUS_BOT - BUS_TOP + 20)
    c.rrect(13, 10, 34, BUS_BOT - BUS_TOP, 17, fill=mix(BG1, JADE, 0.08) + (255,), outline=mix(BG1, JADE, 0.34) + (255,), width=1.6)
    return Sprite(c.finish())

BUS = bus_sprite()
LABELS = labels_sprite()
FRAMES = frame_layer()
BG = background((0.45, 0.5))
LEGEND_POS = (1492, 204)

def legend_layer():
    c = Canvas(330, 170)
    c.rrect(1, 1, 328, 168, 16, fill=mix(BG1, BG2, 0.6) + (235,), outline=LINE + (255,), width=1.4)
    c.text(22, 30, "СОСТОЯНИЕ", "semibold", 14, MUTED + (255,), anchor="lm")
    for i, (kind, label) in enumerate([(OK, "реализовано"), (ASK, "нужно уточнить"), (NO, "ещё нет")]):
        y = 70 + i * 36
        col = STATE_COLOR[kind]
        c.ellipse(22, y - 12, 24, 24, fill=col + (255,))
        ink = BG0 + (255,)
        if kind == OK:
            c.check(28, y - 5.5, 12, ink, 2.6)
        elif kind == NO:
            c.line([(29.5, y - 4.5), (38.5, y + 4.5)], ink, 2.6)
            c.line([(29.5, y + 4.5), (38.5, y - 4.5)], ink, 2.6)
        else:
            c.text(34, y + 1, "?", "bold", 16, ink, anchor="mm")
        c.text(60, y, label, "regular", 18, TEXT + (255,), anchor="lm")
    return Sprite(c.finish())

LEGEND = legend_layer()

def build_base():
    frame = BG.copy()
    d = ImageDraw.Draw(frame)
    FRAMES.paste(frame, 0, 0)
    draw_static_wires(d)
    BUS.paste(frame, (BUS_X - 30) * WS, (BUS_TOP - 10) * WS)
    LABELS.paste(frame, 0, 0)
    PHONE_IDLE.paste(frame, (PHONE[0] - 4) * WS, (PHONE[1] - 4) * WS)
    LEGEND.paste(frame, LEGEND_POS[0] * WS, LEGEND_POS[1] * WS)
    for n in NODES:
        n.paste_idle(frame)
    return frame

BASE = build_base()
INTRO = 2.8

def intro_frame(t):
    frame = BG.copy()
    d = ImageDraw.Draw(frame)
    FRAMES.paste(frame, 0, 0, smooth((t - 0.2) / 0.9))
    draw_static_wires(d, smooth((t - 1.0) / 1.4) if t < 2.4 else 1.0)
    BUS.paste(frame, (BUS_X - 30) * WS, (BUS_TOP - 10) * WS, smooth((t - 0.6) / 0.8))
    LABELS.paste(frame, 0, 0, smooth((t - 1.4) / 0.8))
    LEGEND.paste(frame, LEGEND_POS[0] * WS, LEGEND_POS[1] * WS, smooth((t - 1.8) / 0.8))
    order = [None, gateway, worker, identity, payment, audit, logterm, qdrant, postgres, monitor, bank, processing]
    for i, n in enumerate(order):
        a = smooth((t - 0.2 - i * 0.1) / 0.6)
        dy = (1 - ease_out(clamp((t - 0.2 - i * 0.1) / 0.8))) * 16
        if n is None:
            PHONE_IDLE.paste(frame, (PHONE[0] - 4) * WS, (PHONE[1] - 4 + dy) * WS, a)
        else:
            n.paste_idle(frame, a, dy)
    return frame

CAPTIONS = [
    Caption(1, "Терминал находит лицо, выбирает лучший кадр и отправляет кроп. Вектор он не считает", 2.8, 7.4),
    Caption(2, "Шлюз проверяет сертификат терминала, одноразовый nonce, время запроса и лимиты", 7.4, 12.2),
    Caption(3, "biometric-worker заново находит лицо, считает вектор SFace и проверяет живость", 12.2, 17.6),
    Caption(4, "identity-service ищет среди всех в Qdrant: найден, не найден или неоднозначно", 17.6, 23.0),
    Caption(5, "Терминал просит улыбнуться. Улыбка и есть согласие, без неё через 15 с отказ", 23.0, 28.4, AMBER),
    Caption(6, "Шлюз пускает оплату по свежему решению этого терминала: не старше 120 с, один раз", 28.4, 32.8),
    Caption(7, "payment-adapter списывает через симулятор банка. Процессинг ISO 8583 ещё не подключён", 32.8, 38.4),
    Caption(8, "Каждое решение попадает в журнал аудита: хеш-цепочка в PostgreSQL, без фото и векторов", 38.4, 42.0),
    Caption(9, "Терминал показывает «Оплата одобрена». Консоль и Grafana видят каждый шаг", 42.0, 46.6, GREEN),
]

OVERLAY = Overlay(
    "Путь одной оплаты лицом",
    "От камеры терминала до банка. У каждого блока отмечено, готов ли он сейчас",
    9,
    CAPTIONS,
    source="Состояние по коду и docs/architecture/overview.md, декабрь 2026",
)

CAMERA = Camera([
    (0.0, 960, 540, 1.0),
    (3.0, 960, 540, 1.0),
    (7.0, 800, 540, 1.06),
    (12.0, 900, 540, 1.06),
    (17.6, 1000, 540, 1.06),
    (23.0, 860, 540, 1.05),
    (28.4, 760, 540, 1.06),
    (33.0, 1080, 540, 1.06),
    (38.4, 1060, 540, 1.06),
    (42.4, 960, 540, 1.03),
    (46.0, 960, 540, 1.0),
    (60.0, 960, 540, 1.0),
])

SUMMARY_T = 46.6
DURATION = 60.0
DASH = dot_sprite(1.8, mix(BG1, JADE, 0.55))

COLS = [
    (OK, "Реализовано", [
        "Лицо, лучший кадр, улыбка, озвучка",
        "mTLS, одноразовый nonce, лимиты",
        "Вектор SFace и живость MiniFASNet",
        "Поиск 1:N, регистрация, отзыв",
        "Аудит с хеш-цепочкой",
        "Оплата и отмена через симулятор банка",
        "Консоль, Prometheus, Grafana, CLI",
    ]),
    (ASK, "Нужно уточнить", [
        "Работа на NEW9220 (бенчмарк)",
        "Пороги на живых людях (FAR и FRR)",
        "Схема «терминал → хост банка»",
        "Поле токена в ISO 8583",
        "Стенд банка: TID, ключи, тестовые счета",
        "Сервер в контуре банка, HSM",
    ]),
    (NO, "Ещё нет", [
        "Подключение к процессингу",
        "Одноразовый токен оплаты",
        "Лимит суммы и второй фактор",
        "Уведомление клиенту",
        "Сертификация живости, пентест",
    ]),
]

def summary_sprite():
    w, h = 1560, 640
    c = Canvas(w, h, scale=1.0)
    c.rrect(1, 1, w - 2, h - 2, 26, fill=mix(BG1, BG2, 0.55) + (246,), outline=mix(LINE, JADE, 0.25) + (255,), width=1.6)
    c.text(56, 62, "ЧТО ЕСТЬ СЕЙЧАС", "semibold", 17, JADE + (255,), anchor="lm")
    c.text(56, 108, "Цепочка работает от камеры до симулятора банка", "semibold", 38, TEXT + (255,), anchor="lm")
    cw, gap = 468, 22
    for i, (kind, head, items) in enumerate(COLS):
        x = 56 + i * (cw + gap)
        y = 160
        col = STATE_COLOR[kind]
        c.rrect(x, y, cw, 432, 18, fill=mix(BG1, col, 0.06) + (255,), outline=mix(BG1, col, 0.35) + (255,), width=1.3)
        draw_state(c, kind, x + 24, y + 26, 30)
        c.text(x + 66, y + 41, head, "semibold", 24, col + (255,), anchor="lm")
        for k, item in enumerate(items):
            yy = y + 96 + k * 46
            c.ellipse(x + 30, yy - 4, 8, 8, fill=mix(BG1, col, 0.8) + (255,))
            size = 19.5
            while c.text_width(item, "regular", size) > cw - 70:
                size -= 0.5
            c.text(x + 52, yy, item, "regular", size, TEXT + (255,), anchor="lm")
    return Sprite(c.finish())

def draw_state(c, kind, x, y, d):
    col = STATE_COLOR[kind]
    c.ellipse(x, y, d, d, fill=col + (255,))
    ink = BG0 + (255,)
    cx, cy_ = x + d / 2, y + d / 2
    if kind == OK:
        c.check(cx - d * 0.25, cy_ - d * 0.23, d * 0.5, ink, 3.0)
    elif kind == NO:
        s = d * 0.19
        c.line([(cx - s, cy_ - s), (cx + s, cy_ + s)], ink, 3.0)
        c.line([(cx - s, cy_ + s), (cx + s, cy_ - s)], ink, 3.0)
    else:
        c.text(cx, cy_ + 1, "?", "bold", d * 0.66, ink, anchor="mm")

SUMMARY = summary_sprite()
DIMMER = Image.new("RGB", (OUT_W, OUT_H), BG0)

def frame_at(t):
    frame = intro_frame(t) if t < INTRO else BASE.copy()
    d = ImageDraw.Draw(frame)

    flow = (t * 46) % 28
    a_bus = smooth((t - 1.2) / 1.0)
    y = BUS_TOP + 14 + flow
    while y < BUS_BOT - 10:
        DASH.paste_center(frame, BUS_X * WS, y * WS, 0.55 * a_bus)
        y += 28

    for p in PACKETS:
        if p.active(t):
            p.draw_wire(d, t)

    for node, t0, t1, status in ACTIVE:
        node.paste_lit(frame, window(t, t0, t1, 0.35, 0.5), status)

    for t0, t1, col in PHONE_ACTIVE:
        a = window(t, t0, t1, 0.35, 0.5)
        if a > 0:
            PHONE_LIT[col].paste(frame, (PHONE[0] - 4) * WS, (PHONE[1] - 4) * WS, a)

    sx, sy = SCREEN[0], SCREEN[1]
    for i, (state, ts) in enumerate(SCREEN_TIMES):
        te = SCREEN_TIMES[i + 1][1] if i + 1 < len(SCREEN_TIMES) else 999
        a = window(t, ts, te, 0.3, 0.3) if ts > 0 else (1.0 if t < te else 1 - smooth((t - te) / 0.3))
        if t < INTRO:
            a *= smooth((t - 0.2) / 0.6)
        if a > 0:
            SCREENS[state].paste(frame, sx * WS, sy * WS, a)

    if 25.0 <= t <= 28.8:
        a = window(t, 25.0, 28.4, 0.3, 0.4)
        cx0 = SCREEN[0] + SCREEN[2] / 2
        for k in range(5):
            col = AMBER if t >= 26.0 + k * 0.3 else LINE
            cx = cx0 - 2 * 20 + k * 20
            yy = SCREEN[1] + 236
            d.ellipse([(cx - 5.5) * WS, (yy - 5.5) * WS, (cx + 5.5) * WS, (yy + 5.5) * WS], fill=mix(BG0, col, a))
        if t >= 27.4:
            ok = window(t, 27.4, 28.4, 0.25, 0.4)
            d.text((cx0 * WS, (SCREEN[1] + 262) * WS), "улыбка есть", font=font("regular", 14 * WS), fill=mix(BG0, AMBER, ok), anchor="mm")

    for sp, x, yy, t0, t1 in CHIPS:
        a = window(t, t0, t1, 0.3, 0.45)
        if a > 0:
            dy = (1 - ease_out(clamp((t - t0) / 0.4))) * 10
            sp.paste(frame, x * WS, (yy + dy) * WS, a)

    for p in PACKETS:
        if p.active(t):
            p.draw(frame, d, t)

    for key, kind, t0 in BADGES:
        if t < t0:
            continue
        u = clamp((t - t0) / 0.6)
        bx, by, _ = anchor_of(key)
        BADGE[kind].paste_center(frame, bx * WS, by * WS, smooth(u / 0.4))
        if u < 1:
            ring(d, bx, by, 14 + 26 * ease_out(u), mix(BG1, STATE_COLOR[kind], 0.9 * (1 - u)), 2.0)

    for key, label, t0 in TAGS:
        if t < t0:
            continue
        sp, w = TAG_SPRITES[label]
        _, _, pos = anchor_of(key)
        a = smooth((t - t0) / 0.5)
        dy = (1 - ease_out(clamp((t - t0) / 0.5))) * 8
        if key == "phone":
            x = pos[0] - w / 2
            y = pos[1] + 30
        else:
            x = pos[0] - w
            y = pos[1]
        sp.paste(frame, x * WS, (y + dy) * WS, a)

    out = frame.resize((OUT_W, OUT_H), Image.BICUBIC, box=CAMERA.box(t))
    OVERLAY.apply(out, t, 1.0)

    if t >= SUMMARY_T:
        a = smooth((t - SUMMARY_T) / 0.9)
        out.paste(DIMMER, (0, 0), Image.new("L", (OUT_W, OUT_H), int(200 * a)))
        dy = (1 - ease_out(clamp((t - SUMMARY_T) / 1.0))) * 24
        SUMMARY.paste(out, (OUT_W - 1560) / 2, (OUT_H - 640) / 2 + 20 + dy, a)
    return out

def render(path, ffmpeg):
    return render_video(path, ffmpeg, DURATION, frame_at)

def stills(directory, times):
    render_video(None, None, DURATION, frame_at, stills=times, still_dir=directory)
