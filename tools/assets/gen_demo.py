"""Generates the demo's flat-color tileset (assets/tilesets/plain.png, plain.tsj)
and its rooms (rooms/bahce.tmj, rooms/ev.tmj), including every room object.

WARNING: overwrites the .tmj files. Once a room is edited by hand or in Tiled,
do not run this again for that room.

Usage: python3 tools/assets/gen_demo.py games/demo   (needs Pillow)
"""
import json, sys, os
from PIL import Image, ImageDraw

game = sys.argv[1]
T = 32
# gid -> (name, rgba)
TILES = [
    ("grass",   (90, 154, 74, 255)),
    ("dirt",    (184, 154, 106, 255)),
    ("tree",    (40, 74, 46, 255)),
    ("water",   (74, 122, 200, 255)),
    ("door",    (122, 74, 42, 255)),
    ("wood",    (168, 122, 74, 255)),
    ("wall",    (138, 138, 154, 255)),
    ("rug",     (168, 58, 58, 255)),
    ("canopy",  (30, 100, 40, 150)),   # semi-transparent, drawn above the player
    ("table",   (106, 74, 42, 255)),
    ("roof",    (122, 58, 58, 255)),
    ("dark",    (20, 20, 24, 255)),
]
COLS = 4
ROWS = (len(TILES) + COLS - 1) // COLS
img = Image.new("RGBA", (COLS * T, ROWS * T), (0, 0, 0, 0))
d = ImageDraw.Draw(img)
for i, (_, c) in enumerate(TILES):
    x, y = (i % COLS) * T, (i // COLS) * T
    d.rectangle([x, y, x + T - 1, y + T - 1], fill=c)
    edge = tuple(max(0, v - 30) for v in c[:3]) + (c[3],)
    d.rectangle([x, y, x + T - 1, y + T - 1], outline=edge)
os.makedirs(f"{game}/assets/tilesets", exist_ok=True)
img.save(f"{game}/assets/tilesets/plain.png")

G = {name: i + 1 for i, (name, _) in enumerate(TILES)}

tsj = {
    "type": "tileset", "version": "1.10", "tiledversion": "1.10.2",
    "name": "plain", "image": "plain.png",
    "imagewidth": COLS * T, "imageheight": ROWS * T,
    "tilewidth": T, "tileheight": T, "columns": COLS, "tilecount": len(TILES),
    "margin": 0, "spacing": 0,
}
json.dump(tsj, open(f"{game}/assets/tilesets/plain.tsj", "w"), indent=1)

def prop(name, value):
    t = "bool" if isinstance(value, bool) else "int" if isinstance(value, int) else "string"
    return {"name": name, "type": t, "value": value}

def obj(oid, ident, kind, x, y, w=1, h=1, **props):
    p = [prop("id", ident), prop("kind", kind)] + [prop(k, v) for k, v in props.items()]
    return {"id": oid, "name": ident, "type": "", "x": x * T, "y": y * T,
            "width": w * T, "height": h * T, "rotation": 0, "visible": True,
            "properties": p}

def tile_layer(lid, name, grid, visible=True):
    h, w = len(grid), len(grid[0])
    return {"id": lid, "name": name, "type": "tilelayer", "width": w, "height": h,
            "x": 0, "y": 0, "opacity": 1, "visible": visible,
            "data": [g for row in grid for g in row]}

def write_map(room_id, w, h, layers, objects, props):
    m = {
        "type": "map", "version": "1.10", "tiledversion": "1.10.2",
        "orientation": "orthogonal", "renderorder": "right-down", "infinite": False,
        "compressionlevel": -1, "width": w, "height": h, "tilewidth": T, "tileheight": T,
        "nextlayerid": len(layers) + 2, "nextobjectid": len(objects) + 1,
        "tilesets": [{"firstgid": 1, "source": "../assets/tilesets/plain.tsj"}],
        "layers": layers + [{"id": len(layers) + 1, "name": "objects", "type": "objectgroup",
                             "draworder": "topdown", "x": 0, "y": 0, "opacity": 1,
                             "visible": True, "objects": objects}],
        "properties": props,
    }
    os.makedirs(f"{game}/rooms", exist_ok=True)
    json.dump(m, open(f"{game}/rooms/{room_id}.tmj", "w"), indent=1)

def grid(w, h, v=0):
    return [[v] * w for _ in range(h)]

# ---- bahce: 26x18, bigger than the screen so the camera scrolls ----
W, H = 26, 18
ground, decor, above, coll = grid(W, H, G["grass"]), grid(W, H), grid(W, H), grid(W, H)
for y in range(H):
    for x in range(W):
        if x in (0, W - 1) or y in (0, H - 1):
            ground[y][x] = G["tree"]; coll[y][x] = G["tree"]
# house: roof rows 1-2, wall row 3, x 9..16; door at (12, 3)
for x in range(9, 17):
    for y in (1, 2):
        ground[y][x] = G["roof"]; coll[y][x] = G["roof"]
    ground[3][x] = G["wall"]; coll[3][x] = G["wall"]
ground[3][12] = G["door"]; coll[3][12] = 0
for y in range(4, 14):
    ground[y][12] = G["dirt"]
for x in range(13, 21):
    ground[13][x] = G["dirt"]
# pond
for y in range(10, 14):
    for x in range(3, 7):
        ground[y][x] = G["water"]; coll[y][x] = G["water"]
# pergola the player walks under
for x in range(17, 23):
    above[8][x] = G["canopy"]
# small pen around the chest; its gate is a fence object that vanishes
# once the player has the key
for x in range(19, 24):
    for y in (12, 14):
        ground[y][x] = G["tree"]; coll[y][x] = G["tree"]
ground[13][23] = G["tree"]; coll[13][23] = G["tree"]
write_map("bahce", W, H,
    [tile_layer(1, "ground", ground), tile_layer(2, "decor", decor),
     tile_layer(3, "above", above), tile_layer(4, "collision", coll, visible=False)],
    [obj(1, "baslangic", "spawn", 12, 10, facing="up"),
     obj(2, "kapi_onu", "spawn", 12, 4, facing="down"),
     obj(3, "ev_kapisi", "door", 12, 3, target_room="ev", target_spawn="kapi_ici"),
     obj(4, "deniz", "npc", 14, 6, sprite="deniz-default", facing="left", on_interact="deniz_konus"),
     obj(5, "cinar", "npc", 17, 6, sprite="cinar-default", facing="down",
         on_interact="cinar_konus", ambient="cinar_volta"),
     obj(6, "tabela", "sign", 10, 9, sprite="tabela-default", solid=True, on_interact="tabela"),
     obj(7, "gelecek_tabelasi", "sign", 8, 15, sprite="tabela-default", solid=True, on_interact="gelecek"),
     obj(8, "gol_kenari", "trigger", 7, 11, on_enter="gol_kenari"),
     obj(9, "cit", "decor", 19, 13, sprite="cit-default", solid=True, condition='not has_item("anahtar")',
         on_touch="cit_kilitli"),
     obj(10, "sandik", "item", 21, 13, sprite="sandik-default", solid=True, on_interact="sandik"),
     # Save point with its own script (heals, then `save_point`).
     obj(11, "kayit_isigi", "save_point", 14, 10, sprite="kayit-default", solid=True,
         on_interact="kayit_noktasi"),
     # M6: novel scene and the two kinds of game over.
     obj(12, "kader_tasi", "decor", 15, 15, sprite="kader-default", solid=True, on_interact="kader_tasi")],
    [prop("music", "bahce"), prop("on_load", "bahce_yuklendi")])

# ---- ev: 12x9, smaller than the screen so it is centered ----
W, H = 12, 9
ground, decor, above, coll = grid(W, H, G["wood"]), grid(W, H), grid(W, H), grid(W, H)
for y in range(H):
    for x in range(W):
        if y in (0, 1) or x in (0, W - 1) or y == H - 1:
            ground[y][x] = G["wall"]; coll[y][x] = G["wall"]
ground[H - 1][6] = G["door"]; coll[H - 1][6] = 0
for y in range(4, 7):
    for x in range(4, 8):
        decor[y][x] = G["rug"]
decor[2][2] = decor[2][3] = G["table"]
decor[2][8] = decor[2][9] = G["roof"]     # sofa
decor[5][1] = decor[6][1] = G["dirt"]     # bed
write_map("ev", W, H,
    [tile_layer(1, "ground", ground), tile_layer(2, "decor", decor),
     tile_layer(3, "above", above), tile_layer(4, "collision", coll, visible=False)],
    [obj(1, "kapi_ici", "spawn", 6, 7, facing="up"),
     obj(2, "cikis", "door", 6, 8, target_room="bahce", target_spawn="kapi_onu"),
     obj(3, "masa", "decor", 2, 2, w=2, solid=True, on_interact="masa"),
     obj(4, "kanepe", "decor", 8, 2, w=2, solid=True, on_interact="kanepe"),
     obj(5, "yatak", "decor", 1, 5, h=2, solid=True, on_interact="yatak"),
     obj(6, "anahtar", "item", 9, 6, sprite="anahtar-default", condition="not flags.anahtar_alindi",
         on_interact="anahtar"),
     # Save point without a script: Z opens the save menu directly.
     obj(7, "kayit_yildizi", "save_point", 10, 4, sprite="kayit-default", solid=True)],
    # No saving from the menu in the house; the save point still works.
    [prop("on_load", "ev_giris"), prop("save_allowed", False), prop("music", "ev")])
print("ok")
