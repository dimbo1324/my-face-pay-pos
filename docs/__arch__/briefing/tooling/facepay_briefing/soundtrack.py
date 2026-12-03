import importlib
import subprocess

import imageio_ffmpeg

from .paths import WORK
from .synth import Mix, note, penta

CHORDS = [
    [note(-19), note(-12), note(-5), note(-3)],
    [note(-22), note(-15), note(-10), note(-7)],
    [note(-26), note(-19), note(-14), note(-10)],
    [note(-24), note(-17), note(-12), note(-8)],
]

def pan_of(x):
    return max(-0.7, min(0.7, (x / 1920 * 2 - 1) * 0.8))

def step_of(y):
    return int(round((1080 - y) / 1080 * 7)) + 4

def packet_events(mix, packets, reply_colors=()):
    for p in packets:
        x, y = p.path.at(p.path.length)
        soft = p.color in reply_colors
        mix.chime(p.t1, penta(step_of(y)), gain=0.10 if soft else 0.13, pan=pan_of(x), bright=0.7 if soft else 1.0)

def score_payment_path(mod, mix):
    packet_events(mix, mod.PACKETS, reply_colors=(mod.REPLY,))
    mix.chime(28.6, penta(9), gain=0.12, pan=-0.5)
    mix.chime(28.75, penta(11), gain=0.10, pan=-0.5)
    last = max(p.t1 for p in mod.PACKETS)
    for k, s in enumerate([7, 9, 11, 14]):
        mix.chime(last + 0.05 + k * 0.11, penta(s), gain=0.12, pan=-0.55, length=2.6)

def score_fail_closed(mod, mix):
    for h in mod.END_HITS:
        mix.chime(h, penta(10), gain=0.075, pan=0.6, length=1.2)
    for c, (_, _, _, gx) in zip(mod.COUNTERS_A, mod.GATES):
        for h in c.hits:
            mix.tock(h, note(-14), gain=0.075, pan=pan_of(gx))
    for c, (_, _, _, gx) in zip(mod.COUNTERS_B, mod.GATES):
        if c:
            for h in c.hits:
                mix.tock(h, note(-19), gain=0.10, pan=pan_of(gx))
    for k, s in enumerate([5, 7, 9]):
        mix.chime(21.0 + k * 0.12, penta(s), gain=0.10, pan=0.6, length=2.4)

def score_system_flow(mod, mix):
    packet_events(mix, mod.PACKETS, reply_colors=(mod.REPLY,))
    for t, kind in mod.SOUND_MARKS:
        if kind == "ok":
            for k, s in enumerate([7, 9, 11]):
                mix.chime(t + k * 0.11, penta(s), gain=0.11, pan=0.0, length=2.4)
        else:
            mix.chime(t, penta(6), gain=0.09, pan=0.0, length=1.6, bright=0.6)

MODULES = {
    "payment-path": ".anim_payment_path",
    "fail-closed": ".anim_fail_closed",
    "system-flow": ".anim_system_flow",
}
SCORES = {
    "payment-path": score_payment_path,
    "fail-closed": score_fail_closed,
    "system-flow": score_system_flow,
}

def mux(name, video, out):
    mod = importlib.import_module(MODULES[name], __package__)
    mix = Mix(mod.DURATION)
    mix.pad(CHORDS, gain=0.025)
    SCORES[name](mod, mix)
    wav = WORK + f"sound-{name}.wav"
    peak = mix.write(wav)
    print("peak before limit", round(peak, 3))
    ff = imageio_ffmpeg.get_ffmpeg_exe()
    cmd = [ff, "-y", "-loglevel", "error", "-i", video, "-i", wav, "-map", "0:v:0", "-map", "1:a:0", "-c:v", "copy",
           "-c:a", "aac", "-b:a", "160k", "-shortest", "-movflags", "+faststart", out]
    subprocess.run(cmd, check=True)
