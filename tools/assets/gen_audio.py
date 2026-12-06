"""Generates the demo's placeholder audio: short chiptune loops for music and
two sound effects, as 16-bit mono WAV (standard library only).

  assets/audio/music/bahce.wav   garden: bright, major
  assets/audio/music/ev.wav      house: slow and calm
  assets/audio/music/gizem.wav   mystery: minor, sparse (after finding the key)
  assets/audio/sfx/su_sicramasi.wav   splash
  assets/audio/sfx/kayit.wav          save point chime

Usage: python3 tools/assets/gen_audio.py games/demo
Deterministic: the noise uses a fixed seed, so re-running gives the same files.
"""
import math, os, random, struct, sys, wave

game = sys.argv[1]
RATE = 22050

def note_freq(name):
    """'A4' → 440 Hz. Sharps as 'C#4'. '-' = rest."""
    names = {"C": -9, "C#": -8, "D": -7, "D#": -6, "E": -5, "F": -4, "F#": -3,
             "G": -2, "G#": -1, "A": 0, "A#": 1, "B": 2}
    pitch, octave = name[:-1], int(name[-1])
    return 440.0 * 2 ** ((names[pitch] + 12 * (octave - 4)) / 12)

def tone(freq, secs, wave_kind="square", vol=0.3, decay=3.0):
    n = int(RATE * secs)
    out = []
    for i in range(n):
        t = i / RATE
        phase = (freq * t) % 1.0
        if wave_kind == "square":
            v = 1.0 if phase < 0.5 else -1.0
        elif wave_kind == "triangle":
            v = 4 * abs(phase - 0.5) - 1
        else:
            v = math.sin(2 * math.pi * phase)
        # Short attack, exponential decay, and a fade at the very end so
        # notes (and the loop point) never click.
        env = min(1.0, t / 0.01) * math.exp(-decay * t) * min(1.0, (n - i) / (RATE * 0.01))
        out.append(v * env * vol)
    return out

def track(melody, bass, beat, lead="square", bass_kind="triangle"):
    """melody/bass: lists of (note, beats). Both lines are mixed."""
    def line(notes, kind, vol, decay):
        samples = []
        for name, beats in notes:
            secs = beats * beat
            if name == "-":
                samples += [0.0] * int(RATE * secs)
            else:
                samples += tone(note_freq(name), secs, kind, vol, decay)
        return samples
    a = line(melody, lead, 0.18, 2.5)
    b = line(bass, bass_kind, 0.35, 1.2)
    n = max(len(a), len(b))
    a += [0.0] * (n - len(a))
    b += [0.0] * (n - len(b))
    return [x + y for x, y in zip(a, b)]

def save(path, samples):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with wave.open(path, "wb") as w:
        w.setnchannels(1)
        w.setsampwidth(2)
        w.setframerate(RATE)
        w.writeframes(b"".join(struct.pack("<h", int(max(-1, min(1, s)) * 32000)) for s in samples))

music = f"{game}/assets/audio/music"
sfx = f"{game}/assets/audio/sfx"

# Garden: C major, 8 beats per bar, 2 bars.
save(f"{music}/bahce.wav", track(
    [("E5", 1), ("G5", 1), ("C6", 1), ("G5", 1), ("A5", 1), ("G5", 1), ("E5", 1), ("D5", 1),
     ("C5", 1), ("E5", 1), ("G5", 1), ("E5", 1), ("F5", 1), ("E5", 1), ("D5", 2)],
    [("C3", 2), ("G2", 2), ("A2", 2), ("G2", 2), ("F2", 2), ("C3", 2), ("G2", 4)],
    beat=0.25))

# House: slow, soft sine lead.
save(f"{music}/ev.wav", track(
    [("C5", 2), ("E5", 2), ("D5", 2), ("G4", 2), ("A4", 2), ("C5", 2), ("B4", 4)],
    [("F2", 4), ("C3", 4), ("A2", 4), ("G2", 4)],
    beat=0.4, lead="sine"))

# Mystery: A minor, sparse.
save(f"{music}/gizem.wav", track(
    [("A4", 1), ("-", 1), ("C5", 1), ("-", 1), ("E5", 1), ("D#5", 1), ("-", 2),
     ("A4", 1), ("-", 1), ("B4", 1), ("-", 1), ("G#4", 2), ("-", 2)],
    [("A2", 8), ("E2", 8)],
    beat=0.3, lead="triangle"))

# Splash: filtered noise burst with a falling blip.
random.seed(7)
n = int(RATE * 0.45)
smooth, splash = 0.0, []
for i in range(n):
    t = i / RATE
    smooth += (random.uniform(-1, 1) - smooth) * 0.35
    blip = math.sin(2 * math.pi * (900 - 1200 * t) * t) * math.exp(-12 * t)
    splash.append((smooth * 0.7 * math.exp(-7 * t) + blip * 0.3) * min(1.0, (n - i) / 200))
save(f"{sfx}/su_sicramasi.wav", splash)

# Save chime: two rising sine notes.
save(f"{sfx}/kayit.wav", tone(note_freq("E6"), 0.12, "sine", 0.4, 6) +
     tone(note_freq("B6"), 0.45, "sine", 0.4, 5))
print("ok")
