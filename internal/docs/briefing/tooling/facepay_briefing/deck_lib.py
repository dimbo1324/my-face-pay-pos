import copy
import os

from lxml import etree
from PIL import Image
from pptx import Presentation
from pptx.chart.data import CategoryChartData
from pptx.dml.color import RGBColor
from pptx.enum.chart import XL_CHART_TYPE, XL_LABEL_POSITION
from pptx.enum.shapes import MSO_SHAPE
from pptx.enum.text import MSO_ANCHOR, PP_ALIGN
from pptx.oxml.ns import qn
from pptx.util import Emu, Inches, Pt

from .paths import AUDIT_MEDIA, SLIDE_ICONS, WORK

MEDIA = AUDIT_MEDIA
LUCIDE = SLIDE_ICONS
TINTED = WORK + "tinted/"

def rgb(h):
    return RGBColor.from_string(h)

BG = "0B1012"
CARD = "141C1F"
CARD2 = "182226"
LINE = "26343A"
TEXT = "E9EFEC"
MUTED = "8FA19B"
DIM = "61706B"
JADE = "2FD7A1"
JADE_DIM = "1C8A68"
AMBER = "F5B544"
CORAL = "FF6A5C"
CYAN = "4CC9E0"
BONE = "D6E0DC"

HEAD = "Segoe UI Semibold"
BODY = "Segoe UI"
SW, SH = 13.333, 7.5

class Deck:
    def __init__(self):
        self.prs = Presentation()
        self.prs.slide_width = Inches(SW)
        self.prs.slide_height = Inches(SH)
        self.layout = self.prs.slide_layouts[6]
        self.n = 0

    def slide(self, notes=None, footer=True):
        s = self.prs.slides.add_slide(self.layout)
        self.n += 1
        fill = s.background.fill
        fill.solid()
        fill.fore_color.rgb = rgb(BG)
        if footer:
            text(s, SW - 1.7, 7.02, 1.0, 0.3, str(self.n), 10, DIM, align="r")
        if notes:
            s.notes_slide.notes_text_frame.text = notes
        return s

    def save(self, path):
        self.prs.save(path)

def _font(run, size, color, font=BODY, bold=False, italic=False):
    run.font.size = Pt(size)
    run.font.color.rgb = rgb(color)
    run.font.name = font
    run.font.bold = bold
    run.font.italic = italic

def text(slide, x, y, w, h, content, size=16, color=TEXT, font=BODY, align="l", anchor="t", spacing=None, after=0, bold=False, tracking=0):
    """content: str, or list of paragraphs; a paragraph is str or list of (text, opts) runs."""
    tb = slide.shapes.add_textbox(Inches(x), Inches(y), Inches(w), Inches(h))
    tf = tb.text_frame
    tf.word_wrap = True
    tf.margin_left = tf.margin_right = tf.margin_top = tf.margin_bottom = 0
    tf.vertical_anchor = {"t": MSO_ANCHOR.TOP, "m": MSO_ANCHOR.MIDDLE, "b": MSO_ANCHOR.BOTTOM}[anchor]
    paras = content if isinstance(content, list) else [content]
    for i, para in enumerate(paras):
        p = tf.paragraphs[0] if i == 0 else tf.add_paragraph()
        p.alignment = {"l": PP_ALIGN.LEFT, "c": PP_ALIGN.CENTER, "r": PP_ALIGN.RIGHT}[align]
        if spacing:
            p.line_spacing = spacing
        if after:
            p.space_after = Pt(after)
        runs = para if isinstance(para, list) else [(para, {})]
        for r_text, opts in runs:
            r = p.add_run()
            r.text = r_text
            _font(r, opts.get("size", size), opts.get("color", color), opts.get("font", font), opts.get("bold", bold), opts.get("italic", False))
            if tracking:
                r._r.get_or_add_rPr().set("spc", str(int(tracking * 100)))
    return tb

def no_shadow(shape):
    shape.shadow.inherit = False

def rect(slide, x, y, w, h, fill=CARD, line=LINE, radius=0.12, line_w=1.0, shape=MSO_SHAPE.ROUNDED_RECTANGLE, alpha=None):
    sh = slide.shapes.add_shape(shape, Inches(x), Inches(y), Inches(w), Inches(h))
    no_shadow(sh)
    if fill is None:
        sh.fill.background()
    else:
        sh.fill.solid()
        sh.fill.fore_color.rgb = rgb(fill)
        if alpha is not None:
            sf = sh.fill._xPr.find(qn("a:solidFill"))
            clr = sf[0]
            a = etree.SubElement(clr, qn("a:alpha"))
            a.set("val", str(int(alpha * 100000)))
    if line is None:
        sh.line.fill.background()
    else:
        sh.line.color.rgb = rgb(line)
        sh.line.width = Pt(line_w)
    if shape == MSO_SHAPE.ROUNDED_RECTANGLE:
        sh.adjustments[0] = min(0.5, radius / min(w, h))
    sh.text_frame.text = ""
    return sh

def circle(slide, x, y, d, fill, line=None, line_w=1.0, alpha=None):
    return rect(slide, x, y, d, d, fill=fill, line=line, line_w=line_w, shape=MSO_SHAPE.OVAL, alpha=alpha)

COLORS = {"jade": JADE, "amber": AMBER, "coral": CORAL}

def tinted(name, color):
    os.makedirs(TINTED, exist_ok=True)
    path = f"{TINTED}{name}-{color}.png"
    if not os.path.exists(path):
        mask = Image.open(LUCIDE + name + ".png").convert("RGBA")
        out = Image.new("RGBA", mask.size, tuple(int(color[i:i + 2], 16) for i in (0, 2, 4)) + (0,))
        out.putalpha(mask.split()[3])
        out.save(path)
    return path

def icon(slide, name, color, x, y, d=0.62, ring=True, tint=0.13):
    col = COLORS.get(color, color)
    if ring:
        circle(slide, x, y, d, fill=mix(BG, col, tint), line=mix(BG, col, 0.42), line_w=0.9)
        pad = d * 0.23
        slide.shapes.add_picture(tinted(name, col), Inches(x + pad), Inches(y + pad), Inches(d - 2 * pad), Inches(d - 2 * pad))
    else:
        slide.shapes.add_picture(tinted(name, col), Inches(x), Inches(y), Inches(d), Inches(d))

def first_line_mid(top, size):
    """Visual middle of the first line of Segoe UI text set at `size` pt in a top-anchored box with no margins."""
    return top + 0.745 * size / 72

def marker(slide, name, color, x, top, size, d):
    """A small icon used as a list marker, centred on the first line of the text that starts at `top`."""
    icon(slide, name, color, x, first_line_mid(top, size) - d / 2, d, ring=False)

def dot(slide, x, top, size, d, color):
    circle(slide, x, first_line_mid(top, size) - d / 2, d, fill=color)

def mix(a, b, t):
    ca = [int(a[i:i + 2], 16) for i in (0, 2, 4)]
    cb = [int(b[i:i + 2], 16) for i in (0, 2, 4)]
    return "".join(f"{int(round(ca[i] + (cb[i] - ca[i]) * t)):02X}" for i in range(3))

def round_geom(shape, adj):
    spPr = shape._element.spPr
    geom = spPr.find(qn("a:prstGeom"))
    geom.set("prst", "roundRect")
    av = geom.find(qn("a:avLst"))
    if av is None:
        av = etree.SubElement(geom, qn("a:avLst"))
    for c in list(av):
        av.remove(c)
    gd = etree.SubElement(av, qn("a:gd"))
    gd.set("name", "adj")
    gd.set("fmla", f"val {int(adj)}")

def img_size(path):
    with Image.open(path) as im:
        return im.size

def phone(slide, path, x, y, h=None, w=None, glow=None, movie=None, poster=None):
    """A device frame around a screen image or a movie. Returns (x, y, w, h) of the outer frame."""
    iw, ih = img_size(poster or path)
    if h is not None:
        sh_ = h
        sw_ = h * iw / ih
    else:
        sw_ = w
        sh_ = w * ih / iw
    pad = 0.075
    fw, fh = sw_ + 2 * pad, sh_ + 2 * pad
    if glow:
        circle(slide, x - fw * 0.35, y + fh * 0.12, fw * 1.7, fill=glow, alpha=0.07)
    body = rect(slide, x, y, fw, fh, fill="161D20", line="3A484E", radius=0.3, line_w=1.25)
    inner_r = 0.235
    if movie:
        m = slide.shapes.add_movie(movie, Inches(x + pad), Inches(y + pad), Inches(sw_), Inches(sh_), poster_frame_image=poster, mime_type="video/mp4")
        round_geom(m, inner_r / min(sw_, sh_) * 100000)
        shape = m
    else:
        p = slide.shapes.add_picture(path, Inches(x + pad), Inches(y + pad), Inches(sw_), Inches(sh_))
        round_geom(p, inner_r / min(sw_, sh_) * 100000)
        shape = p
    return (x, y, fw, fh), shape

def shot(slide, path, x, y, w=None, h=None, radius=0.1, border=LINE):
    iw, ih = img_size(path)
    if w is not None and h is None:
        h = w * ih / iw
    elif h is not None and w is None:
        w = h * iw / ih
    rect(slide, x - 0.03, y - 0.03, w + 0.06, h + 0.06, fill=CARD, line=border, radius=radius + 0.03, line_w=1.0)
    p = slide.shapes.add_picture(path, Inches(x), Inches(y), Inches(w), Inches(h))
    round_geom(p, radius / min(w, h) * 100000)
    return w, h

def kicker(slide, label, color=JADE, x=0.7, y=0.62):
    text(slide, x, y, 11, 0.3, label.upper(), 11.5, color, font=HEAD, tracking=1.6)

def title(slide, t, kick=None, color=JADE, size=36, y=0.95, w=11.9):
    if kick:
        kicker(slide, kick, color)
    return text(slide, 0.7, y, w, 0.75, t, size, TEXT, font=HEAD)

def pill(slide, x, y, label, color=JADE, size=12, h=0.34, w=None, fill_t=0.12):
    w = w or (0.34 + len(label) * size * 0.0068)
    sh = rect(slide, x, y, w, h, fill=mix(BG, color, fill_t), line=mix(BG, color, 0.6), radius=h / 2, line_w=0.9)
    text(slide, x, y, w, h, label, size, color, font=HEAD, align="c", anchor="m")
    return w

def chart_clear(chart):
    cs = chart._chartSpace
    chart_el = cs.find(qn("c:chart"))
    spPr = cs.find(qn("c:spPr"))
    if spPr is None:
        spPr = etree.SubElement(cs, qn("c:spPr"))
        chart_el.addnext(spPr)
    for c in list(spPr):
        spPr.remove(c)
    etree.SubElement(spPr, qn("a:noFill"))
    ln = etree.SubElement(spPr, qn("a:ln"))
    etree.SubElement(ln, qn("a:noFill"))
    rc = cs.find(qn("c:roundedCorners"))
    if rc is None:
        rc = etree.Element(qn("c:roundedCorners"))
        cs.insert(0, rc)
    rc.set("val", "0")
    pa = chart_el.find(qn("c:plotArea"))
    pspPr = pa.find(qn("c:spPr"))
    if pspPr is None:
        pspPr = etree.SubElement(pa, qn("c:spPr"))
    for c in list(pspPr):
        pspPr.remove(c)
    etree.SubElement(pspPr, qn("a:noFill"))

def bar_chart(slide, x, y, w, h, cats, vals, colors, number_format='0', label_suffix=None, font_size=13, gap=55, max_val=None):
    cd = CategoryChartData()
    cd.categories = cats
    cd.add_series("s", vals)
    gf = slide.shapes.add_chart(XL_CHART_TYPE.BAR_CLUSTERED, Inches(x), Inches(y), Inches(w), Inches(h), cd)
    ch = gf.chart
    chart_clear(ch)
    ch.has_title = False
    ch.has_legend = False
    ch.font.name = BODY
    ch.font.size = Pt(font_size)
    ch.font.color.rgb = rgb(TEXT)
    plot = ch.plots[0]
    plot.gap_width = gap
    plot.vary_by_categories = False
    plot.has_data_labels = True
    dl = plot.data_labels
    dl.font.size = Pt(font_size + 1)
    dl.font.name = HEAD
    dl.font.color.rgb = rgb(TEXT)
    dl.number_format = number_format
    dl.number_format_is_linked = False
    dl.position = XL_LABEL_POSITION.OUTSIDE_END
    ser = plot.series[0]
    for i, pt in enumerate(ser.points):
        pt.format.fill.solid()
        pt.format.fill.fore_color.rgb = rgb(colors[i])
        pt.format.line.fill.background()
    va = ch.value_axis
    va.has_major_gridlines = False
    va.visible = False
    va.minimum_scale = 0
    if max_val:
        va.maximum_scale = max_val
    ca = ch.category_axis
    ca.reverse_order = True
    ca.tick_labels.font.size = Pt(font_size)
    ca.tick_labels.font.color.rgb = rgb(TEXT)
    ca.tick_labels.font.name = BODY
    ca.format.line.color.rgb = rgb(LINE)
    ca.has_major_gridlines = False
    from pptx.enum.chart import XL_TICK_MARK
    ca.major_tick_mark = XL_TICK_MARK.NONE
    return gf

def table(slide, x, y, w, col_w, rows, header_color=MUTED, font_size=13, row_h=0.5, fills=None):
    nrows, ncols = len(rows), len(rows[0])
    gf = slide.shapes.add_table(nrows, ncols, Inches(x), Inches(y), Inches(w), Inches(row_h * nrows))
    tbl = gf.table
    tblPr = tbl._tbl.tblPr
    style = tblPr.find(qn("a:tableStyleId"))
    if style is not None:
        style.text = "{5940675A-B579-460E-94D1-54222C63F5DA}"
    tblPr.set("firstRow", "0")
    tblPr.set("bandRow", "0")
    for i, cw in enumerate(col_w):
        tbl.columns[i].width = Inches(cw)
    for r in range(nrows):
        tbl.rows[r].height = Inches(row_h)
        for c in range(ncols):
            cell = tbl.cell(r, c)
            val = rows[r][c]
            color = TEXT
            font = BODY
            if isinstance(val, tuple):
                val, color = val[0], val[1]
            if r == 0:
                color = header_color
                font = HEAD
            cell.fill.solid()
            cell.fill.fore_color.rgb = rgb((fills[r] if fills else (CARD if r % 2 else CARD2)) if r > 0 else BG)
            tf = cell.text_frame
            tf.word_wrap = True
            cell.margin_left = Inches(0.14)
            cell.margin_right = Inches(0.1)
            cell.margin_top = Inches(0.04)
            cell.margin_bottom = Inches(0.04)
            cell.vertical_anchor = MSO_ANCHOR.MIDDLE
            tf.text = ""
            run = tf.paragraphs[0].add_run()
            run.text = val
            _font(run, font_size if r > 0 else font_size - 1, color, HEAD if (c == 0 or r == 0) else font)
            _set_cell_border(cell, LINE)
    return gf

def _set_cell_border(cell, color):
    tcPr = cell._tc.get_or_add_tcPr()
    for tag in ("a:lnL", "a:lnR", "a:lnT", "a:lnB"):
        old = tcPr.find(qn(tag))
        if old is not None:
            tcPr.remove(old)
    made = []
    for tag in ("a:lnL", "a:lnR", "a:lnT", "a:lnB"):
        ln = etree.Element(qn(tag))
        if tag in ("a:lnL", "a:lnR"):
            ln.set("w", "0")
            etree.SubElement(ln, qn("a:noFill"))
        else:
            ln.set("w", "9525")
            sf = etree.SubElement(ln, qn("a:solidFill"))
            c = etree.SubElement(sf, qn("a:srgbClr"))
            c.set("val", color)
        made.append(ln)
    for k, ln in enumerate(made):
        tcPr.insert(k, ln)
