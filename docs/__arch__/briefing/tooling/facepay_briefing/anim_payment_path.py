
from PIL import Image, ImageDraw

from .engine import (
    AMBER, BG0, BG1, BG2, BONE, CORAL, CYAN, DIM, DW, DH, JADE, LINE, MUTED, OUT_H, OUT_W, TEXT, WIRE,
    WS, Camera, Canvas, Path, Sprite, background, clamp, dot_sprite, ease_in_out, ease_out, mix,
    pill_sprite, smooth, window,
)
from .scene import Caption, Node, Overlay, Packet, icon, render_video

AMOUNT = "825,56 ₽"

BUS_X = 947
BUS_TOP, BUS_BOT = 190, 890
SVC_X, SVC_W, ROW_H = 1090, 345, 120
STORE_X, STORE_W = 1520, 320
ROWS = {"worker": 200, "identity": 370, "audit": 540, "payment": 710}
MID = 540

gateway = Node("gateway", 550, 470, 290, 140, "gateway", "HTTPS · mTLS · nonce", "shield", statuses=["запрос допущен", "оплата допущена"])
worker = Node("worker", SVC_X, ROWS["worker"], SVC_W, ROW_H, "biometric-worker", "YuNet · SFace · MiniFASNet", "scan", statuses=["вектор и живость"])
identity = Node("identity", SVC_X, ROWS["identity"], SVC_W, ROW_H, "identity-service", "поиск 1:N · пороги", "search", statuses=["найден · порог 0,40"])
audit = Node("audit", SVC_X, ROWS["audit"], SVC_W, ROW_H, "audit-service", "журнал решений", "chain", statuses=["событие записано"])
payment = Node("payment", SVC_X, ROWS["payment"], SVC_W, ROW_H, "payment-adapter", "продажа · отмена", "card", statuses=[f"продажа {AMOUNT}"])
qdrant = Node("qdrant", STORE_X, ROWS["identity"], STORE_W, ROW_H, "Qdrant", "векторы лиц", "vectors", statuses=["кандидаты найдены"])
postgres = Node("postgres", STORE_X, ROWS["audit"], STORE_W, ROW_H, "PostgreSQL", "хеш-цепочка аудита", "db", statuses=["звено цепочки +1"])
bank = Node("bank", STORE_X, ROWS["payment"], STORE_W, ROW_H, "Симулятор банка", "ISO 8583 позже", "bank", statuses=["одобрено"])
NODES = [gateway, worker, identity, audit, payment, qdrant, postgres, bank]

PHONE = (130, 340, 220, 400)
SCREEN = (142, 384, 196, 316)

def phone_sprite(lit, accent):
    x, y, w, h = PHONE
    c = Canvas(w + 8, h + 8)
    c.rrect(4, 4, w, h, 36, fill=(15, 20, 22, 255), outline=(accent if lit else (62, 78, 82)) + (255,), width=2.4 if lit else 1.8)
    c.rrect(4 + 12, 4 + 44, w - 24, h - 88, 18, fill=(8, 11, 12, 255))
    c.rrect(4 + w / 2 - 28, 4 + 20, 56, 9, 4.5, fill=(40, 50, 54, 255))
    c.ellipse(4 + w / 2 - 14, 4 + h - 32, 28, 10, fill=(34, 44, 48, 255))
    return Sprite(c.finish())

PHONE_IDLE = phone_sprite(False, JADE)
PHONE_LIT = {JADE: phone_sprite(True, JADE), AMBER: phone_sprite(True, AMBER), CYAN: phone_sprite(True, CYAN)}

def screen_sprite(state):
    sx, sy, sw, sh = SCREEN
    c = Canvas(sw, sh)
    cx = sw / 2
    colors = {"idle": DIM, "found": JADE, "check": CYAN, "smile": AMBER, "pay": CYAN}
    if state == "ok":
        c.ellipse(cx - 46, 40, 92, 92, fill=mix((8, 11, 12), JADE, 0.16) + (255,), outline=JADE + (255,), width=3)
        c.check(cx - 22, 64, 44, JADE, 5)
        c.text(cx, 176, "Оплата одобрена", "semibold", 19, TEXT + (255,), anchor="mm")
        c.text(cx, 206, AMOUNT, "semibold", 26, JADE + (255,), anchor="mm")
        return Sprite(c.finish())
    col = colors[state]
    c.ellipse(cx - 52, 18, 104, 134, outline=col + (255,), width=3)
    face = mix((8, 11, 12), col, 0.55)
    c.ellipse(cx - 21, 44, 42, 50, outline=face + (255,), width=2.2)
    c.draw.arc(c.box(cx - 40, 102, 80, 64), 200, 340, fill=face + (255,), width=int(c.p(2.2)))
    texts = {
        "idle": ("Посмотрите в камеру", "ищем лицо"),
        "found": ("Лицо найдено", "лучший кадр выбран"),
        "check": ("Проверяем…", "запрос на сервер"),
        "smile": ("Улыбнитесь", "улыбка = согласие"),
        "pay": ("Оплачиваем…", AMOUNT),
    }
    a, b = texts[state]
    c.text(cx, 182, a, "semibold", 19, (col if state != "idle" else MUTED) + (255,), anchor="mm")
    c.text(cx, 208, b, "regular", 15, MUTED + (255,), anchor="mm")
    return Sprite(c.finish())

SCREENS = {k: screen_sprite(k) for k in ["idle", "found", "check", "smile", "pay", "ok"]}
SCREEN_TIMES = [("idle", 0.0), ("found", 2.6), ("check", 3.4), ("smile", 24.4), ("pay", 30.0), ("ok", 41.3)]

P_T_G = Path([(350, MID), (550, MID)])

def to_service(y):
    return Path([(840, MID), (BUS_X, MID), (BUS_X, y), (SVC_X, y)], radius=30)

def to_store(y):
    return Path([(SVC_X + SVC_W, y), (STORE_X, y)])

def cy(row):
    return ROWS[row] + ROW_H / 2

REPLY = JADE
AUDIT = BONE
PACKETS = [
    Packet(P_T_G, 3.5, CYAN, "кроп и широкий кадр", speed=150),
    Packet(to_service(cy("worker")), 10.0, CYAN, "extract"),
    Packet(to_service(cy("worker")).reversed(), 14.2, REPLY, "вектор 128-d + живость"),
    Packet(to_service(cy("identity")), 16.2, CYAN, "identify"),
    Packet(to_store(cy("identity")), 17.9, CYAN, None, min_dur=0.6),
    Packet(to_store(cy("identity")).reversed(), 19.3, REPLY, None, min_dur=0.6),
    Packet(to_service(cy("identity")).reversed(), 20.4, REPLY, "найден"),
    Packet(to_service(cy("audit")), 22.2, AUDIT, "событие аудита"),
    Packet(to_store(cy("audit")), 23.6, AUDIT, None, min_dur=0.6),
    Packet(P_T_G.reversed(), 22.6, REPLY, "найден", speed=150),
    Packet(P_T_G, 29.6, CYAN, f"оплата {AMOUNT}", speed=150),
    Packet(to_service(cy("audit")), 33.6, AUDIT, "событие аудита"),
    Packet(to_store(cy("audit")), 35.0, AUDIT, None, min_dur=0.6),
    Packet(to_service(cy("payment")), 34.3, CYAN, "sale"),
    Packet(to_store(cy("payment")), 36.0, CYAN, "списание", min_dur=0.7),
    Packet(to_store(cy("payment")).reversed(), 37.6, REPLY, "одобрено", min_dur=0.7),
    Packet(to_service(cy("payment")).reversed(), 38.5, REPLY, "одобрено"),
    Packet(P_T_G.reversed(), 40.0, REPLY, "одобрено", speed=150),
]

ACTIVE = [
    (gateway, 4.6, 10.4, None),
    (gateway, 10.4, 21.0, "запрос допущен"),
    (worker, 11.2, 15.0, None),
    (worker, 12.6, 15.0, "вектор и живость"),
    (identity, 17.4, 21.4, None),
    (identity, 19.9, 21.4, "найден · порог 0,40"),
    (qdrant, 18.5, 20.2, "кандидаты найдены"),
    (audit, 23.4, 26.2, "событие записано"),
    (postgres, 24.2, 26.4, "звено цепочки +1"),
    (gateway, 30.9, 40.8, "оплата допущена"),
    (audit, 34.8, 37.2, "событие записано"),
    (postgres, 35.6, 37.6, "звено цепочки +1"),
    (payment, 35.5, 39.6, f"продажа {AMOUNT}"),
    (bank, 36.7, 39.0, "одобрено"),
]

PHONE_ACTIVE = [(1.8, 4.2, JADE), (23.8, 30.4, AMBER), (41.2, 60.0, JADE)]

def chip(label, color=JADE, check=True):
    return pill_sprite(label, color, size=16, h=32, check=check, pad_x=12, fill_alpha=30)

GW_CHIPS_1 = [chip(s) for s in ["mTLS-сертификат терминала", "одноразовый nonce", "время запроса", "лимит запросов"]]
GW_CHIPS_2 = [chip(s) for s in ["решение этого терминала", "не старше 120 с", "клиент активен", "расходуется один раз"]]
WORKER_CHIPS = [chip(s) for s in ["лицо найдено заново", "вектор SFace 128-d", "живость: живой"]]

def chips_at(t):
    out = []
    for i, sp in enumerate(GW_CHIPS_1):
        out.append((sp, 550, 634 + i * 40, 6.2 + i * 0.75, 9.8))
    for i, sp in enumerate(GW_CHIPS_2):
        out.append((sp, 550, 634 + i * 40, 31.6 + i * 0.7, 34.6))
    for i, sp in enumerate(WORKER_CHIPS):
        out.append((sp, STORE_X, ROWS["worker"] + 6 + i * 38, 11.8 + i * 0.7, 15.6))
    return out

CAPTIONS = [
    Caption(1, "Терминал находит лицо и шлёт кроп 112×112, широкий кадр и оценки. Вектор он не считает", 0.6, 6.0),
    Caption(2, "Шлюз проверяет сертификат терминала, одноразовый nonce, время и лимит запросов", 6.0, 10.6),
    Caption(3, "biometric-worker сам заново ищет лицо, считает вектор и проверяет живость", 10.6, 16.0),
    Caption(4, "identity-service ищет 1:N в Qdrant: найден · не найден · неоднозначно", 16.0, 22.0),
    Caption(5, "Решение уходит в аудит: хеш-цепочка в PostgreSQL, без фото, векторов и имён", 22.0, 26.4),
    Caption(6, "Терминал просит улыбнуться: улыбка и есть согласие на списание, 5 кадров подряд", 26.4, 30.8, AMBER),
    Caption(7, "Шлюз допускает оплату: решение этого терминала, ≤ 120 с, один раз → продажа", 30.8, 38.6),
    Caption(8, "Ответ банка на экране терминала. От улыбки до ответа: медиана 96 мс, p90 234 мс", 38.6, 49.0),
]

OVERLAY = Overlay(
    "Путь одной оплаты",
    "Терминал → шлюз → сервисы на NATS → банк. Порядок вызовов взят из кода",
    8,
    CAPTIONS,
    source="Время от улыбки до ответа: ручной прогон 2026-12-01, 14 оплат, отчёт demo-timing",
)

CAMERA = Camera([
    (0.0, 960, 540, 1.0),
    (2.8, 960, 540, 1.01),
    (7.0, 975, 545, 1.04),
    (14.0, 1005, 535, 1.055),
    (22.0, 990, 540, 1.05),
    (30.0, 975, 545, 1.06),
    (38.0, 1005, 545, 1.06),
    (44.0, 960, 540, 1.0),
    (49.0, 960, 540, 1.0),
])

DURATION = 49.0

def draw_static_wires(d, progress=1.0):
    col = WIRE
    segs = [
        [(350, MID), (550, MID)],
        [(840, MID), (BUS_X, MID)],
    ]
    for row in ROWS:
        segs.append([(BUS_X, cy(row)), (SVC_X, cy(row))])
    for row in ["identity", "audit", "payment"]:
        segs.append([(SVC_X + SVC_W, cy(row)), (STORE_X, cy(row))])
    for (x0, y0), (x1, y1) in segs:
        x1p = x0 + (x1 - x0) * progress
        y1p = y0 + (y1 - y0) * progress
        if progress > 0:
            d.line([(x0 * WS, y0 * WS), (x1p * WS, y1p * WS)], fill=col, width=int(round(2.4 * WS)))

def bus_sprite():
    c = Canvas(60, BUS_BOT - BUS_TOP + 20)
    c.rrect(13, 10, 34, BUS_BOT - BUS_TOP, 17, fill=mix(BG1, JADE, 0.07) + (255,), outline=mix(BG1, JADE, 0.32) + (255,), width=1.6)
    return Sprite(c.finish())

BUS = bus_sprite()

def labels_sprite():
    c = Canvas(DW, DH)
    c.text(912, 214, "NATS JetStream", "semibold", 22, TEXT + (255,), anchor="rm")
    c.text(912, 242, "запрос-ответ и события", "regular", 16, MUTED + (255,), anchor="rm")
    c.text(450, MID + 20, "HTTPS · mTLS", "regular", 15, MUTED + (255,), anchor="mm")
    c.text(240, 768, "Терминал", "semibold", 25, TEXT + (255,), anchor="mm")
    c.text(240, 798, "Android · CameraX · YuNet", "regular", 17, MUTED + (255,), anchor="mm")
    for row in ROWS:
        y = cy(row)
        c.ellipse(BUS_X - 5, y - 5, 10, 10, fill=mix(BG1, JADE, 0.5) + (255,))
    c.ellipse(BUS_X - 5, MID - 5, 10, 10, fill=mix(BG1, JADE, 0.5) + (255,))
    return Sprite(c.finish())

LABELS = labels_sprite()
BG = background((0.45, 0.5))

def build_base():
    frame = BG.copy()
    d = ImageDraw.Draw(frame)
    draw_static_wires(d)
    BUS.paste(frame, (BUS_X - 30) * WS, (BUS_TOP - 10) * WS)
    LABELS.paste(frame, 0, 0)
    PHONE_IDLE.paste(frame, (PHONE[0] - 4) * WS, (PHONE[1] - 4) * WS)
    for n in NODES:
        n.paste_idle(frame)
    return frame

BASE = build_base()

INTRO = 2.6

def intro_frame(t):
    frame = BG.copy()
    d = ImageDraw.Draw(frame)
    draw_static_wires(d, ease_in_out((t - 1.0) / 1.4))
    BUS.paste(frame, (BUS_X - 30) * WS, (BUS_TOP - 10) * WS, smooth((t - 0.6) / 0.8))
    LABELS.paste(frame, 0, 0, smooth((t - 1.4) / 0.8))
    order = [None, gateway, worker, identity, audit, payment, qdrant, postgres, bank]
    for i, n in enumerate(order):
        a = smooth((t - 0.2 - i * 0.12) / 0.6)
        dy = (1 - ease_out(clamp((t - 0.2 - i * 0.12) / 0.8))) * 16
        if n is None:
            PHONE_IDLE.paste(frame, (PHONE[0] - 4) * WS, (PHONE[1] - 4 + dy) * WS, a)
        else:
            n.paste_idle(frame, a, dy)
    return frame

DASH = dot_sprite(1.8, mix(BG1, JADE, 0.55))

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
        a = window(t, t0, t1, 0.35, 0.5)
        node.paste_lit(frame, a, status)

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

    if 25.2 <= t <= 30.6:
        a = window(t, 25.2, 30.0, 0.3, 0.5)
        for k in range(5):
            filled = t >= 27.0 + k * 0.32
            cx = 240 - 2 * 22 + k * 22
            col = AMBER if filled else (60, 70, 72)
            yy = 640
            d.ellipse([(cx - 6) * WS, (yy - 6) * WS, (cx + 6) * WS, (yy + 6) * WS], fill=mix((8, 11, 12), col, a))
        if t >= 28.6:
            ok = window(t, 28.6, 30.0, 0.25, 0.5)
            d.text((240 * WS, 668 * WS), "улыбка подтверждена", font=_f(14), fill=mix((8, 11, 12), AMBER, ok), anchor="mm")

    for sp, x, yy, t0, t1 in chips_at(t):
        a = window(t, t0, t1, 0.3, 0.45)
        if a > 0:
            dy = (1 - ease_out(clamp((t - t0) / 0.4))) * 10
            sp.paste(frame, x * WS, (yy + dy) * WS, a)

    for p in PACKETS:
        if p.active(t):
            p.draw(frame, d, t)

    out = frame.resize((OUT_W, OUT_H), Image.BICUBIC, box=CAMERA.box(t))
    OVERLAY.apply(out, t, 1.0)
    return out

def _f(px):
    from .engine import font
    return font("regular", px * WS)

def render(path, ffmpeg):
    return render_video(path, ffmpeg, DURATION, frame_at)

def stills(directory, times):
    render_video(None, None, DURATION, frame_at, stills=times, still_dir=directory)
