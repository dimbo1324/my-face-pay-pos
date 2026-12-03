import os
import re
import subprocess
import tempfile
import zipfile

import imageio_ffmpeg
from lxml import etree

NS = {"p": "http://schemas.openxmlformats.org/presentationml/2006/main"}
P = "{%s}" % NS["p"]

def patch(xml):
    root = etree.fromstring(xml)
    changed = 0
    for seq_ctn in root.iterfind(".//p:seq/p:cTn[@nodeType='mainSeq']", NS):
        main_id = seq_ctn.get("id")
        for eff in seq_ctn.iterfind(".//p:cTn[@presetClass='mediacall']", NS):
            cmd = eff.find(".//p:cmd", NS)
            if cmd is None or not cmd.get("cmd", "").startswith("playFrom"):
                continue
            eff.set("nodeType", "withEffect")
            outer = seq_ctn.find("p:childTnLst/p:par/p:cTn", NS)
            conds = outer.find("p:stCondLst", NS)
            if not any(c.get("evt") == "onBegin" for c in conds):
                c = etree.SubElement(conds, P + "cond")
                c.set("evt", "onBegin")
                c.set("delay", "0")
                tn = etree.SubElement(c, P + "tn")
                tn.set("val", main_id)
            changed += 1
    return etree.tostring(root, xml_declaration=True, encoding="UTF-8", standalone=True), changed

TIMING = (
    '<p:timing xmlns:p="http://schemas.openxmlformats.org/presentationml/2006/main"><p:tnLst><p:par>'
    '<p:cTn id="1" dur="indefinite" restart="never" nodeType="tmRoot"><p:childTnLst>'
    '<p:seq concurrent="1" nextAc="seek"><p:cTn id="2" dur="indefinite" nodeType="mainSeq"><p:childTnLst>'
    '<p:par><p:cTn id="3" fill="hold"><p:stCondLst><p:cond delay="indefinite"/>'
    '<p:cond evt="onBegin" delay="0"><p:tn val="2"/></p:cond></p:stCondLst><p:childTnLst>'
    '<p:par><p:cTn id="4" fill="hold"><p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>'
    '<p:par><p:cTn id="5" presetID="1" presetClass="mediacall" presetSubtype="0" fill="hold" nodeType="withEffect">'
    '<p:stCondLst><p:cond delay="0"/></p:stCondLst><p:childTnLst>'
    '<p:cmd type="call" cmd="playFrom(0.0)"><p:cBhvr><p:cTn id="6" dur="{dur}" fill="hold"/>'
    '<p:tgtEl><p:spTgt spid="{spid}"/></p:tgtEl></p:cBhvr></p:cmd>'
    '</p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par></p:childTnLst></p:cTn></p:par>'
    '</p:childTnLst></p:cTn><p:prevCondLst><p:cond evt="onPrev" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:prevCondLst>'
    '<p:nextCondLst><p:cond evt="onNext" delay="0"><p:tgtEl><p:sldTgt/></p:tgtEl></p:cond></p:nextCondLst></p:seq>'
    '<p:video><p:cMediaNode vol="80000"><p:cTn id="7" fill="hold" display="0"><p:stCondLst><p:cond delay="indefinite"/></p:stCondLst></p:cTn>'
    '<p:tgtEl><p:spTgt spid="{spid}"/></p:tgtEl></p:cMediaNode></p:video>'
    '</p:childTnLst></p:cTn></p:par></p:tnLst></p:timing>'
)

def duration_ms(data):
    fd, path = tempfile.mkstemp(suffix=".mp4")
    with os.fdopen(fd, "wb") as f:
        f.write(data)
    try:
        r = subprocess.run([imageio_ffmpeg.get_ffmpeg_exe(), "-i", path], capture_output=True, text=True)
        m = re.search(r"Duration: (\d+):(\d+):(\d+\.\d+)", r.stderr)
        return int(round((int(m.group(1)) * 3600 + int(m.group(2)) * 60 + float(m.group(3))) * 1000))
    finally:
        os.remove(path)

def build_timing(xml, rels, zin, slide_name):
    root = etree.fromstring(xml)
    old = root.find("p:timing", NS)
    video = old.find(".//p:video//p:spTgt", NS) if old is not None else None
    if video is None:
        return xml, 0
    spid = video.get("spid")
    a = "http://schemas.openxmlformats.org/drawingml/2006/main"
    r = "http://schemas.openxmlformats.org/officeDocument/2006/relationships"
    pic = root.xpath(f".//p:pic[p:nvPicPr/p:cNvPr/@id='{spid}']", namespaces=NS)[0]
    rid = pic.find(f".//{{{a}}}videoFile").get(f"{{{r}}}link")
    rel_root = etree.fromstring(rels)
    target = [e.get("Target") for e in rel_root if e.get("Id") == rid][0]
    media = "ppt/" + target.replace("../", "")
    dur = duration_ms(zin.read(media))
    new = etree.fromstring(TIMING.format(dur=dur, spid=spid))
    idx = list(root).index(old)
    root.remove(old)
    root.insert(idx, new)
    print(slide_name, "video", media, dur, "ms -> autoplay")
    return etree.tostring(root, xml_declaration=True, encoding="UTF-8", standalone=True), 1

def make_autoplay(src, dst):
    total = 0
    with zipfile.ZipFile(src) as zin, zipfile.ZipFile(dst, "w", zipfile.ZIP_DEFLATED) as zout:
        for item in zin.infolist():
            data = zin.read(item.filename)
            if re.fullmatch(r"ppt/slides/slide\d+\.xml", item.filename):
                if b"mediacall" in data:
                    data, n = patch(data)
                    total += n
                    print(item.filename, "videos set to autoplay:", n)
                elif b"<p:video>" in data:
                    rels_name = item.filename.replace("slides/", "slides/_rels/") + ".rels"
                    data, n = build_timing(data, zin.read(rels_name), zin, item.filename)
                    total += n
            zout.writestr(item, data)
    print("total", total)
