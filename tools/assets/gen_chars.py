"""Generates flat-color placeholder character art for the demo:
walk sheets (assets/sprites/<id>-<outfit>.sprite.png + .ron), portraits
(assets/portraits/<id>/<emotion>.png) and data/characters/<id>.ron.

Usage: python3 tools/assets/gen_chars.py games/demo   (needs Pillow)
"""
import os, sys
from PIL import Image, ImageDraw

game = sys.argv[1]
FW, FH = 32, 48
ROWS = ["down", "left", "right", "up"]
CHARS = {
    # id: (hair, shirt, pants)
    "ada":  ((60, 40, 30),   (220, 90, 90),  (60, 60, 90)),
    "bora": ((230, 200, 80), (80, 140, 220), (70, 50, 40)),
    "cem":  ((30, 30, 30),   (110, 190, 110), (90, 90, 90)),
    "deniz": ((180, 70, 40),  (150, 90, 200), (50, 50, 70)),
    "cinar": ((150, 150, 150), (240, 150, 60), (60, 80, 60)),
}
# Starting stats written to data/characters/<id>.ron: (max_hp, max_mp)
STATS = {"ada": (24, 12), "bora": (30, 6), "cem": (18, 16), "deniz": (20, 10), "cinar": (20, 10)}
# Battle (COMBAT.md): (attack, defense, shot). The soul tint is the shirt color.
# Ada fires fast and straight, Bora a weak fan (and takes hits well), Cem slow and strong.
BATTLE = {
    "ada":  (6, 1, "(every: 0.18, speed: 380)"),
    "bora": (5, 3, "(every: 0.35, count: 3, spread_deg: 24, speed: 320, power: 0.6)"),
    "cem":  (6, 0, "(every: 0.6, speed: 260, power: 2.5)"),
    "deniz": (5, 1, "()"),
    "cinar": (5, 1, "()"),
}
# Extra outfits: (char, outfit) -> shirt color override
OUTFITS = {("ada", "pajama"): (170, 210, 240)}
SKIN = (240, 200, 160)
OUT = (25, 20, 25)

def frame(d, ox, oy, facing, step, hair, shirt, pants):
    cx = ox + FW // 2
    # legs: step 0 = together, 1 = left forward, 2 = right forward
    ly = oy + 36
    l_off, r_off = {0: (0, 0), 1: (-2, 1), 2: (1, -2)}[step]
    d.rectangle([cx - 6, ly + min(0, l_off), cx - 2, oy + 45 + l_off], fill=pants, outline=OUT)
    d.rectangle([cx + 1, ly + min(0, r_off), cx + 5, oy + 45 + r_off], fill=pants, outline=OUT)
    # body
    d.rounded_rectangle([cx - 8, oy + 22, cx + 7, oy + 38], radius=3, fill=shirt, outline=OUT)
    # head
    d.ellipse([cx - 9, oy + 4, cx + 8, oy + 23], fill=SKIN, outline=OUT)
    # hair + eyes depend on facing
    if facing == "up":
        d.ellipse([cx - 9, oy + 4, cx + 8, oy + 21], fill=hair, outline=OUT)
    else:
        d.chord([cx - 9, oy + 3, cx + 8, oy + 18], 180, 360, fill=hair, outline=OUT)
        eyes = {"down": [cx - 5, cx + 3], "left": [cx - 7], "right": [cx + 5]}[facing]
        for ex in eyes:
            d.rectangle([ex, oy + 13, ex + 1, oy + 15], fill=OUT)
    # arms swing with step
    swing = {0: 0, 1: 2, 2: -2}[step]
    if facing in ("down", "up"):
        d.rectangle([cx - 11, oy + 24 + swing, cx - 9, oy + 33 + swing], fill=SKIN, outline=OUT)
        d.rectangle([cx + 8, oy + 24 - swing, cx + 10, oy + 33 - swing], fill=SKIN, outline=OUT)
    else:
        ax = cx - 1 + swing
        d.rectangle([ax, oy + 24, ax + 2, oy + 33], fill=SKIN, outline=OUT)

out_dir = f"{game}/assets/sprites"
os.makedirs(out_dir, exist_ok=True)
os.makedirs(f"{game}/data/characters", exist_ok=True)
def sheets():
    for cid, (hair, shirt, pants) in CHARS.items():
        yield cid, "default", hair, shirt, pants
    for (cid, outfit), shirt in OUTFITS.items():
        hair, _, pants = CHARS[cid]
        yield cid, outfit, hair, shirt, pants

for cid, outfit, hair, shirt, pants in sheets():
    img = Image.new("RGBA", (FW * 3, FH * 4), (0, 0, 0, 0))
    d = ImageDraw.Draw(img)
    for r, facing in enumerate(ROWS):
        for c in range(3):
            frame(d, c * FW, r * FH, facing, c, hair, shirt, pants)
    img.save(f"{out_dir}/{cid}-{outfit}.sprite.png")
    anims = []
    for r, facing in enumerate(ROWS):
        anims.append(f'        "idle_{facing}": (row: {r}, frames: [0], fps: 0),')
        anims.append(f'        "walk_{facing}": (row: {r}, frames: [1, 0, 2, 0], fps: 8),')
    with open(f"{out_dir}/{cid}-{outfit}.sprite.ron", "w") as f:
        f.write("// Placeholder sprite: 3 columns (stand, step L, step R) x 4 rows (down, left, right, up).\n")
        f.write("(\n    frame_size: (32, 48),\n    animations: {\n" + "\n".join(anims) + "\n    },\n)\n")
    if outfit != "default":
        continue
    with open(f"{game}/data/characters/{cid}.ron", "w") as f:
        hp, mp = STATS[cid]
        atk, dfn, shot = BATTLE[cid]
        r, g, b = shirt
        f.write(f'(\n    name_key: "char_{cid}",\n    sprite: "{cid}",\n    outfit: "default",\n'
                f'    max_hp: {hp},\n    max_mp: {mp},\n'
                f'    attack: {atk},\n    defense: {dfn},\n    soul_tint: ({r}, {g}, {b}),\n'
                f'    shot: {shot},\n)\n')
print("ok")
