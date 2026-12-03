import os
import subprocess

from PIL import Image

from .paths import AUDIT_MEDIA, SOURCE_MEDIA

NAVIGATION_BAR = {
    "13-enrollment-enrolled-186b2031",
    "14-enrollment-already-enrolled",
    "20-duplicate-enrolled-a9f00e8f",
}
PHONE_STILLS = [
    "13-enrollment-enrolled-186b2031",
    "14-enrollment-already-enrolled",
    "15-payment-verifying",
    "16-payment-approved",
    "17-payment-voided",
    "20-duplicate-enrolled-a9f00e8f",
    "21-insufficient-funds",
    "22-ambiguous-two-templates",
    "23-medium-approved-without-smile",
    "24-low-no-smile-refused",
    "25-low-smile-prompt",
    "26-low-smile-approved",
    "28-low-broad-smile-refused",
    "29-attack-phone-in-oval",
    "30-attack-presence-not-confirmed",
    "31-revoked-not-found",
]
GRAFANA_STILLS = [
    "33-grafana-audit-outbox",
    "34-grafana-biometrics",
    "35-grafana-gateway",
]
CLIPS = [
    ("c08-low-neutral-then-smile-approved", "clip-smile-approved", None),
    ("c10-screen-attack-refused", "clip-screen-attack", "6"),
    ("c06-medium-approved-without-smile", "clip-medium-no-smile", None),
]
PHONE_CROP = "crop=540:950:0:8"


class MediaPreparer:
    def __init__(self, ffmpeg):
        self.ffmpeg = ffmpeg
        self.stills = SOURCE_MEDIA / "stills"
        self.clips = SOURCE_MEDIA / "clips"

    def run(self):
        os.makedirs(AUDIT_MEDIA, exist_ok=True)

        for name in PHONE_STILLS:
            image = self._open(name)
            width, height = image.size
            bottom = height - (50 if name in NAVIGATION_BAR else 0)
            self._save(image.crop((0, 8, width, bottom)), name)

        for name in GRAFANA_STILLS:
            self._save(self._open(name).crop((310, 252, 1530, 822)), name)

        self._save(self._open("18-bank-debit-and-void"), "18-bank-debit-and-void")
        readiness = self._open("07-readiness-ready-with-remarks")
        self._save(readiness.crop((0, 0, readiness.size[0], readiness.size[1] - 50)), "07-readiness")

        self._ffmpeg("-ss", "5.5", "-i", self.clips / "c03-payment-high-approved-and-void.mp4", "-vf", PHONE_CROP,
                     "-frames:v", "1", "-q:v", "1", AUDIT_MEDIA + "c03-smile-prompt-825.jpg")

        for source, name, start in CLIPS:
            seek = ["-ss", start] if start else []
            clip = AUDIT_MEDIA + name + ".mp4"
            self._ffmpeg(*seek, "-i", self.clips / (source + ".mp4"), "-vf", PHONE_CROP, "-an", "-c:v", "libx264",
                         "-preset", "slow", "-crf", "20", "-pix_fmt", "yuv420p", "-movflags", "+faststart", clip)
            self._ffmpeg("-i", clip, "-frames:v", "1", "-q:v", "2", AUDIT_MEDIA + name + "-first.jpg")

        print("media prepared in", AUDIT_MEDIA)

    def _open(self, name):
        return Image.open(self.stills / (name + ".jpg")).convert("RGB")

    def _save(self, image, name):
        image.save(AUDIT_MEDIA + name + ".jpg", quality=93)

    def _ffmpeg(self, *args):
        subprocess.run([self.ffmpeg, "-y", "-loglevel", "error", *map(str, args)], check=True)
