import wave

import numpy as np

SR = 48000
PENTA = [0, 2, 4, 7, 9]

def note(semitones_from_a4):
    return 440.0 * 2 ** (semitones_from_a4 / 12)

def penta(step, base=-9):
    octave, k = divmod(step, len(PENTA))
    return note(base + 12 * octave + PENTA[k])

class Mix:
    def __init__(self, duration):
        self.n = int(round(duration * SR)) + SR
        self.duration = duration
        self.dry = np.zeros((2, self.n))
        self.wet = np.zeros((2, self.n))
        self.bed = np.zeros((2, self.n))

    def _place(self, buf, t, sig, pan, send):
        i = int(round(t * SR))
        if i >= self.n:
            return
        sig = sig[: self.n - i]
        left = np.cos((pan + 1) * np.pi / 4)
        right = np.sin((pan + 1) * np.pi / 4)
        buf[0, i : i + len(sig)] += sig * left
        buf[1, i : i + len(sig)] += sig * right
        self.wet[0, i : i + len(sig)] += sig * left * send
        self.wet[1, i : i + len(sig)] += sig * right * send

    def chime(self, t, freq, gain=0.16, pan=0.0, length=1.8, bright=1.0, send=0.35):
        n = int(length * SR)
        x = np.arange(n) / SR
        partials = [(1.0, 1.0, 1.0), (2.0, 0.42 * bright, 1.7), (2.76, 0.22 * bright, 2.6), (5.4, 0.08 * bright, 4.0)]
        sig = np.zeros(n)
        for ratio, amp, speed in partials:
            f = freq * ratio
            if f > SR / 2.2:
                continue
            sig += amp * np.sin(2 * np.pi * f * x) * np.exp(-x * speed * 3.2 / length)
        attack = np.minimum(1.0, x / 0.004)
        sig *= attack * gain / 1.6
        self._place(self.dry, t, sig, pan, send)

    def tock(self, t, freq, gain=0.10, pan=0.0, send=0.25):
        n = int(0.5 * SR)
        x = np.arange(n) / SR
        sig = np.sin(2 * np.pi * freq * x) * np.exp(-x * 11) + 0.35 * np.sin(2 * np.pi * freq * 1.5 * x) * np.exp(-x * 18)
        sig *= np.minimum(1.0, x / 0.003) * gain
        self._place(self.dry, t, sig, pan, send)

    def pad(self, chords, gain=0.05, fade_in=2.5, fade_out=3.0):
        x = np.arange(self.n) / SR
        bed = np.zeros(self.n)
        seg = self.duration / len(chords)
        for ci, chord in enumerate(chords):
            env = np.clip((x - (ci * seg - 2.0)) / 2.0, 0, 1) * np.clip(((ci + 1) * seg + 2.0 - x) / 2.0, 0, 1)
            if ci == 0:
                env = np.where(x < seg, 1.0, env)
            if ci == len(chords) - 1:
                env = np.where(x > ci * seg, 1.0, env)
            for k, f in enumerate(chord):
                for detune in (-0.0018, 0.0018):
                    ph = 2 * np.pi * f * (1 + detune) * x + k * 1.3
                    tone = np.sin(ph) + 0.18 * np.sin(2 * ph) + 0.06 * np.sin(3 * ph)
                    lfo = 0.75 + 0.25 * np.sin(2 * np.pi * (0.07 + 0.013 * k) * x + k)
                    bed += tone * lfo * env / len(chord)
        bed = self._lowpass(bed, 900.0)
        fade = np.clip(x / fade_in, 0, 1) * np.clip((self.duration - x) / fade_out, 0, 1)
        bed *= fade * gain
        self.bed[0] += bed * 0.96
        self.bed[1] += np.roll(bed, int(0.011 * SR)) * 0.96

    @staticmethod
    def _lowpass(sig, cutoff):
        spec = np.fft.rfft(sig)
        f = np.fft.rfftfreq(len(sig), 1 / SR)
        spec *= 1 / np.sqrt(1 + (f / cutoff) ** 4)
        return np.fft.irfft(spec, len(sig))

    def _reverb(self, seconds=2.2):
        rng = np.random.default_rng(7)
        n = int(seconds * SR)
        x = np.arange(n) / SR
        out = np.zeros_like(self.wet)
        for ch in range(2):
            ir = rng.standard_normal(n) * np.exp(-x * 6.9 / seconds)
            ir[: int(0.012 * SR)] = 0
            ir = self._lowpass(ir, 4200.0)
            ir /= np.sqrt(np.sum(ir**2))
            m = self.n + n
            size = 1 << (m - 1).bit_length()
            out[ch] = np.fft.irfft(np.fft.rfft(self.wet[ch], size) * np.fft.rfft(ir, size), size)[: self.n]
        return out * 0.55

    def write(self, path, master=2.8):
        mixed = (self.dry + self._reverb() + self.bed) * master
        x = np.arange(self.n) / SR
        tail = np.clip((self.duration + 0.6 - x) / 0.6, 0, 1)
        mixed *= tail
        mixed = mixed[:, : int(round(self.duration * SR))]
        peak = np.max(np.abs(mixed))
        if peak > 0.89:
            mixed *= 0.89 / peak
        pcm = (np.clip(mixed, -1, 1) * 32767).astype("<i2").T.copy()
        with wave.open(path, "wb") as w:
            w.setnchannels(2)
            w.setsampwidth(2)
            w.setframerate(SR)
            w.writeframes(pcm.tobytes())
        return float(peak)
