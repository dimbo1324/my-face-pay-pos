import subprocess
from pathlib import Path

MODULE = Path(__file__).with_name("PowerPoint.psm1")


def _quote(value):
    return "'" + str(Path(value).resolve()).replace("'", "''") + "'"


class PowerPoint:
    def export_slides(self, deck, out_dir):
        self._call(f"Export-FacePaySlides -Deck {_quote(deck)} -OutDir {_quote(out_dir)}")

    def record_walkthrough(self, deck, timed_copy, video):
        self._call(f"New-FacePayWalkthrough -Deck {_quote(deck)} -TimedCopy {_quote(timed_copy)} -Video {_quote(video)}")

    def _call(self, command):
        script = f"Import-Module {_quote(MODULE)}; {command}"
        subprocess.run(["powershell.exe", "-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script], check=True)
