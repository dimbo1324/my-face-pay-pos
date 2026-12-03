import argparse
import importlib
import os
import shutil
import subprocess
import sys

import imageio_ffmpeg

from .paths import ANIM_ICONS, ANIMATIONS, DECKS, ENTRY, ICON_RENDERER, MVP_ASSETS, SLIDE_ICONS, WORK

ICON_NAMES = [
    "smile", "user-plus", "user-check", "user-x", "users", "shield-check", "link", "scroll-text", "triangle-alert",
    "scan-face", "scan-eye", "circle-check", "circle-x", "circle-help", "undo-2", "eye", "activity", "search",
    "credit-card", "waypoints", "database", "landmark", "lock", "smartphone", "gauge", "building-2",
    "layout-dashboard", "check", "x", "clock-3", "history", "server", "languages", "mic", "sun-moon", "ban", "eye-off",
    "file-check", "key-round", "ticket", "timer", "cpu", "terminal", "git-merge", "rocket",
]
ANIMATION_MODULES = {
    "payment-path": ".anim_payment_path",
    "fail-closed": ".anim_fail_closed",
    "system-flow": ".anim_system_flow",
}


class Briefing:
    def __init__(self):
        self.ffmpeg = imageio_ffmpeg.get_ffmpeg_exe()
        os.makedirs(WORK, exist_ok=True)

    def media(self, _args):
        from .media import MediaPreparer
        MediaPreparer(self.ffmpeg).run()

    def icons(self, _args):
        node = shutil.which("node")
        if node is None:
            raise SystemExit("node is not installed: the icons are rendered with lucide-static and sharp")
        renderer = ICON_RENDERER / "render.js"
        subprocess.run([node, str(renderer), ANIM_ICONS, "2", *ICON_NAMES], check=True)
        subprocess.run([node, str(renderer), SLIDE_ICONS, "1.75", *ICON_NAMES], check=True)

    def anim(self, args):
        if args.name == "all":
            for name in ANIMATIONS:
                subprocess.run([sys.executable, str(ENTRY), "anim", name], check=True)
            return
        module = importlib.import_module(ANIMATION_MODULES[args.name], __package__)
        if args.stills:
            module.stills(args.stills, [float(t) for t in args.times.split(",")])
            return

        from .soundtrack import mux
        from .video import VideoTools

        target = ANIMATIONS[args.name]
        silent = WORK + f"anim-{args.name}.silent.mp4"
        module.render(silent, self.ffmpeg)
        mux(args.name, silent, target + ".mp4")
        tools = VideoTools(self.ffmpeg)
        tools.poster(target + ".mp4", target + "-poster.png")
        if target.startswith(MVP_ASSETS):
            tools.gif(target + ".mp4", target + ".gif")
        print("animation", target + ".mp4")

    def deck(self, args):
        from .autoplay import make_autoplay

        final, _ = DECKS[args.deck]
        built = WORK + f"{args.deck}-built.pptx"
        if args.deck == "audit":
            from .deck_audit import build
            build(built)
        else:
            from .deck_mvp import edit
            flow = ANIMATIONS["system-flow"]
            edit(str(args.source or final), built, flow + ".mp4", flow + "-poster.png")
        make_autoplay(built, str(final))
        print("deck", final)

    def slides(self, args):
        from .powerpoint import PowerPoint
        final, _ = DECKS[args.deck]
        out = args.out or WORK + f"slides-{args.deck}"
        PowerPoint().export_slides(final, out)

    def walkthrough(self, args):
        from .background import write_loop
        from .powerpoint import PowerPoint
        from .video import VideoTools

        deck, video = DECKS[args.deck]
        loop = WORK + "background-loop.wav"
        if not os.path.exists(loop):
            write_loop(loop)
        timed = WORK + f"{args.deck}-timed.pptx"
        raw = WORK + f"{args.deck}-raw.mp4"
        PowerPoint().record_walkthrough(deck, timed, raw)
        VideoTools(self.ffmpeg).walkthrough(raw, loop, video)
        print("walk-through", video)


def parser():
    root = argparse.ArgumentParser(prog="briefing.py", description="Build the FacePay briefing decks and videos.")
    commands = root.add_subparsers(dest="command", required=True)

    commands.add_parser("media", help="cut phone stills and clips for the audit deck from manual-audit-media")
    commands.add_parser("icons", help="render the Lucide icons (needs node and npm ci in tooling/icons)")

    anim = commands.add_parser("anim", help="render an animation with its sound, poster and, for the scheme, a GIF")
    anim.add_argument("name", choices=[*ANIMATIONS, "all"])
    anim.add_argument("--stills", help="write preview frames to this folder instead of the video")
    anim.add_argument("--times", default="2,10,20,30", help="seconds of the preview frames, comma separated")

    deck = commands.add_parser("deck", help="build the audit deck or edit the MVP deck, then set its videos to autoplay")
    deck.add_argument("deck", choices=DECKS)
    deck.add_argument("--source", help="MVP deck to edit (default: the deck in presentation/)")

    slides = commands.add_parser("slides", help="export slide images through PowerPoint")
    slides.add_argument("deck", choices=DECKS)
    slides.add_argument("--out", help="folder for slide-NN.png (default: out/briefing/slides-<deck>)")

    walk = commands.add_parser("walkthrough", help="record the walk-through video through PowerPoint, add the background")
    walk.add_argument("deck", choices=DECKS)
    return root


def main(argv):
    args = parser().parse_args(argv)
    getattr(Briefing(), args.command)(args)
    return 0
