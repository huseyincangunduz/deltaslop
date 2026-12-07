"""Generates the demo's placeholder battle art and music (M7):

  assets/battle/haydut.png            enemy (64x64)
  assets/battle/bullets/bicak.png     knife bullet, points right (the engine turns it)
  assets/battle/bullets/yaprak.png    leaf bullet, points right
  assets/battle/bg/orman.png          battle background (640x480)
  assets/audio/music/savas.wav        battle loop
  assets/audio/sfx/hasar.wav          taking damage: a low thump
  assets/audio/sfx/siyirma.wav        graze (near miss): a short tick
  assets/audio/sfx/vurus.wav          a shot hits an enemy soul: a lower tick
  assets/audio/sfx/dusman_dustu.wav   an enemy goes down: a long thump
  assets/audio/sfx/zafer.wav          battle won: a rising jingle
  assets/audio/sfx/kayip.wav          battle lost: a falling jingle
  assets/audio/sfx/oyun_bitti.wav     game over screen: slow, low, minor

Usage: python3 tools/assets/gen_battle.py games/demo   (needs Pillow)
Deterministic: re-running gives the same files.
"""
import math, os, random, struct, sys, wave
from PIL import Image, ImageDraw

game = sys.argv[1]
OUT = (25, 20, 25)
battle = f"{game}/assets/battle"
for d in (battle, f"{battle}/bullets", f"{battle}/bg", f"{game}/assets/audio/music",
          f"{game}/assets/audio/sfx"):
    os.makedirs(d, exist_ok=True)

# ---- Enemy: a bandit with a hood and a mask ----
img = Image.new("RGBA", (64, 64), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.polygon([(32, 4), (52, 22), (54, 40), (10, 40), (12, 22)], fill=(70, 60, 90), outline=OUT)  # hood
d.ellipse([18, 16, 46, 42], fill=(240, 200, 160), outline=OUT)                                # face
d.rectangle([18, 24, 46, 31], fill=(40, 35, 45))                                              # mask
d.rectangle([24, 26, 28, 29], fill=(255, 230, 90))                                            # eyes
d.rectangle([36, 26, 40, 29], fill=(255, 230, 90))
d.polygon([(8, 40), (56, 40), (60, 63), (4, 63)], fill=(90, 70, 110), outline=OUT)            # cloak
d.line([(32, 42), (32, 63)], fill=OUT)
d.rectangle([44, 46, 58, 49], fill=(200, 200, 210), outline=OUT)                              # knife
img.save(f"{battle}/haydut.png")

# ---- Bullets (pointing right) ----
img = Image.new("RGBA", (14, 6), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.rectangle([0, 2, 3, 3], fill=(110, 75, 40))                     # handle
d.polygon([(4, 0), (13, 3), (4, 5)], fill=(225, 225, 235), outline=(150, 150, 165))
img.save(f"{battle}/bullets/bicak.png")

img = Image.new("RGBA", (10, 6), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
d.ellipse([0, 0, 9, 5], fill=(120, 200, 90), outline=(50, 110, 40))
d.line([(1, 3), (8, 3)], fill=(50, 110, 40))
img.save(f"{battle}/bullets/yaprak.png")

# ---- Background: a dark forest at night ----
rnd = random.Random(7)
img = Image.new("RGB", (640, 480))
d = ImageDraw.Draw(img)
for y in range(480):
    k = y / 479
    d.line([(0, y), (639, y)], fill=(int(20 + 15 * k), int(18 + 30 * k), int(40 + 10 * k)))
for _ in range(40):
    x, y = rnd.randrange(640), rnd.randrange(150)
    d.point((x, y), fill=(200, 200, 220))
for i in range(14):
    x = i * 48 + rnd.randrange(-10, 10)
    h = rnd.randrange(160, 260)
    d.polygon([(x, 480 - h), (x - 36, 480), (x + 36, 480)], fill=(18, 40, 30))
img.save(f"{battle}/bg/orman.png")

# ---- Music: a tense minor loop ----
RATE = 22050

def freq(name):
    names = {"C": -9, "C#": -8, "D": -7, "D#": -6, "E": -5, "F": -4, "F#": -3,
             "G": -2, "G#": -1, "A": 0, "A#": 1, "B": 2}
    return 440.0 * 2 ** ((names[name[:-1]] + 12 * (int(name[-1]) - 4)) / 12)

def voice(notes, beat, wave_kind, vol):
    out = []
    for name in notes:
        n = int(RATE * beat)
        f = 0 if name == "-" else freq(name)
        for i in range(n):
            t = i / RATE
            ph = (f * t) % 1.0
            s = (1.0 if ph < 0.5 else -1.0) if wave_kind == "square" else 4 * abs(ph - 0.5) - 1
            out.append(0 if f == 0 else s * vol * math.exp(-4 * t))
    return out

beat = 0.15
lead = "A4 - C5 A4 E5 - D5 C5 A4 - C5 A4 G4 - E4 G4".split() * 2 + \
       "F4 - A4 F4 C5 - B4 A4 G#4 - B4 G#4 E4 - G#4 B4".split() * 2
bass = ("A2 A2 A2 A2 " * 4 + "F2 F2 F2 F2 " * 2 + "E2 E2 E2 E2 " * 2).split()
a = voice(lead, beat, "square", 0.18)
b = voice(bass, beat * 2, "triangle", 0.35)
n = max(len(a), len(b))
mix = [(a[i] if i < len(a) else 0) + (b[i] if i < len(b) else 0) for i in range(n)]
with wave.open(f"{game}/assets/audio/music/savas.wav", "wb") as w:
    w.setnchannels(1)
    w.setsampwidth(2)
    w.setframerate(RATE)
    w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, s)) * 32767)) for s in mix))
# ---- Sound effects ----
def write_wav(path, samples):
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, s)) * 32767)) for s in samples))

noise = random.Random(3)
# Damage: a falling low sine with a burst of noise on top.
thump = []
for i in range(int(RATE * 0.25)):
    t = i / RATE
    f = 140 - 300 * t
    body = math.sin(2 * math.pi * f * t) * math.exp(-12 * t)
    hiss = (noise.random() * 2 - 1) * math.exp(-40 * t) * 0.4
    thump.append((body + hiss) * 0.9)
write_wav(f"{game}/assets/audio/sfx/hasar.wav", thump)

# Graze: a very short high square blip.
tick = []
for i in range(int(RATE * 0.03)):
    t = i / RATE
    tick.append((1.0 if (2400 * t) % 1.0 < 0.5 else -1.0) * 0.25 * math.exp(-120 * t))
write_wav(f"{game}/assets/audio/sfx/siyirma.wav", tick)

# Enemy hit: like the graze tick, lower and a touch longer.
hit = []
for i in range(int(RATE * 0.045)):
    t = i / RATE
    hit.append((1.0 if (1100 * t) % 1.0 < 0.5 else -1.0) * 0.22 * math.exp(-80 * t))
write_wav(f"{game}/assets/audio/sfx/vurus.wav", hit)

# Enemy down: a deeper, longer thump than taking damage.
down = []
for i in range(int(RATE * 0.5)):
    t = i / RATE
    f = 110 - 140 * t
    body = math.sin(2 * math.pi * f * t) * math.exp(-6 * t)
    hiss = (noise.random() * 2 - 1) * math.exp(-15 * t) * 0.5
    down.append((body + hiss) * 0.9)
write_wav(f"{game}/assets/audio/sfx/dusman_dustu.wav", down)

# Win: C5 E5 G5 then a held C6.
write_wav(f"{game}/assets/audio/sfx/zafer.wav",
          voice(["C5", "E5", "G5"], 0.1, "square", 0.2) + voice(["C6"], 0.5, "square", 0.22))

# Lose: the win jingle turned around, slower.
write_wav(f"{game}/assets/audio/sfx/kayip.wav",
          voice(["G4", "E4", "C4"], 0.14, "square", 0.2) + voice(["G3"], 0.6, "square", 0.2))

# Game over: three slow low notes going down in A minor.
write_wav(f"{game}/assets/audio/sfx/oyun_bitti.wav",
          voice(["A3", "F3"], 0.45, "triangle", 0.4) + voice(["D3"], 1.2, "triangle", 0.4))
print("ok")
