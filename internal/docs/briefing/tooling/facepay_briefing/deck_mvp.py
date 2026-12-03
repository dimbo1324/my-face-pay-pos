
from lxml import etree
from pptx import Presentation
from pptx.dml.color import RGBColor
from pptx.enum.text import PP_ALIGN
from pptx.util import Emu, Inches, Pt

A = "http://schemas.openxmlformats.org/drawingml/2006/main"
R = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
P = "http://schemas.openxmlformats.org/presentationml/2006/main"

TEXTS = {
    1: [("Актуально на ноябрь 2026", "Актуально на декабрь 2026")],
    2: [("Векторы лиц - отдельно от личных данных, в контуре банка", "Векторы лиц хранятся отдельно от личных данных")],
    5: [("FAIL CLOSED", "ОТКАЗ ПО УМОЛЧАНИЮ")],
    6: [("02", "01")],
    8: [("На сервер уходит только кроп лица 112×112 - эталонный вектор считает сервер своей моделью. На диск ничего не пишется.",
         "На сервер уходят кроп лица 112×112 и широкий кадр до 320 px. Вектор считает сервер своей моделью, кадры живут только в памяти.")],
    10: [("Fail closed", "Отказ по умолчанию")],
    11: [("MiniFASNet на сервере отличает живое лицо от фото и экрана", "MiniFASNet на сервере ищет признаки фото и экрана"),
         ("фото на экране телефона и распечатка получают отказ", "фото на экране: 11 попыток, 0 списаний; распечатку ещё не проверяли")],
    15: [("1 050+", "1 064")],
    16: [("MVP закрыт кодом - дальше железо и цифры", "Код MVP готов, дальше железо и цифры"),
         ("Живость на сервере, отказ фото в тестах", "Живость на сервере: 11 атак фото, 0 списаний")],
    17: [("03", "02")],
    22: [("Без этих ответов не разработка дальше невозможна!", "Без этих ответов разработка дальше не пойдёт")],
}

NOTES = {
    1: "Оплата лицом с подтверждением улыбкой на Android-терминалах: что уже работает, чего ещё нет и что нужно от вас для первого бенчмарка.",
    3: "Цель: меньше секунды от улыбки до ответа. На стенде с эмулятором медиана 96 мс, замер на настоящем терминале будет на бенчмарке. "
       "Улыбка означает явное согласие покупателя на списание: без неё деньги не списываются.",
    7: "Видео на минуту: путь одной оплаты от камеры терминала до банка. Зелёная галочка: реализовано и проверено тестами. "
       "Жёлтый вопрос: нужно уточнить с вами или проверить на железе. Красный крестик: ещё не сделано. В конце сводка по трём группам.",
    8: "Терминал только находит лицо и выбирает кадр. Решение принимает сервер по эталонной модели, с проверкой живости. "
       "Внутри сервера сервисы общаются через шину NATS. В рабочей установке сервер и биометрия стоят у банка, MVP пока работает на нашем сервере.",
    11: "Пассивная проверка: модель MiniFASNet на сервере по одному кадру. Активная: улыбка на терминале. На ручном прогоне фото на экране телефона "
        "дважды из 11 прошло проверку живости, но до списания не дошла ни одна попытка: их остановили поиск и улыбка. Распечатки ещё не проверяли. "
        "Следующий шаг: модель, обученная на снимках с камеры NEW9220, и сертифицируемая проверка.",
    16: "Код MVP готов и проверен тестами и ручным прогоном на эмуляторе. Дальше настоящее железо, пороги на живых людях и интеграция с вашим процессингом.",
}

def norm(s):
    return s.replace("—", "-").replace("–", "-")

def set_text(tf, new):
    paras = tf.paragraphs
    first = paras[0]
    runs = first.runs
    runs[0].text = new
    for r in runs[1:]:
        r._r.getparent().remove(r._r)
    for p in paras[1:]:
        p._p.getparent().remove(p._p)

def replace_exact(slide, old, new):
    for sh in slide.shapes:
        if sh.has_text_frame and sh.text_frame.text == old:
            set_text(sh.text_frame, new)
            return True
    return False

def dashes(tf):
    n = 0
    for p in tf.paragraphs:
        for r in p.runs:
            if "—" in r.text or "–" in r.text:
                r.text = norm(r.text)
                n += 1
    return n

def remove_footer(prs):
    removed = 0
    for layout in prs.slide_layouts:
        for sh in list(layout.shapes):
            if sh.has_text_frame and "Приходько" in sh.text_frame.text and "FacePay" in sh.text_frame.text:
                sh._element.getparent().remove(sh._element)
                removed += 1
    return removed

def replace_movie(slide, video, poster):
    old = [sh for sh in slide.shapes if sh.shape_type == 16]
    assert len(old) == 1
    sh = old[0]
    x, y, w, h = sh.left, sh.top, sh.width, sh.height
    rids = set()
    for el in sh._element.iter():
        for k, v in el.attrib.items():
            if k in (f"{{{R}}}link", f"{{{R}}}embed"):
                rids.add(v)
    sh._element.getparent().remove(sh._element)
    timing = slide._element.find(f"{{{P}}}timing")
    if timing is not None:
        slide._element.remove(timing)
    for rid in rids:
        slide.part.drop_rel(rid)
    m = slide.shapes.add_movie(video, x, y, w, h, poster_frame_image=poster, mime_type="video/mp4")
    m.name = "system-flow-video"
    return len(rids)

def caption(slide, x, y, w, h, s):
    tb = slide.shapes.add_textbox(Inches(x), Inches(y), Inches(w), Inches(h))
    tf = tb.text_frame
    tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
    p = tf.paragraphs[0]
    p.alignment = PP_ALIGN.CENTER
    r = p.add_run()
    r.text = s
    r.font.size = Pt(11)
    r.font.name = "Segoe UI"
    r.font.color.rgb = RGBColor(0x98, 0xA0, 0xC8)
    tb.name = "sim_caption"

def edit(src, dst, video, poster):
    prs = Presentation(src)
    print("footer shapes removed:", remove_footer(prs))
    for idx, pairs in TEXTS.items():
        s = prs.slides[idx - 1]
        for old, new in pairs:
            ok = replace_exact(s, old, new)
            print(idx, "ok" if ok else "MISSING", old[:40])
    s17 = prs.slides[16]
    for sh in s17.shapes:
        if sh.has_text_frame:
            dashes(sh.text_frame)
    n = 0
    for s in prs.slides:
        for sh in s.shapes:
            if sh.has_text_frame:
                n += dashes(sh.text_frame)
            if getattr(sh, "has_table", False) and sh.has_table:
                for row in sh.table.rows:
                    for c in row.cells:
                        n += dashes(c.text_frame)
            if sh.shape_type == 6:
                for g in sh.shapes:
                    if g.has_text_frame:
                        n += dashes(g.text_frame)
    print("runs with long dashes fixed:", n)
    for idx, text in NOTES.items():
        tf = prs.slides[idx - 1].notes_slide.notes_text_frame
        set_text(tf, text)
    for s in prs.slides:
        if s.has_notes_slide:
            dashes(s.notes_slide.notes_text_frame)
    print("media rels dropped:", replace_movie(prs.slides[6], video, poster))
    s13 = prs.slides[12]
    win = [sh for sh in s13.shapes if sh.name == "a2_window_219"][0]
    if not any(sh.name == "sim_caption" for sh in s13.shapes):
        caption(s13, Emu(win.left).inches, Emu(win.top + win.height).inches + 0.08, Emu(win.width).inches, 0.3,
                "Трасса одного запроса в консоли, режим симуляции")
    prs.save(dst)
