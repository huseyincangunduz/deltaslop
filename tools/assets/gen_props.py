"""Generates flat-color placeholder sprites for the demo's props
(sign, key, fence, chest, save point, fate stone): assets/sprites/<name>-default.sprite.png + .ron.

Usage: python3 tools/assets/gen_props.py games/demo   (needs Pillow)
"""
import os, sys
from PIL import Image, ImageDraw, ImageFont

game = sys.argv[1]
OUT = (25, 20, 25)
sprites = f"{game}/assets/sprites"
os.makedirs(sprites, exist_ok=True)

def prop(name, draw_fn, size=(32, 32)):
    img = Image.new("RGBA", size, (0, 0, 0, 0))
    draw_fn(ImageDraw.Draw(img))
    img.save(f"{sprites}/{name}-default.sprite.png")
    with open(f"{sprites}/{name}-default.sprite.ron", "w") as f:
        f.write(f"// Placeholder prop: a single still frame.\n(\n    frame_size: ({size[0]}, {size[1]}),\n"
                "    animations: {\n        \"idle_down\": (row: 0, frames: [0], fps: 0),\n    },\n)\n")

def tabela(d):
    d.rectangle([14, 16, 17, 31], fill=(110, 75, 40), outline=OUT)
    d.rectangle([3, 4, 28, 18], fill=(200, 160, 100), outline=OUT)
    for y in (8, 12):
        d.line([7, y, 24, y], fill=(120, 90, 50))

def anahtar(d):
    d.ellipse([6, 12, 16, 22], outline=(240, 200, 60), width=3)
    d.rectangle([16, 16, 27, 18], fill=(240, 200, 60))
    d.rectangle([23, 18, 25, 22], fill=(240, 200, 60))

def cit(d):
    for x in (4, 14, 24):
        d.rectangle([x, 6, x + 4, 31], fill=(170, 130, 80), outline=OUT)
    d.rectangle([0, 12, 31, 15], fill=(150, 110, 60), outline=OUT)
    d.rectangle([0, 22, 31, 25], fill=(150, 110, 60), outline=OUT)

def sandik(d):
    d.rectangle([4, 12, 27, 29], fill=(150, 90, 40), outline=OUT)
    d.rectangle([4, 12, 27, 17], fill=(170, 110, 50), outline=OUT)
    d.rectangle([14, 16, 17, 20], fill=(240, 200, 60), outline=OUT)

def kayit(d):
    # Save point: a glowing four-pointed star.
    d.ellipse([6, 6, 25, 25], fill=(255, 240, 150, 90))
    d.polygon([(16, 2), (19, 13), (30, 16), (19, 19), (16, 30), (13, 19), (2, 16), (13, 13)],
              fill=(255, 225, 90), outline=OUT)
    d.ellipse([13, 13, 18, 18], fill=(255, 255, 230))

def kader(d):
    # Fate stone (M6 demo): grey standing stone with a glowing rune.
    d.rounded_rectangle([7, 4, 24, 30], radius=6, fill=(130, 130, 140), outline=OUT)
    d.rectangle([5, 27, 26, 31], fill=(100, 100, 110), outline=OUT)
    d.line([16, 9, 16, 22], fill=(200, 140, 255), width=2)
    d.line([11, 13, 21, 18], fill=(200, 140, 255), width=2)
    d.line([21, 13, 11, 18], fill=(200, 140, 255), width=2)

prop("tabela", tabela)

# Localized sign faces (DESIGN.md §5.1): tabela-default.sprite.<locale>.png.
# The plain file above stays as the language-neutral fallback.
def tabela_text(word):
    def draw(d):
        d.rectangle([14, 16, 17, 31], fill=(110, 75, 40), outline=OUT)
        d.rectangle([3, 4, 28, 18], fill=(200, 160, 100), outline=OUT)
        # The demo's own font has Turkish letters; no anti-aliasing for crisp pixels.
        font = ImageFont.truetype(f"{game}/assets/fonts/NotoSansMono-Regular.ttf", 10)
        d.fontmode = "1"
        w = d.textlength(word, font=font)
        d.text(((32 - w) / 2, 4), word, fill=(60, 35, 15), font=font)
    return draw

for locale, word in (("tr-tr", "GÖL"), ("en-us", "LAKE")):
    img = Image.new("RGBA", (32, 32), (0, 0, 0, 0))
    tabela_text(word)(ImageDraw.Draw(img))
    img.save(f"{sprites}/tabela-default.sprite.{locale}.png")
prop("kayit", kayit)
prop("anahtar", anahtar)
prop("cit", cit)
prop("sandik", sandik)
prop("kader", kader)

# ---- Portraits: portraits/<char>/<emotion>.png, 96x96 ----
CHARS = {
    "ada":   ((60, 40, 30),    (240, 200, 160), (220, 90, 90)),
    "bora":  ((230, 200, 80),  (240, 200, 160), (80, 140, 220)),
    "cem":   ((30, 30, 30),    (230, 190, 150), (110, 190, 110)),
    "deniz": ((180, 70, 40),   (240, 205, 170), (150, 90, 200)),
    "cinar": ((150, 150, 150), (225, 185, 150), (240, 150, 60)),
}
BG = {"neutral": (60, 60, 80), "happy": (70, 90, 60), "sad": (50, 60, 90), "angry": (100, 50, 50)}

def portrait(hair, skin, shirt, emotion):
    img = Image.new("RGBA", (96, 96), BG[emotion] + (255,))
    d = ImageDraw.Draw(img)
    d.rectangle([18, 78, 78, 95], fill=shirt, outline=OUT)
    d.ellipse([20, 14, 76, 80], fill=skin, outline=OUT, width=2)
    d.chord([18, 8, 78, 56], 180, 360, fill=hair, outline=OUT, width=2)
    # eyes
    ey = 46
    for ex in (36, 56):
        if emotion == "happy":
            d.arc([ex - 5, ey - 3, ex + 5, ey + 5], 200, 340, fill=OUT, width=2)
        else:
            d.ellipse([ex - 3, ey - 3, ex + 3, ey + 3], fill=OUT)
    if emotion == "angry":
        d.line([30, 36, 42, 41], fill=OUT, width=3)
        d.line([66, 36, 54, 41], fill=OUT, width=3)
    if emotion == "sad":
        d.line([30, 40, 42, 36], fill=OUT, width=2)
        d.line([66, 40, 54, 36], fill=OUT, width=2)
        d.ellipse([54, 52, 59, 60], fill=(120, 180, 240))
    # mouth
    if emotion == "happy":
        d.chord([38, 54, 58, 70], 0, 180, fill=(150, 50, 50), outline=OUT)
    elif emotion == "sad":
        d.arc([38, 62, 58, 74], 200, 340, fill=OUT, width=2)
    elif emotion == "angry":
        d.line([40, 66, 56, 64], fill=OUT, width=3)
    else:
        d.line([40, 65, 56, 65], fill=OUT, width=2)
    return img

for cid, (hair, skin, shirt) in CHARS.items():
    out = f"{game}/assets/portraits/{cid}"
    os.makedirs(out, exist_ok=True)
    for emotion in BG:
        portrait(hair, skin, shirt, emotion).save(f"{out}/{emotion}.png")
print("ok")
