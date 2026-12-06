"""Generates the demo's placeholder art for novel scenes:
full-body images (assets/fullbody/<id>/<emotion>.png) and backgrounds
(assets/backgrounds/<name>.png).

Usage: python3 tools/assets/gen_novel.py games/demo   (needs Pillow)
Deterministic: the stars use a fixed seed.
"""
import os, random, sys
from PIL import Image, ImageDraw

game = sys.argv[1]
OUT = (25, 20, 25)
SKIN = (240, 200, 160)
# id: (hair, shirt, pants), same colors as gen_chars.py
CHARS = {
    "ada":   ((60, 40, 30),  (220, 90, 90),  (60, 60, 90)),
    "deniz": ((180, 70, 40), (150, 90, 200), (50, 50, 70)),
}
EMOTIONS = ["neutral", "happy", "sad"]
W, H = 80, 200   # drawn size; saved at 2x with nearest-neighbour scaling

def figure(hair, shirt, pants, emotion):
    img = Image.new("RGBA", (W, H), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    cx = W // 2
    # legs
    d.rectangle([cx - 13, 120, cx - 3, 196], fill=pants, outline=OUT)
    d.rectangle([cx + 2, 120, cx + 12, 196], fill=pants, outline=OUT)
    # body and arms
    d.rounded_rectangle([cx - 20, 58, cx + 19, 128], radius=8, fill=shirt, outline=OUT)
    arm_y = 62 if emotion != "sad" else 66
    d.rounded_rectangle([cx - 28, arm_y, cx - 19, arm_y + 56], radius=4, fill=shirt, outline=OUT)
    d.rounded_rectangle([cx + 18, arm_y, cx + 27, arm_y + 56], radius=4, fill=shirt, outline=OUT)
    d.ellipse([cx - 28, arm_y + 52, cx - 19, arm_y + 62], fill=SKIN, outline=OUT)
    d.ellipse([cx + 18, arm_y + 52, cx + 27, arm_y + 62], fill=SKIN, outline=OUT)
    # head and hair
    d.ellipse([cx - 22, 6, cx + 21, 58], fill=SKIN, outline=OUT)
    d.chord([cx - 23, 3, cx + 22, 44], 180, 360, fill=hair, outline=OUT)
    # face
    ey = 32
    if emotion == "happy":
        for ex in (cx - 11, cx + 6):
            d.arc([ex, ey - 2, ex + 6, ey + 4], 180, 360, fill=OUT, width=2)
        d.arc([cx - 7, 38, cx + 6, 49], 0, 180, fill=OUT, width=2)
    elif emotion == "sad":
        for ex in (cx - 11, cx + 6):
            d.rectangle([ex + 2, ey, ex + 4, ey + 3], fill=OUT)
        d.line([cx - 13, ey - 5, cx - 6, ey - 8], fill=OUT, width=2)
        d.line([cx + 5, ey - 8, cx + 12, ey - 5], fill=OUT, width=2)
        d.arc([cx - 6, 44, cx + 5, 52], 180, 360, fill=OUT, width=2)
        d.rectangle([cx - 11, ey + 6, cx - 10, ey + 10], fill=(110, 160, 230))
    else:
        for ex in (cx - 11, cx + 6):
            d.rectangle([ex + 2, ey, ex + 4, ey + 3], fill=OUT)
        d.line([cx - 5, 45, cx + 4, 45], fill=OUT, width=2)
    return img.resize((W * 2, H * 2), Image.NEAREST)

for cid, (hair, shirt, pants) in CHARS.items():
    out = f"{game}/assets/fullbody/{cid}"
    os.makedirs(out, exist_ok=True)
    for emotion in EMOTIONS:
        figure(hair, shirt, pants, emotion).save(f"{out}/{emotion}.png")

BW, BH = 320, 240   # 4:3 like the virtual screen; the engine scales it up
bg_dir = f"{game}/assets/backgrounds"
os.makedirs(bg_dir, exist_ok=True)

def gradient(top, bottom):
    img = Image.new("RGB", (BW, BH))
    d = ImageDraw.Draw(img)
    for y in range(BH):
        k = y / (BH - 1)
        d.line([0, y, BW, y], fill=tuple(round(a + (b - a) * k) for a, b in zip(top, bottom)))
    return img, d

# ruya: dream sky with stars and a pale moon.
img, d = gradient((20, 10, 50), (120, 60, 140))
random.seed(3)
for _ in range(70):
    x, y = random.randrange(BW), random.randrange(BH * 2 // 3)
    d.point((x, y), fill=(255, 255, 220))
d.ellipse([230, 30, 270, 70], fill=(240, 235, 200))
d.ellipse([242, 26, 282, 66], fill=(40, 22, 75))   # crescent
d.rectangle([0, 200, BW, BH], fill=(40, 25, 60))
img.save(f"{bg_dir}/ruya.png")

# gol: the lake at dusk.
img, d = gradient((250, 170, 110), (120, 90, 160))
d.ellipse([130, 120, 190, 180], fill=(255, 220, 140))
d.rectangle([0, 150, BW, BH], fill=(50, 90, 140))
for y in range(158, BH, 9):
    d.line([40 + (y * 7) % 60, y, 120 + (y * 7) % 60, y], fill=(110, 150, 190))
    d.line([190 - (y * 5) % 50, y + 3, 260 - (y * 5) % 50, y + 3], fill=(110, 150, 190))
d.polygon([(0, 150), (60, 118), (110, 150)], fill=(40, 70, 50))
d.polygon([(230, 150), (290, 110), (BW, 128), (BW, 150)], fill=(40, 70, 50))
img.save(f"{bg_dir}/gol.png")
print("ok")
