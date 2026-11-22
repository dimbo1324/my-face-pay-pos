"""Synthesises the POS UI sounds as 16-bit mono WAV (stdlib only); the entry point is
make_sounds.py: python tools/make_sounds.py app/src/main/res/raw
"""
import math, random, struct, sys, wave
RATE = 44100
OUT = "."

def bell(freq, t, decay):
    # fundamental + soft inharmonic partials, exponential decay
    env = math.exp(-t * decay)
    return env * (math.sin(2*math.pi*freq*t) + 0.35*math.sin(2*math.pi*freq*2.01*t)*math.exp(-t*decay*1.8) + 0.12*math.sin(2*math.pi*freq*3.03*t)*math.exp(-t*decay*3))

def render(name, duration, voices, gain=0.5, attack=0.004):
    n = int(RATE * duration)
    buf = [0.0]*n
    for start, freq, decay, amp in voices:
        s0 = int(start*RATE)
        for i in range(s0, n):
            t = (i - s0) / RATE
            a = min(1.0, t / attack)
            buf[i] += amp * a * bell(freq, t, decay)
    peak = max(abs(x) for x in buf) or 1.0
    tail = int(0.01*RATE)
    with wave.open(f"{OUT}/{name}.wav", "wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        frames = bytearray()
        for i, x in enumerate(buf):
            fade = min(1.0, (n - i) / tail)
            frames += struct.pack('<h', int(32767 * gain * fade * x / peak))
        w.writeframes(bytes(frames))

def click(name):
    random.seed(7)
    n = int(RATE*0.03); buf=[]
    for i in range(n):
        t=i/RATE; env=math.exp(-t*220)
        buf.append(env*(0.6*math.sin(2*math.pi*1800*t)+0.4*(random.random()*2-1)*math.exp(-t*600)))
    peak=max(abs(x) for x in buf)
    with wave.open(f"{OUT}/{name}.wav","wb") as w:
        w.setnchannels(1); w.setsampwidth(2); w.setframerate(RATE)
        w.writeframes(b''.join(struct.pack('<h', int(32767*0.35*x/peak)) for x in buf))

C5,E5,G5,C6,D6,E6,G6 = 523.25,659.25,783.99,1046.5,1174.66,1318.5,1567.98


def write_all(directory):
    global OUT
    OUT = directory
    click("pos_tap")
    render("pos_scan_start", 0.32, [(0.0, E6, 14, 0.8), (0.09, G6, 12, 0.8)], gain=0.32)
    render("pos_face_locked", 0.28, [(0.0, D6, 16, 1.0)], gain=0.28)
    render("pos_success", 1.1, [(0.0, C6, 5, 0.9), (0.11, E6, 5, 0.8), (0.22, G6, 4, 0.8), (0.22, C5, 3.5, 0.35)], gain=0.5)
    render("pos_failure", 0.6, [(0.0, E5, 7, 0.9), (0.16, C5, 6, 0.9)], gain=0.42)
