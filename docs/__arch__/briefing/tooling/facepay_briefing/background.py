import wave

import numpy as np

from .synth import SR, note

L = 32.0
N = int(L * SR)
CHORDS = [
    [note(-19), note(-12), note(-5), note(-3), note(2)],
    [note(-22), note(-15), note(-10), note(-7), note(0)],
    [note(-26), note(-19), note(-14), note(-10), note(-2)],
    [note(-24), note(-17), note(-12), note(-8), note(-1)],
]

def periodic(f):
    return round(f * L) / L

def write_loop(path):
    x = np.arange(N) / SR
    seg = L / len(CHORDS)
    out = np.zeros((2, N))
    for k, chord in enumerate(CHORDS):
        centre = (k + 0.5) * seg
        d = (x - centre + L / 2) % L - L / 2
        env = np.clip((seg / 2 + 1.6 - np.abs(d)) / 3.2, 0, 1)
        env = 0.5 - 0.5 * np.cos(np.pi * env)
        for i, f in enumerate(chord):
            for ch, detune in enumerate((-0.0021, 0.0021)):
                fr = periodic(f * (1 + detune))
                ph = 2 * np.pi * fr * x + i * 1.7 + ch
                tone = np.sin(ph) + 0.16 * np.sin(2 * ph) + 0.05 * np.sin(3 * ph)
                lfo_f = periodic(0.06 + 0.017 * i)
                lfo = 0.72 + 0.28 * np.sin(2 * np.pi * lfo_f * x + i)
                gain = 1.0 if i < 4 else 0.45
                out[ch] += tone * lfo * env * gain / len(chord)
    for ch in range(2):
        spec = np.fft.rfft(out[ch])
        f = np.fft.rfftfreq(N, 1 / SR)
        spec *= 1 / np.sqrt(1 + (f / 750.0) ** 4)
        out[ch] = np.fft.irfft(spec, N)
    out *= 0.5 / np.max(np.abs(out))
    pcm = (out * 32767).astype("<i2").T.copy()
    with wave.open(path, "wb") as w:
        w.setnchannels(2)
        w.setsampwidth(2)
        w.setframerate(SR)
        w.writeframes(pcm.tobytes())
