import math
import os

from PIL import Image, ImageFilter
from pptx.util import Inches

from .deck_lib import (
    AMBER, BG, BONE, CARD, CORAL, DIM, HEAD, JADE, JADE_DIM, LINE, MEDIA, MUTED, SH, SW, TEXT, Deck,
    bar_chart, circle, dot, first_line_mid, icon, kicker, marker, mix, phone, pill, rect, shot, table, text, title,
)
from .paths import AUDIT_ASSETS, WORK

M = MEDIA

def glow_png(color_hex, name):
    os.makedirs(WORK, exist_ok=True)
    path = WORK + f"glow-{name}.png"
    if os.path.exists(path):
        return path
    size = 600
    col = tuple(int(color_hex[i:i + 2], 16) for i in (0, 2, 4))
    alpha = Image.new("L", (size, size), 0)
    px = alpha.load()
    for y in range(size):
        for x in range(size):
            d = math.hypot(x - size / 2, y - size / 2) / (size / 2)
            v = max(0.0, 1 - d)
            px[x, y] = int(70 * v * v)
    img = Image.new("RGBA", (size, size), col + (0,))
    img.putalpha(alpha.filter(ImageFilter.GaussianBlur(6)))
    img.save(path)
    return path

def glow(slide, color, name, cx, cy, d):
    slide.shapes.add_picture(glow_png(color, name), Inches(cx - d / 2), Inches(cy - d / 2), Inches(d), Inches(d))

def card_row(s, x, y, w, kind, color, head, body, icon_d=0.5, body_size=13.5):
    icon(s, kind, color, x, first_line_mid(y, 16) + 0.14 - icon_d / 2, icon_d)
    text(s, x + icon_d + 0.22, y, w - icon_d - 0.22, 0.4, head, 16, TEXT, font=HEAD)
    text(s, x + icon_d + 0.22, y + 0.38, w - icon_d - 0.22, 0.9, body, body_size, MUTED, spacing=1.05)

def build(path):
    d = Deck()

    s = d.slide(footer=False, notes=(
        "Вторая презентация FacePay POS: что система умеет сейчас и что показало ручное тестирование 2026-12-01. "
        "Числа взяты из docs/__arch__/briefing/07-manual-audit-findings-2026-12-01.md и журналов стенда, "
        "снимки и видео сняты во время прогона (manual-audit-media)."))
    glow(s, JADE, "jade", 10.4, 3.9, 6.6)
    phone(s, M + "c03-smile-prompt-825.jpg", 8.2, 1.1, h=5.25)
    phone(s, M + "16-payment-approved.jpg", 9.95, 0.75, h=5.7)
    kicker(s, "FacePay POS", y=1.45)
    text(s, 0.7, 1.9, 7.3, 2.0, ["Оплата лицом:", "что система умеет сегодня"], 40, TEXT, font=HEAD, spacing=0.95)
    text(s, 0.7, 3.62, 6.7, 0.5, "Ручное тестирование и аудит", 20, MUTED)
    x = 0.7
    for label in ["96 мс от улыбки до ответа", "14 оплат одобрено", "0 списаний по атакам"]:
        x += pill(s, x, 5.05, label, JADE, size=12.5, h=0.4) + 0.14
    text(s, 0.7, 6.55, 7, 0.35, "Дмитрий Приходько", 13, DIM)

    s = d.slide(notes=(
        "96 и 234 мс: отчёт demo-timing по 14 оплатам (раздел 1.1). Регистрация 1,3-4,5 с: раздел 1.1. "
        "11 атак и 0 списаний: раздел 3.1 и F-03. События аудита: 46 + 42 + 19 + 3 = 110, все записаны (раздел 1.1)."))
    title(s, "Главное за одну минуту", "Коротко")
    cards = [
        ("smile", "96 мс", "медиана от улыбки до ответа", "p90 234 мс, все 14 оплат быстрее цели в 1 с"),
        ("user-plus", "1,3-4,5 с", "регистрация живого человека", "цель MVP: меньше 10 секунд"),
        ("shield-check", "0", "списаний по 11 атакам", "фото владельца на экране телефона"),
        ("link", "110", "событий аудита, все записаны", "46 распознаваний, 42 платежа и отмены, 19 регистраций, 3 отзыва"),
    ]
    cw, gap = 2.82, 0.215
    for i, (kind, big, label, detail) in enumerate(cards):
        x = 0.7 + i * (cw + gap)
        rect(s, x, 2.05, cw, 3.05, fill=CARD, line=LINE, radius=0.16)
        icon(s, kind, "jade", x + 0.3, 2.35, 0.6)
        text(s, x + 0.3, 3.02, cw - 0.5, 0.75, big, 40, JADE, font=HEAD)
        text(s, x + 0.3, 3.78, cw - 0.5, 0.55, label, 14, TEXT, font=HEAD, spacing=0.95)
        text(s, x + 0.3, 4.36, cw - 0.55, 0.7, detail, 12, MUTED, spacing=1.0)
    rect(s, 0.7, 5.4, 11.93, 1.25, fill=mix(BG, AMBER, 0.07), line=mix(BG, AMBER, 0.45), radius=0.16)
    icon(s, "triangle-alert", "amber", 1.0, 5.72, 0.6)
    text(s, 1.85, 5.62, 10.5, 0.4, "Три критичные находки и что с ними сейчас", 16, TEXT, font=HEAD)
    text(s, 1.85, 6.0, 10.6, 0.55,
         "Две исправлены в коде: улыбка засчитывалась без улыбки, одно лицо регистрировалось дважды. Третья открыта: "
         "фото на экране дважды прошло проверку живости, это решит калибровка на настоящем терминале.", 13.5, MUTED)

    s = d.slide(notes=(
        "Кадры одной оплаты на 825,56 ₽ из прогона: «Проверяем…», «Улыбнитесь, чтобы оплатить» (кадр клипа c03), "
        "«Оплата одобрена». Банк в MVP заменяет симулятор внутри payment-adapter, ISO 8583 подключим позже (D-22)."))
    title(s, "Что это за продукт", "Продукт")
    rows = [
        ("smile", "Оплата лицом и улыбкой", "Покупатель смотрит в камеру терминала и улыбается. Улыбка и есть согласие на списание."),
        ("scan-face", "Терминал ищет, сервер решает", "Терминал находит лицо и лучший кадр. Узнавание, живость и решение остаются на сервере."),
        ("shield-check", "До банка всё настоящее", "Шлюз с mTLS и защитой от повторов, распознавание, аудит. Банк пока заменяет симулятор."),
        ("circle-check", "Только открытые компоненты", "Модели и библиотеки под лицензиями, которые разрешают закрытую продажу."),
    ]
    for i, (kind, head, body) in enumerate(rows):
        card_row(s, 0.7, 2.05 + i * 1.18, 4.75, kind, "jade", head, body)
    shots = [("15-payment-verifying.jpg", "1", "Узнаём"), ("c03-smile-prompt-825.jpg", "2", "Улыбка"), ("16-payment-approved.jpg", "3", "Одобрено")]
    for i, (f, n, label) in enumerate(shots):
        x = 5.75 + i * 2.42
        (fx, fy, fw, fh), _ = phone(s, M + f, x, 2.0, h=3.85)
        circle(s, fx + fw / 2 - 0.62, 6.2, 0.36, fill=mix(BG, JADE, 0.16), line=JADE)
        text(s, fx + fw / 2 - 0.62, 6.2, 0.36, 0.36, n, 13, JADE, font=HEAD, align="c", anchor="m")
        text(s, fx + fw / 2 - 0.18, 6.2, 1.5, 0.36, label, 15, TEXT, font=HEAD, anchor="m")

    s = d.slide(footer=False, notes=(
        "Анимация: путь одной оплаты в том порядке, в каком его проходит код. Терминал, шлюз (HTTPS, mTLS, nonce, время, лимит), "
        "NATS, biometric-worker (вектор и живость), identity-service (поиск в Qdrant), аудит, улыбка, оплата. "
        "Шлюз пропускает оплату, только если решение принадлежит этому терминалу, не старше 120 с и ещё не использовано. "
        "Дальше payment-adapter и симулятор банка."))
    s.shapes.add_movie(AUDIT_ASSETS + "09-facepay-payment-path.mp4", 0, 0, Inches(SW), Inches(SH), poster_frame_image=AUDIT_ASSETS + "09-facepay-payment-path-poster.png", mime_type="video/mp4")

    s = d.slide(notes="Подтверждения: разделы 1.1 и 3.1 документа аудита. Снимки банка и Grafana лежат в manual-audit-media/stills.")
    title(s, "Что система умеет сейчас", "Проверено на прогоне")
    caps = [
        ("user-plus", "Регистрация с согласием", "Сначала текст согласия, потом съёмка. Ответ за 1,3-4,5 с. Повтор того же лица отклонён в 13 случаях из 15."),
        ("smile", "Оплата лицом и улыбкой", "14 оплат одобрено. От улыбки до ответа: медиана 96 мс, p90 234 мс."),
        ("undo-2", "Отмена и возврат", "4 отмены, деньги вернулись на счёт. В банке видна запись «Void, refund»."),
        ("shield-check", "Отказ без списания", "Нет средств, неоднозначный ответ, нет улыбки, лицо не живое: деньги ни разу не тронуты."),
        ("user-x", "Отзыв биометрии", "Человек удалён, векторов 0, имя не хранится. После отзыва терминал отвечает «Мы вас не нашли» (2 из 2)."),
        ("activity", "Аудит и наблюдаемость", "Хеш-цепочка решений, 5 дашбордов Grafana, консоль. В журналах нет фото, векторов и имён."),
    ]
    cw, ch_, gx, gy = 3.85, 2.2, 0.19, 0.22
    for i, (kind, head, body) in enumerate(caps):
        x = 0.7 + (i % 3) * (cw + gx)
        y = 2.05 + (i // 3) * (ch_ + gy)
        rect(s, x, y, cw, ch_, fill=CARD, line=LINE, radius=0.16)
        icon(s, kind, "jade", x + 0.3, y + 0.3, 0.6)
        text(s, x + 1.08, y + 0.27, cw - 1.3, 0.66, head, 16, TEXT, font=HEAD, anchor="m", spacing=0.95)
        text(s, x + 0.3, y + 1.08, cw - 0.6, 1.05, body, 13.5, MUTED, spacing=1.05)

    s = d.slide(notes="Раздел 2 «Среда прогона» документа аудита: 2026-12-01, 19:13-22:37 UTC (16:13-19:37 по Монтевидео).")
    title(s, "Как проверяли", "Метод")
    kv = [
        ("Когда", "2026-12-01, 19:13-22:37 UTC: весь план от запуска стенда до отчётов"),
        ("Стенд", "Все сервисы в Docker на ноутбуке с Windows 11, запуск командой facepay-stand up"),
        ("Терминал", "Эмулятор Android 10, камера ноутбука 640×480, отладочная сборка"),
        ("Модели", "На сервере YuNet, SFace (вектор 128) и MiniFASNet, на терминале только YuNet"),
        ("Пороги", "Совпадение 0,40, зазор 0,05, дубль 0,60, живость 0,8. Не откалиброваны"),
        ("Кто", "Владелец проекта: своё лицо, своё фото на экране телефона, отзыв самого себя"),
        ("Что смотрели", "Экраны терминала и банка, Grafana, консоль, журнал аудита, отчёт demo-timing"),
    ]
    for i, (k, v) in enumerate(kv):
        y = 2.0 + i * 0.66
        rect(s, 0.7, y, 8.4, 0.58, fill=CARD if i % 2 == 0 else BG, line=None, radius=0.1)
        text(s, 0.9, y, 1.6, 0.58, k, 13, MUTED, font=HEAD, anchor="m")
        text(s, 2.55, y, 6.45, 0.58, v, 14, TEXT, anchor="m")
    (fx, fy, fw, fh), _ = phone(s, M + "07-readiness.jpg", 9.8, 1.9, h=4.4)
    text(s, fx - 0.4, fy + fh + 0.1, fw + 0.8, 0.35, "Экран «Готовность смены» перед прогоном", 12, MUTED, align="c")

    s = d.slide(notes="Раздел 3.1 «Цифры прогона». Зелёный: прошло. Красный: правильный отказ. Жёлтый: ложный отказ живому человеку.")
    title(s, "Что произошло за прогон", "Цифры")
    cats = ["Оплат одобрено", "Отменено, деньги вернулись", "Атаки фото на экране", "Улыбка не распознана",
            "Не удалось определить точно", "Недостаточно средств", "Не найден после отзыва", "Отказ живости владельцу",
            "«Оплатить другим способом»"]
    vals = [14, 4, 11, 8, 4, 3, 2, 10, 3]
    cols = [JADE, JADE_DIM, CORAL, CORAL, CORAL, CORAL, CORAL, AMBER, DIM]
    bar_chart(s, 0.55, 1.85, 7.9, 5.0, cats, vals, cols, font_size=13, gap=45, max_val=16)
    rect(s, 8.85, 2.0, 3.78, 2.75, fill=CARD, line=LINE, radius=0.16)
    icon(s, "user-plus", "jade", 9.1, 2.22, 0.5)
    text(s, 9.75, 2.22, 2.8, 0.5, "Регистрации", 16, TEXT, font=HEAD, anchor="m")
    text(s, 9.1, 2.9, 3.35, 1.8, [
        [("3 ", {"color": AMBER, "font": HEAD}), ("успешных, все одно лицо (F-02)", {})],
        [("13 ", {"color": JADE, "font": HEAD}), ("повторов отклонены как дубль", {})],
        [("4 ", {"color": AMBER, "font": HEAD}), ("отказа живости: лицо у края кадра", {})],
    ], 13.5, TEXT, after=6)
    rect(s, 8.85, 4.95, 3.78, 1.75, fill=CARD, line=LINE, radius=0.16)
    leg = [(JADE, "прошло"), (CORAL, "правильный отказ, деньги не тронуты"), (AMBER, "ложный отказ живому человеку")]
    for i, (c, l) in enumerate(leg):
        top = 5.2 + i * 0.45
        dot(s, 9.1, top, 12.5, 0.18, c)
        text(s, 9.45, top, 3.1, 0.38, l, 12.5, MUTED)

    s = d.slide(notes=(
        "Клип c08: чувствительность «Низкая», сначала спокойное лицо, потом улыбка, оплата 66,55 ₽ одобрена. "
        "Время из отчёта demo-timing по журналам терминала, 14 оплат 2026-12-01. Цель D-37: меньше 1 с. Замер на эмуляторе."))
    title(s, "Оплата улыбкой: 96 мс от улыбки до ответа", "Скорость")
    glow(s, JADE, "jade", 2.35, 4.4, 5.0)
    phone(s, M + "clip-smile-approved-first.jpg", 0.85, 1.9, h=4.85, movie=M + "clip-smile-approved.mp4", poster=M + "clip-smile-approved-first.jpg")
    bar_chart(s, 4.2, 1.95, 8.4, 2.6, ["Медиана", "p90", "Цель MVP"], [96, 234, 1000], [JADE, JADE_DIM, LINE],
              number_format='0" мс"', font_size=14, gap=40, max_val=1150)
    rows = [
        ("circle-check", "jade", "14 из 14 оплат быстрее 1 секунды", "Критерий D-37 выполнен на стенде с эмулятором. На терминале проверим на бенчмарке."),
        ("smile", "amber", "Сначала спокойно, потом улыбка", "Терминал запоминает спокойное лицо и ждёт улыбку 5 кадров подряд."),
    ]
    for i, (kind, col, head, body) in enumerate(rows):
        card_row(s, 4.45, 4.85 + i * 1.0, 8.0, kind, col, head, body)

    s = d.slide(notes="Кадры 13, 14, 31, раздел 3.1 и F-02. Отзыв: человек 186b2031 удалён, затем дважды «Мы вас не нашли» (22:23:31 и 22:26:55 UTC).")
    title(s, "Регистрация, повтор и отзыв", "Жизненный цикл клиента")
    items = [
        ("13-enrollment-enrolled-186b2031.jpg", "Зарегистрирован", "за 1,3-4,5 с, после согласия клиента", JADE),
        ("14-enrollment-already-enrolled.jpg", "Повтор: «уже зарегистрирован»", "13 из 15, два повтора прошли (F-02, исправлено)", AMBER),
        ("31-revoked-not-found.jpg", "После отзыва: «не нашли»", "шаблоны удалены, векторов 0, имя не хранится", JADE),
    ]
    for i, (f, head, body, col) in enumerate(items):
        cx = 2.35 + i * 4.3
        phone(s, M + f, cx - 1.15, 1.85, h=3.95)
        text(s, cx - 1.9, 6.0, 3.8, 0.4, head, 15.5, col, font=HEAD, align="c")
        text(s, cx - 1.9, 6.38, 3.8, 0.5, body, 12.5, MUTED, align="c")
        if i < 2:
            text(s, cx + 1.35, 3.55, 0.9, 0.6, "→", 30, DIM, align="c", anchor="m")

    s = d.slide(footer=False, notes=(
        "Анимация: четыре проверки подряд. Верхняя дорожка: живой владелец. При оплате 6 отказов живости, "
        "4 «неоднозначно» и 2 «не найден» после отзыва, 7 «улыбка не распознана», 3 «недостаточно средств», 14 одобрено. "
        "Нижняя дорожка: окно атаки фото на экране. 9 остановила живость, 1 не найден, 1 узнан, но без улыбки. Списано 0. "
        "Всего «улыбка не распознана» 8 раз, один из них в окне атаки."))
    s.shapes.add_movie(AUDIT_ASSETS + "10-facepay-fail-closed.mp4", 0, 0, Inches(SW), Inches(SH), poster_frame_image=AUDIT_ASSETS + "10-facepay-fail-closed-poster.png", mime_type="video/mp4")

    s = d.slide(notes="Кадры 21, 22, 24, 30, 31 из прогона. Числа из раздела 3.1 (атаки: живость отбила 9 из 11, F-03).")
    title(s, "Отказ всегда без списания", "Как это видит покупатель")
    refs = [
        ("21-insufficient-funds.jpg", "3", "Недостаточно средств"),
        ("22-ambiguous-two-templates.jpg", "4", "Не удалось определить точно"),
        ("24-low-no-smile-refused.jpg", "8", "Улыбка не распознана"),
        ("30-attack-presence-not-confirmed.jpg", "9", "Фото на экране: присутствие не подтверждено"),
        ("31-revoked-not-found.jpg", "2", "Не найден после отзыва"),
    ]
    pw = 2.16
    for i, (f, n, label) in enumerate(refs):
        x = 0.72 + i * (pw + 0.29)
        (fx, fy, fw, fh), _ = phone(s, M + f, x, 1.85, h=3.75)
        text(s, fx, 5.75, fw, 0.5, n, 26, CORAL, font=HEAD, align="c")
        text(s, fx - 0.1, 6.25, fw + 0.2, 0.6, label, 12.5, MUTED, align="c")

    s = d.slide(notes=(
        "Клип c10 с 6-й секунды: фото владельца на экране телефона. Раздел 3.1 и F-03: 9 раз LivenessFailed, 2 раза verdict Live. "
        "В 22:20:32 UTC лицо не найдено, в 22:19:49 UTC узнано, затем «Улыбка не распознана». Калибровка пройдёт на NEW9220."))
    title(s, "Атака фото на экране: 11 попыток, 0 списаний", "Атаки", CORAL)
    glow(s, CORAL, "coral", 2.35, 4.4, 5.0)
    phone(s, M + "clip-screen-attack-first.jpg", 0.85, 1.9, h=4.85, movie=M + "clip-screen-attack.mp4", poster=M + "clip-screen-attack-first.jpg")
    funnel = [
        (11, "попыток с фото владельца на экране телефона", BONE),
        (9, "остановила проверка живости", CORAL),
        (1, "прошла живость, но лицо не найдено", CORAL),
        (1, "узнана как владелец, но без улыбки", CORAL),
        (0, "списаний", JADE),
    ]
    full = 7.4
    for i, (n, label, col) in enumerate(funnel):
        y = 2.0 + i * 0.66
        bw = max(0.12, full * n / 11)
        rect(s, 4.45, y, full, 0.5, fill=CARD, line=None, radius=0.1)
        rect(s, 4.45, y, bw, 0.5, fill=mix(BG, col, 0.75), line=None, radius=0.1)
        text(s, 4.6, y, 0.6, 0.5, str(n), 17, BG if bw >= 0.5 else col, font=HEAD, anchor="m")
        if n >= 3:
            text(s, 5.2, y, 6.5, 0.5, label, 14, BG, font=HEAD, anchor="m")
        else:
            text(s, 4.45 + max(bw, 0.55) + 0.18, y, 6.0, 0.5, label, 14, TEXT, anchor="m")
    rect(s, 4.45, 5.45, 8.18, 1.3, fill=mix(BG, AMBER, 0.07), line=mix(BG, AMBER, 0.45), radius=0.16)
    icon(s, "triangle-alert", "amber", 4.7, 5.78, 0.6)
    text(s, 5.5, 5.6, 7.0, 0.4, "Слабое место: живость пропустила 2 атаки из 11 (F-03)", 15, TEXT, font=HEAD)
    text(s, 5.5, 5.98, 7.0, 0.7, "Деньги уберегли поиск лица и проверка улыбки. Видео, где владелец улыбается, улыбка не остановит, "
         "поэтому нужна калибровка на терминале NEW9220 и проверка живости на самом терминале.", 12.5, MUTED)

    s = d.slide(notes="F-01, F-02, F-03: раздел 4 документа аудита. Что исправлено: раздел 0.")
    title(s, "Три критичные находки аудита", "Находки", CORAL)
    finds = [
        ("23-medium-approved-without-smile.jpg", "F-01", "Улыбка засчитывалась без улыбки",
         "«Высокая»: 3 подтверждения через 3,0-3,6 с после подсказки, а улыбка была одна. «Средняя»: 2 оплаты за 1,8 и 1,2 с без улыбки, деньги списаны.",
         True, "Исправлено"),
        ("20-duplicate-enrolled-a9f00e8f.jpg", "F-02", "Одно лицо, два клиента",
         "Порог дубля 0,60 был выше порога совпадения 0,40: 2 повтора из 15 зарегистрированы, со второго «клиента» списано 82 556,21 ₽.",
         True, "Исправлено"),
        ("29-attack-phone-in-oval.jpg", "F-03", "Фото на экране прошло живость",
         "2 атаки из 11 признаны живыми. Денег не списано: остановили поиск лица и требование улыбки.",
         False, "Открыто: калибровка на терминале"),
    ]
    cw = 3.85
    for i, (f, tag, head, body, fixed, status) in enumerate(finds):
        x = 0.7 + i * (cw + 0.19)
        rect(s, x, 1.95, cw, 4.85, fill=CARD, line=LINE, radius=0.16)
        pill(s, x + 0.28, 2.2, f"{tag}, критично", CORAL, size=11.5, h=0.32)
        text(s, x + 0.28, 2.68, 2.35, 0.95, head, 17, TEXT, font=HEAD, spacing=0.98)
        phone(s, M + f, x + cw - 1.07, 2.2, h=1.6)
        text(s, x + 0.28, 3.95, cw - 0.5, 1.75, body, 12.5, MUTED, spacing=1.05)
        col = "jade" if fixed else "amber"
        rect(s, x + 0.2, 5.88, cw - 0.4, 0.68, fill=mix(BG, JADE if fixed else AMBER, 0.1), line=None, radius=0.12)
        icon(s, "circle-check" if fixed else "triangle-alert", col, x + 0.36, 5.88 + 0.34 - 0.2, 0.4, ring=False)
        text(s, x + 0.92, 5.88, cw - 1.2, 0.68, status, 13, JADE if fixed else AMBER, font=HEAD, anchor="m")

    s = d.slide(notes=(
        "Клип c06: чувствительность «Средняя», прогон 2026-12-01. Две оплаты подряд подтверждены без улыбки, деньги списаны. "
        "«Было» описано в F-01 «Как устроено сейчас», «Стало» в разделе 0, пункт 2 (тесты на дрожание точек)."))
    title(s, "Улыбка без улыбки: было и стало", "F-01", AMBER)
    glow(s, AMBER, "amber", 2.35, 4.4, 5.0)
    phone(s, M + "clip-medium-no-smile-first.jpg", 0.85, 1.9, h=4.85, movie=M + "clip-medium-no-smile.mp4", poster=M + "clip-medium-no-smile-first.jpg")
    cols_ = [
        ("Было на прогоне", CORAL, "circle-x", "coral", [
            "Спокойное лицо по первым 3 кадрам",
            "Улыбка: 2 кадра подряд",
            "По умолчанию «Средняя» (+14 %)",
            "Подсказка только «Улыбнитесь»",
            "Числа улыбки в журнал не пишутся",
        ]),
        ("Стало после исправления", JADE, "circle-check", "jade", [
            "Спокойное лицо: не меньше 1 с и 5 кадров",
            "Улыбка: 5 кадров подряд",
            "По умолчанию «Низкая» (+20 %)",
            "«Сначала спокойно посмотрите в камеру, потом улыбнитесь»",
            "В журнале проценты и кадры, без геометрии лица",
        ]),
    ]
    for i, (head, col, kind, cname, lines) in enumerate(cols_):
        x = 4.45 + i * 4.18
        rect(s, x, 1.95, 4.0, 3.75, fill=CARD, line=mix(BG, col, 0.45), radius=0.16)
        text(s, x + 0.3, 2.15, 3.4, 0.45, head, 16, col, font=HEAD)
        for k, line in enumerate(lines):
            top = 2.72 + k * 0.57
            marker(s, kind, cname, x + 0.3, top, 13, 0.27)
            text(s, x + 0.72, top, 3.15, 0.55, line, 13, TEXT, spacing=1.0)
    rect(s, 4.45, 5.9, 8.18, 0.85, fill=CARD, line=LINE, radius=0.14)
    text(s, 4.7, 5.9, 7.8, 0.85,
         "Проверка: на «Низкой» 0 ложных подтверждений в 40 сериях по 600 кадров при дрожании точек ±6-8 %. "
         "При сильном движении головы 1 серия из 40 дала ложное подтверждение: полной защиты нет, порог подберём на терминале.", 12.5, MUTED, anchor="m")

    s = d.slide(notes="Раздел 0 документа аудита (девять пунктов) и docs/architecture/security.md (ночной аудит безопасности). Гейт: cargo xtask gate.")
    title(s, "Что исправлено 2026-12-02", "Исправления")
    fixes = [
        ("F-02", "Порог дубля не выше порога совпадения (оба 0,40), иначе сервис не запустится"),
        ("F-01, F-04", "Улыбка: спокойное лицо от 1 с, 5 кадров подтверждения, «Низкая» и новая подсказка"),
        ("F-08", "Решение по улыбке пишется одной строкой в журнал: только проценты и кадры"),
        ("F-05", "Сторож камеры: после 8 с пустых кадров «Камера недоступна», в сеть ничего не уходит"),
        ("F-06", "Проверка соединения: один повтор через 300 мс и понятное сообщение"),
        ("F-07", "Консоль стенда проверяет здоровье настоящих сервисов по их адресам"),
        ("M-01", "Админ-доступ к консоли по mTLS одной командой facepay-stand admin"),
        ("D-01…10", "План ручного теста и протокол бенчмарка обновлены по находкам"),
        ("Безопасность", "Близкий второй кандидат ниже порога даёт «неоднозначно», имя клиента до 80 символов"),
    ]
    for i, (tag, body) in enumerate(fixes):
        col_i, row_i = i % 2, i // 2
        x = 0.7 + col_i * 6.0
        top = 1.98 + row_i * 0.78
        marker(s, "circle-check", "jade", x, top, 13, 0.3)
        text(s, x + 0.48, top + 0.02, 1.35, 0.4, tag, 12, JADE, font=HEAD)
        text(s, x + 1.85, top, 4.0, 0.7, body, 13, TEXT, spacing=1.0)
    rect(s, 0.7, 6.05, 11.93, 0.72, fill=mix(BG, JADE, 0.08), line=mix(BG, JADE, 0.4), radius=0.14)
    text(s, 0.95, 6.05, 11.5, 0.72, [[("Полный гейт зелёный: ", {"font": HEAD, "color": JADE}),
                                      ("12 этапов, 1 064 теста Rust, 578 тестов Android, форматирование, линтеры, лицензии", {})]],
         14, TEXT, anchor="m")

    s = d.slide(notes="Grafana (кадры 34 и 35, обрезаны до панелей) и экран симулятора банка (кадр 18), прогон 2026-12-01.")
    title(s, "Всё видно: метрики, аудит, банк", "Наблюдаемость")
    w1, h1 = shot(s, M + "35-grafana-gateway.jpg", 0.7, 1.95, w=6.3)
    text(s, 0.7, 1.95 + h1 + 0.1, 6.3, 0.35, "Grafana, шлюз: запросы по маршрутам, задержка p95, исходы распознаваний", 12, MUTED)
    w3, h3 = shot(s, M + "18-bank-debit-and-void.jpg", 7.4, 1.95, w=5.23)
    text(s, 7.4, 1.95 + h3 + 0.1, 5.23, 0.35, "Симулятор банка: списание 825,56 ₽ и возврат при отмене", 12, MUTED)
    notes3 = [
        ("layout-dashboard", "5 дашбордов Grafana", "шлюз, биометрия, платежи, аудит и очередь событий, железо"),
        ("link", "Журнал аудита", "хеш-цепочка решений, проверка audit-verify, подписанные якоря"),
        ("eye-off", "Ничего лишнего в журналах", "поиск фото, векторов и имён по out/logs ничего не нашёл"),
    ]
    for k, (kind, head, body) in enumerate(notes3):
        x = 0.7 + k * 4.04
        rect(s, x, 5.72, 3.85, 1.05, fill=CARD, line=LINE, radius=0.14)
        icon(s, kind, "jade", x + 0.22, 5.95, 0.56)
        text(s, x + 0.95, 5.83, 2.8, 0.35, head, 14, TEXT, font=HEAD)
        text(s, x + 0.95, 6.17, 2.8, 0.55, body, 11.5, MUTED, spacing=1.0)

    s = d.slide(notes="F-10, F-03, F-09, раздел 0 «Что осталось» и docs/architecture/security.md: R1, R4, R6, R8.")
    title(s, "Что ещё не доказано", "Открытые вопросы", AMBER)
    gaps = [
        ("gauge", "Пороги не откалиброваны", "Отчёт calibrate: на этих данных порог без ложного допуска 0,42, а стоит 0,40. Данных мало: 30 своих попыток и 11 атак, нужно от 20 в каждой группе."),
        ("scan-eye", "Живость не доказана", "Прошли 2 атаки из 11. Распечатку и чужих людей не проверяли. Модели живости на терминале нет."),
        ("smartphone", "Не настоящий терминал", "Эмулятор и камера ноутбука 640×480. Исправления улыбки и камеры вживую ещё не проверены."),
        ("credit-card", "Сумма и банк", "Сумма не привязана к решению об узнавании, лимитов нет. Банк пока симулятор, ISO 8583 впереди."),
        ("file-check", "Право и согласие", "Правовое основание для биометрии в Уругвае не подтверждено, текст согласия демонстрационный."),
        ("smile", "Улыбка не идеальна", "При сильном движении головы тест дал 1 ложное подтверждение на 40 серий."),
    ]
    cw, ch_ = 5.9, 1.42
    for i, (kind, head, body) in enumerate(gaps):
        x = 0.7 + (i % 2) * (cw + 0.13)
        y = 1.95 + (i // 2) * (ch_ + 0.17)
        rect(s, x, y, cw, ch_, fill=CARD, line=LINE, radius=0.14)
        icon(s, kind, "amber", x + 0.25, y + 0.28, 0.56)
        text(s, x + 1.05, y + 0.18, cw - 1.25, 0.4, head, 15.5, TEXT, font=HEAD)
        text(s, x + 1.05, y + 0.56, cw - 1.25, 0.85, body, 12.5, MUTED, spacing=1.02)

    s = d.slide(notes="docs/__arch__/briefing/03-first-benchmark.md: критерии успеха взяты из критериев остановки MVP. Визит 2026-12-03, терминал NEW9220.")
    title(s, "Бенчмарк 2026-12-03 на терминале NEW9220", "Дальше")
    rows = [
        ["Критерий", "Цель", "Стенд и эмулятор"],
        ["Регистрация нового человека", "< 10 с", ("1,3-4,5 с", JADE)],
        ["От улыбки до ответа, офисный свет", "< 1 с, 9 из 10", ("медиана 96 мс, 14 из 14", JADE)],
        ["Фото на экране и распечатка", "0 прошедших", ("2 из 11 прошли живость, 0 списаний", AMBER)],
        ["Ложные узнавания в группе людей", "0", ("не проверялось", MUTED)],
        ["Пороги меняются без пересборки", "работает", ("стенд поднят с порогами 0,40 и 0,40", JADE)],
        ["После отзыва «не найден»", "работает", ("2 из 2", JADE)],
    ]
    table(s, 0.7, 1.95, 11.93, [4.6, 2.6, 4.73], rows, font_size=14, row_h=0.58)
    text(s, 0.7, 6.2, 11.9, 0.6,
         "Главное на бенчмарке: цифры с настоящего железа. Серии своих, чужих и атак (от 20 в каждой группе) для отчёта calibrate, "
         "скорость на терминале и паспорт устройства.", 13, MUTED)

    s = d.slide(footer=False, notes="Итог. Источники те же: документ аудита 07, раздел 0, и протокол бенчмарка 03.")
    glow(s, JADE, "jade", 10.75, 3.9, 6.4)
    phone(s, M + "26-low-smile-approved.jpg", 9.45, 0.85, h=5.6)
    kicker(s, "Итог", y=1.05)
    text(s, 0.7, 1.4, 8.2, 1.3, ["Система работает", "и умеет говорить «нет»"], 34, TEXT, font=HEAD, spacing=0.95)
    finals = [
        ("circle-check", "jade", "Путь от камеры до банка работает", "14 оплат одобрено, медиана от улыбки до ответа 96 мс."),
        ("shield-check", "jade", "Отказ по умолчанию", "Любая ошибка или сомнение означает отказ без списания. Атаки не списали ни рубля."),
        ("gauge", "amber", "Следующий шаг: цифры с терминала", "Калибровка порогов и живости на NEW9220, бенчмарк 2026-12-03."),
    ]
    for i, (kind, col, head, body) in enumerate(finals):
        card_row(s, 0.7, 3.0 + i * 1.1, 8.0, kind, col, head, body, icon_d=0.56, body_size=14)
    text(s, 0.7, 6.55, 8, 0.35, "Дмитрий Приходько", 13, DIM)

    d.save(path)
    print("slides", d.n)
