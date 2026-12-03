import os
from pathlib import Path


def _dir(path):
    return path.as_posix().rstrip("/") + "/"


TOOLING = Path(__file__).resolve().parents[1]
BRIEFING = TOOLING.parent
REPO = BRIEFING.parents[2]

ENTRY = TOOLING / "briefing.py"
ICON_RENDERER = TOOLING / "icons"
SOURCE_MEDIA = BRIEFING / "manual-audit-media"

MVP_DIR = BRIEFING / "presentation"
MVP_DECK = MVP_DIR / "05-facepay-mvp-presentation.pptx"
MVP_VIDEO = MVP_DIR / "05-facepay-mvp-presentation.mp4"
MVP_ASSETS = _dir(MVP_DIR / "assets")

AUDIT_DIR = BRIEFING / "presentation-audit"
AUDIT_DECK = AUDIT_DIR / "08-facepay-audit-presentation.pptx"
AUDIT_VIDEO = AUDIT_DIR / "08-facepay-audit-presentation.mp4"
AUDIT_ASSETS = _dir(AUDIT_DIR / "assets")
AUDIT_MEDIA = _dir(AUDIT_DIR / "assets" / "media")
SLIDE_ICONS = _dir(AUDIT_DIR / "assets" / "icons")

ANIM_ICONS = _dir(TOOLING / "icons" / "anim")
WORK = _dir(REPO / "out" / "briefing")
FONTS_DIR = _dir(Path(os.environ.get("FACEPAY_BRIEFING_FONTS") or Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts"))

ANIMATIONS = {
    "payment-path": AUDIT_ASSETS + "09-facepay-payment-path",
    "fail-closed": AUDIT_ASSETS + "10-facepay-fail-closed",
    "system-flow": MVP_ASSETS + "06-facepay-system-flow",
}

DECKS = {
    "mvp": (MVP_DECK, MVP_VIDEO),
    "audit": (AUDIT_DECK, AUDIT_VIDEO),
}
