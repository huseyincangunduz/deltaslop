# JRPG Motoru — Tasarım Dokümanı

> Omori / Undertale / Deltarune tarzı 2D JRPG'ler için, **veri ve script odaklı** bir motor.
> Temel ilke: **Yeni bir oyun yapmak için motor koduna dokunulmaz.** Oyun = bir klasör (haritalar, scriptler, assetler, çeviriler). Motor bu klasörü okur ve çalıştırır.

---

## 0. Teknik Kararlar (Özet)

| Konu | Karar | Neden |
|---|---|---|
| Dil | **Rust** (stable, edition 2021) | Performans, güvenlik, öğrenme hedefiyle uyumlu |
| Grafik/ses/input | **macroquad** | Basit, hızlı derlenir, wasm/web export var. Bevy bu ölçek için fazla ağır |
| Harita editörü | **Tiled** (`.tmj` JSON export) | Kendi editörünü yazmak aylar sürer; Tiled ücretsiz, katmanlı, object property destekli |
| Veri dosyaları (insan yazar) | **RON** (`.ron`) | Rust/serde ile doğal, JSON'dan okunaklı, yorum destekli |
| Veri dosyaları (dağıtım) | **postcard** (binary) | `pack` aracı tüm RON/Tiled verisini küçük binary'ye çevirir → "JSON ağır" sorunu çözülür |
| Senaryo | Kendi dilimiz: **`.story`** (Ren'Py benzeri, girintili) | İnsan diline yakın, yazar dostu |
| Çeviri | Satır ID tabanlı tablolar (`lang/<locale>/*.ron`) | Script tek dilde yazılır, çeviriler ayrı tutulur |
| Çözünürlük | Sanal 640×480 render target, tam sayı ölçekleme | Pixel-perfect, Omori ile aynı oran |
| Dünyada hareket | **Grid tabanlı**, kare boyutu `game.ron`'da (varsayılan 32px) | Basit çarpışma, net etkileşim, kolay NPC/ara sahne ve parti takibi. Savaştaki ruh hareketi serbesttir. |

---

## 1. Proje Yapısı

```
deltaslop/
├─ Cargo.toml               # workspace
├─ crates/
│  ├─ engine/               # çalışma zamanı: modlar, render, input, ses
│  ├─ story/                # .story lexer + parser + AST + interpreter (macroquad'dan bağımsız!)
│  ├─ data/                 # serde tipleri: room, item, enemy, pattern, encounter, character, save
│  └─ tools/                # CLI, binary adı `deltaslop`: `deltaslop pack`, `deltaslop check`, `deltaslop lang-extract`
├─ runner/                  # binary: `runner <oyun_klasörü>`
└─ games/
   └─ demo/                 # örnek oyun (motor testleri bu oyunla yapılır)
```

`story` ve `data` crate'leri grafik kütüphanesine bağımlı **olmamalı** → birim testleri pencere açmadan çalışır.

### Oyun klasörü

```
games/demo/
├─ game.ron                 # oyun ayarları (başlık, başlangıç odası, parti, para birimleri, save modu)
├─ rooms/                   # Tiled haritaları: <room_id>.tmj
├─ story/                   # *.story scriptleri
├─ data/
│  ├─ characters/*.ron      # oyuncu karakterleri ve NPC'ler
│  ├─ items/*.ron
│  ├─ enemies/*.ron
│  ├─ encounters/*.ron      # savaş karşılaşmaları: düşmanlar, arka plan, müzik (bkz. COMBAT.md)
│  └─ patterns/*.ron        # mermi desenleri
├─ assets/
│  ├─ tilesets/
│  ├─ objects/              # sign.general.png, sign.tr-tr.png, sign.en-us.png
│  ├─ sprites/              # kel-default.sprite.png + kel-default.sprite.ron
│  ├─ fullbody/             # kel/neutral.png, kel/happy.png ...
│  ├─ portraits/            # kel/happy.png, kel/sad.png ...
│  ├─ audio/
│  └─ fonts/
└─ lang/
   ├─ tr-tr/*.ron
   └─ en-us/*.ron
```

---

## 2. Motor Mimarisi

### 2.1 Mod yığını (state stack)

Motor her an bir **mod yığını** çalıştırır. En üstteki mod input alır; alttakiler çizilmeye devam edebilir (örn. diyalog kutusu dünyanın üstünde).

| Mod | Açıklama |
|---|---|
| `Explore` | Serbest dolaşım, çarpışma, etkileşim |
| `Dialogue` | Diyalog kutusu, portre, seçim menüsü |
| `Cutscene` | Script'in kontrolü ele aldığı sahne (NPC yürütme, kamera, bekleme) |
| `Novel` | Ren'Py tarzı tam ekran hikaye: arka plan + boydan karakterler + metin |
| `Combat` | Savaş |
| `Menu` | Envanter, parti, ayarlar, kayıt |
| `GameOver` | Varsayılan game over ekranı (override edilebilir) |
| `Title` | Başlık ekranı |

> **"Ren'Py tarzı akış"** ayrı bir sistem değil: `Novel` modu, script'in `novel` bloğuyla açılır. Böylece aynı script hem dünyada hem görsel roman sahnesinde çalışır. "Özel odalar"a gerek kalmaz ama istenirse bir oda tamamen `novel` sahnesi tetikleyen bir alan olabilir.

### 2.2 Ana döngü

```
loop {
    input.poll()
    story_vm.step(dt)       // ana kanal + ambiyans kanalı ilerler, komut üretir (§2.3)
    mode_stack.update(dt)   // komutları uygular
    mode_stack.draw()       // sanal 640x480'e çiz, sonra ekrana ölçekle
}
```

Script VM **komut üretir**, motor **uygular**. Örneğin `show kel sad` → `Command::ShowPortrait { who: "kel", emotion: "sad" }`. Bu ayrım `story` crate'ini test edilebilir tutar.

### 2.3 Script kanalları
Script'ler iki kanalda çalışır:

| Kanal | Ne çalışır | Eşzamanlılık |
|---|---|---|
| **Ana (story)** | Hikaye akışı: `on_interact`, `on_enter`, `on_touch`, `on_load`, hook'lar, konsoldan `jump` | Aynı anda **tek** script. Meşgulken gelen tetikler **FIFO kuyruğa** girer, sırası gelince çalışır. Çalışırken oyuncunun dünyadaki hareketi kilitlenir. |
| **Ambiyans** | Arka plan davranışları: NPC'nin volta atması, kuşların uçması, periyodik ses | **Paralel**, istendiği kadar script. Oyuncu girdisini kilitlemez. |

- Ambiyans script'i başlatma: oda/obje property'si `ambient: <label>` (oda yüklenince başlar) veya `ambient start <label>` / `ambient stop <label>` komutları.
- Oda değişince o odanın ambiyans script'leri durdurulur.
- Ambiyans kanalında **oyuncuyu bekleten komutlar yasak**: konuşma, `menu`, `battle`, `novel`, `teleport`, `lock_input`, `save_point`. `deltaslop check` bunları hata olarak raporlar. Çalışma anında karşılaşılırsa uyarı loglanır ve komut atlanır.

---

## 3. Global Durum (Global Scope)

Script'ten erişilebilen tek kaynak. Kaydedilen her şey burada.

```rust
struct GlobalState {
    party: Vec<CharacterId>,        // sıralı; party[0] = takım lideri (ayrı alan yok, `leader()` bunu döndürür)
    members: HashMap<CharacterId, MemberStats>, // hp, max_hp, mp, max_mp, level, exp, emotion
    wallet: u64,                    // en küçük birim cinsinden
    inventory: Inventory,           // item_id -> adet
    flags: HashMap<String, Value>,  // bool | int | string — script değişkenleri
    current_room: RoomId,
    player_tile: (i32, i32), facing: Dir,   // kare koordinatı
    save_policy: SavePolicy,
    play_time: f64,
    room_state: HashMap<RoomId, HashMap<ObjectId, ObjectState>>, // açılmış sandık, toplanmış eşya vb.
}
```

### Para birimleri
`game.ron` içinde tanımlanır, içeride tek bir tam sayı tutulur:

```ron
currency: [
    (id: "altin", value: 100),
    (id: "gumus", value: 10),
    (id: "bakir", value: 1),
],
```
`wallet = 1234` → "12 altın 3 gümüş 4 bakır" olarak gösterilir. Tek birimli oyun için listeye tek eleman yazılır.

### Takım lideri
- Lider her zaman `party[0]`'dır. Ayrı bir alan tutulmaz, böylece iki kaynağın birbiriyle çelişmesi mümkün olmaz.
- Explore modunda haritada görünen ve kontrol edilen karakter liderdir.
- Diğer üyeler lideri takip eder (Omori tarzı "yılan" takibi, adım geçmişi kuyruğu ile).
- Lider değiştirme: menüden veya script'ten (`leader basil` → basil `party[0]`'a taşınır). `game.ron`'da `allow_leader_switch: bool`.

### Deneyim puanı (EXP)
- **Düşmüş** üye: HP < 1. Düşmüş üyeler EXP almaz.
- **Savaş EXP'si** (düşmanların `exp` toplamı) savaş sonunda düşmemiş üyelere dağıtılır. Dağıtım o savaşta **alınan hasara göre ağırlıklıdır**: en çok hasar alan en çok EXP'yi, en az hasar alan en az EXP'yi alır.
  - Formül: toplamın `exp_damage_weight` kadarı (`game.ron`, varsayılan `0.5`) alınan hasarla orantılı dağıtılır. Kalanı eşit bölünür. Kimse hasar almadıysa tamamı eşit bölünür. Yuvarlamadan artan puan en çok hasar alana verilir.
- **Script EXP'si**: `give exp <n>` düşmemiş üyelere eşit bölünür. `give exp <n> <kar>` yalnızca o kişiye verilir.

### Duygu (emotion)
Her üyenin bir `emotion` alanı vardır (`neutral`, `happy`, `sad`, `angry` ...; liste `game.ron`'da). Script: `emotion kel sad`.

Duygu **yalnızca anlatıya aittir**: portreleri, boydan görselleri ve diyalogları belirler, scriptlerde koşul olarak kullanılabilir (`if party.kel.emotion == "sad":`). **Hiçbir stat ya da savaş mekaniğini etkilemez.** Savaşta en fazla karakterin savaş sprite'ında görsel olarak yansıyabilir (opsiyonel, `battle_sprite` duyguya göre varyasyon seçer); oyuncudan takip etmesi beklenmez.

---

## 4. Odalar (Rooms)

### 4.1 Yazım: Tiled
- Her oda bir `rooms/<room_id>.tmj`. `room_id` = dosya adı → **global benzersiz**.
- Tileset'ler `.tmj` içine **gömülü** olmalı ya da JSON (`.tsj`) olarak dışarıda durmalı. XML `.tsx` desteklenmez: yükleyici bunu net bir hata mesajıyla bildirir.
- Katmanlar (isim kuralı):
  - `ground`, `decor`, `above` → tile katmanları (`above` oyuncunun üstünde çizilir)
  - `collision` → tile katmanı (dolu = geçilmez) veya dikdörtgen objeler
  - `objects` → nesne katmanı: NPC'ler, eşyalar, tabelalar, kapılar, tetik alanları
- Her objenin **`id` property'si** vardır (string). **Oda içinde benzersiz** olmalı. Tam referans: `room_id/object_id` (örn. `basil_house/kel`).

### 4.2 Grid hareketi
- Harita `tile_size` (varsayılan 32px) karelere bölünür; karakterler ve NPC'ler her zaman bir karenin üstünde **durur**.
- Yön tuşuna basınca karakter bir sonraki kareye **animasyonlu kayar** (yürüme ~0.2 sn/kare, koşma `Shift` ile ~0.1 sn/kare; `game.ron`: `walk_step_time`, `run_step_time`, `tap_threshold`). Hareket başladıysa kare tamamlanır, yarı yolda durulmaz.
- Tuş basılı tutulursa kareden kareye kesintisiz yürünür.
- Tuşa çok kısa basmak (~80 ms altında) sadece **yön değiştirir**, hareket ettirmez (RPG Maker davranışı). Böylece yerinde dönüp etkileşim kurmak kolaylaşır.
- Çarpışma kare bazlıdır: `collision` katmanındaki dolu kareler, `solid` objeler ve NPC'lerin bulunduğu/gitmekte olduğu kareler geçilmez.
- Etkileşim (Z): karakterin **baktığı kare** kontrol edilir. Tezgah gibi durumlar için objeye `interact_through: true` verilirse bir kare ötesi de kontrol edilir.
- Çapraz hareket yok.
- Parti takibi: her üye, önündekinin bir önceki karesine yürür (adım kuyruğu). Takipçiler liderle aynı hızda ve senkron yürür, çarpışmaya katılmaz; lider takipçilerin içinden geçebilir. Ekranda aşağıda olan karakter üstte çizilir.
- Script'te konumlar kare cinsindendir: `move kel to 5 3`, `move kel right 3`.

### 4.3 Obje özellikleri (Tiled custom properties)

| Property | Tip | Açıklama |
|---|---|---|
| `id` | string | Oda içinde benzersiz |
| `kind` | enum | `npc`, `item`, `sign`, `door`, `trigger`, `save_point`, `decor`, `spawn`. Yazılmazsa Tiled'ın **Class** alanı kullanılır, o da boşsa `decor` |
| `sprite` | string | `kel-default` gibi sprite referansı. Sprite'ı olan obje haritada çizilir ve `move`/`face` ile hareket ettirilebilir. `npc` türü her zaman geçilmez, diğerleri `solid` ise. Z ile konuşulan NPC oyuncuya döner |
| `solid` | bool | Çarpışma |
| `on_interact` | string | Z ile etkileşimde çağrılacak story label'ı |
| `on_enter` | string | Alana girince (trigger) |
| `on_touch` | string | Değince: oyuncu objeye doğru yürümeye çalışınca veya üstüne basınca (örn. düşman sprite'ı → savaş) |
| `condition` | string | İfade; false ise obje yok sayılır: çizilmez, çarpışmaz, etkileşmez (örn. `not flags.kapi_acik`). İçinde `room.*` objenin kendisini gösterir. Her karede değerlendirilir |
| `interact_through` | bool | Z ile etkileşimde bir kare ötesine de bakılır (tezgah) |
| `target_room`, `target_spawn` | string | `door` için. `target_spawn` = hedef odadaki bir `spawn` objesinin `id`'si. Kapı, oyuncu kapının karesine **adım atınca** tetiklenir |
| `facing` | enum | `spawn` için, varsayılan `down`: karakterlerin doğduğunda baktığı yön |
| `ambient` | string | Oda yüklenince ambiyans kanalında başlayan label (§2.3) |

**`spawn` objeleri** normal oynanışta görünmez ve çarpışmaya katılmaz (F1 debug overlay'de gösterilir). `teleport <oda> <spawn_id>` ile ya da bir kapıdan geçince parti o karede, spawn'ın `facing` yönüne bakarak doğar. Takipçiler liderle aynı kareden başlar. Spawn bulunamazsa odanın ilk spawn'ı kullanılır, odada hiç spawn yoksa (0,0) karesi; ikisinde de uyarı loglanır.

Odanın kendi property'leri: `music`, `on_load` (oda yüklenince çalışan label), `ambient`, `save_allowed`.

### 4.4 Derleme
`deltaslop pack games/demo` → önce `check` çalışır (hata varsa paket yapılmaz), sonra motorun okuduğu her dosya (`.tmj/.tsj/.ron/.story` ve görsel/ses/font: `.png/.wav/.ogg/.ttf/.otf`) oyun klasöründeki yoluyla `games/demo/build/game.pak`'a (postcard) yazılır; Tiled JSON boşluksuz yeniden yazılır. Başka türler (lisans `.txt`, Tiled proje dosyası...) alınmaz ve listelenir. `-o <dosya>` ile başka yere yazılır. Geliştirme sırasında motor ham dosyaları okur (**hot reload**: F5 ile oda/script yeniden yüklenir), dağıtımda `.pak` okur: `runner game.pak`, içinde `game.pak` olan bir klasör, ya da argümansız (exe'nin yanındaki `game.pak`). Motorun bütün okumaları `data::vfs`'ten geçer; paket bağlıysa oyun kökü altındaki yollar paketten gelir, kayıt klasörü her zaman diskten.

---

## 5. Assetler ve Yerelleştirilmiş Assetler

### 5.1 Çok dilli asset çözümleme
`objects/sign` istendiğinde sırasıyla aranır:
1. `sign.<aktif_dil>.png` (örn. `sign.tr-tr.png`)
2. `sign.<varsayılan_dil>.png`
3. `sign.general.png`
4. Bulunamazsa: pembe-siyah "eksik texture" + konsola uyarı (çökme yok).

### 5.2 Sprite map'leri
`sprites/<karakter>-<varyasyon>.sprite.png` + yanında aynı isimli `.sprite.ron`:

```ron
(
    frame_size: (32, 48),
    animations: {
        "idle_down":  (row: 0, frames: [0],          fps: 0),
        "walk_down":  (row: 0, frames: [1, 0, 2, 0], fps: 8),
        "walk_left":  (row: 1, frames: [1, 0, 2, 0], fps: 8),
        "walk_right": (row: 2, frames: [1, 0, 2, 0], fps: 8),
        "walk_up":    (row: 3, frames: [1, 0, 2, 0], fps: 8),
    },
)
```
Varyasyon örnekleri: `kel-default`, `kel-pajama`, `kel-wet`. Script: `outfit kel pajama`.

Karakter dosyası `data/characters/<id>.ron` (id = dosya adı):
```ron
(
    name_key: "char_ada",   // görünen adın çeviri anahtarı
    sprite: "ada",          // sprites/ada-<outfit>.sprite.png
    outfit: "default",      // başlangıç kıyafeti
)
```
İstenen kıyafetin sprite'ı yoksa `<sprite>-default` denenir, o da yoksa yer tutucu kutu çizilir. Animasyon adı yoksa sırasıyla `walk_<yön>` → `idle_<yön>` → `idle_down` denenir.

### 5.3 Boydan görseller ve portreler
- `fullbody/<karakter>/<duygu>.png` → `Novel` modu ve özel sahneler.
- `portraits/<karakter>/<duygu>.png` → diyalog kutusunun yanında.
- Duygu bulunamazsa `neutral.png`'ye düşer.
- Portre **animasyonlu** olabilir: `portraits/kel/cry.png` + `cry.sprite.ron` (Omori'deki ağlama gibi).

---

## 6. Senaryo Dili: `.story`

Ren'Py'den ilham alan, girinti tabanlı, yazara yakın bir dil. Amaç: **yazar programcı olmak zorunda kalmasın**, ama koşul/değişken gücü olsun.

### 6.1 Örnek

```story
# story/basil_house.story

label basil_kapi:
    show kel happy
    kel "Hey! Sonunda geldin!"                    #line:bh_001
    if flags.basil_evinde_uyudu:
        show kel cry
        kel "...Neden uyanmadın?"                 #line:bh_002
        emotion kel sad
    else:
        show basil neutral
        basil "Çiçekleri suladım bu sabah."       #line:bh_003

    menu:
        "İçeri gir":                              #line:bh_004
            teleport basil_house_inside spawn_door
        "Biraz daha uyu":                         #line:bh_005
            set flags.basil_evinde_uyudu = true
            fade out 1.0
            jump basil_kapi

label kirik_tabela:
    sign "Dikkat: köpek var."                     #line:bh_006

label kanepe_altinda_para:
    if room.picked:                               # bu objenin kalıcı durumu
        narrator "Burada başka bir şey yok."      #line:bh_007
    else:
        give money 250
        narrator "Kanepenin altında para buldun!" #line:bh_008
        set room.picked = true

label haydut_savasi:
    battle haydutlar music battle_01:
        on win:
            give exp 40
            jump haydut_sonrasi
        on lose:
            # yazılmazsa varsayılan: game_over
            novel:
                bg hastane
                show sunny fullbody sad
                narrator "Gözlerini bir hastane odasında açtın..."  #line:bh_009
            teleport hastane spawn_bed
```

### 6.2 Sözdizimi kuralları
- Girinti 4 boşluk (tab hatası açıkça raporlanır, satır/sütun ile).
- `#` yorum. `#line:<id>` özel etiket: o satırın **çeviri anahtarı**.
- `show <kar> <duygu>`: `novel:` bloğu içinde varsayılan olarak **boydan görsel** (fullbody), dışında **portre** gösterir. Açıkça seçmek için `show <kar> fullbody <duygu>` / `show <kar> portrait <duygu>`.
- Karakter konuşması: `<karakter_id> "metin"`. `narrator` ve `sign` özel konuşmacılar (portresiz). Komut adları (`show`, `music`, `move`...) ayrılmış kelimedir, karakter adı olamaz.
- Label'lar tüm dosyalarda **global**dir; aynı ad iki kez tanımlanamaz. Bir label'ın sonuna gelindiğinde script biter (bir sonraki label'a geçilmez); `call` ile çağrıldıysa çağırana döner.
- `show <kar>` duygu yazılmadan kullanılırsa karakterin o anki duygusu (`emotion`) gösterilir.
- **ID'ler** (oda, spawn, label, müzik, eşya, karakter, encounter...) tırnaksız yazılır: harf, rakam ve `_` içerebilir (örn. `battle_01`). ID'nin sayı olması gerekmez. Tırnaklı yazım (`"battle_01"`) da kabul edilir. Tırnaklı string olarak yalnızca konuşma ve menü metinleri yazılır.
- Metin içi biçimlendirme: `{b}kalın{/b}`, `{shake}titreyen{/shake}`, `{w=0.5}` (bekle), `{color=red}...{/color}`, `{var:flags.isim}`. `{var:...}` içindeki değer **pipe**'lardan geçirilebilir: `{var:money|money}` → "24 altın 5 gümüş" (menüdeki gibi, aktif dilde). Birden fazla pipe zincirlenebilir (`{var:x|a|b}`); pipe'ları motor tanımlar, şimdilik `money` var. Bilinmeyen pipe uyarıyla atlanır.

### 6.3 Komutlar (v1)

| Kategori | Komutlar |
|---|---|
| Akış | `label`, `jump`, `call` / `return`, `if / elif / else`, `menu`, `wait <sn>`, `end` |
| Değişken | `set <yol> = <ifade>`, `emotion <kar> <duygu>` |
| Diyalog | `<kar> "..."`, `show <kar> <duygu>`, `hide <kar>`, `novel:` bloğu, `bg <isim>` |
| Dünya | `teleport <oda> <spawn_id>`, `move <obje> to <x> <y>`, `face <obje> <yön>`, `camera ...`, `fade in/out`, `lock_input` / `unlock_input` |
| Parti | `join <kar>`, `leave <kar>`, `leader <kar>`, `outfit <kar> <varyasyon>`, `heal <kar\|party>` |
| Eşya/para | `give item <id> [adet]`, `take item <id> [adet]`, `give money <n> [birim]`, `take money <n> [birim]` (birim yoksa en küçük birim; `give money 25 altın` → altının değeri kadar çarpılır), `give exp <n> [kar]` (bkz. §3 EXP) |
| Ambiyans | `ambient start <label>`, `ambient stop <label>` (§2.3) |
| Kayıt | `save_point`, `save_mode anywhere\|points_only\|disabled`, `autosave` |
| Ses | `music <id>`, `sfx <id>`, `stop music [fade]` |
| Savaş | `battle <encounter_id> [music ..]:` + `on win:` / `on lose:` |
| Oyun | `game_over`, `credits`, `emit <olay>` |

### 6.4 İfadeler
Küçük bir ifade dili: `and or not == != < <= > >= + - * /`, sayılar, string, bool, değişken yolları:
- `flags.x` — global script değişkenleri
- `party.kel.hp`, `party.leader`, `party.size`
- `money`, `item.count("anahtar")`, `has_item("anahtar")`
- `room.<alan>` — çağıran objenin kalıcı durumu. Label bir objeden çağrılmadıysa (`jump`, hook, konsol) `room.*` kullanımı **hatadır**: `dosya:satır:sütun` ile raporlanır ve o script durdurulur. Oyun çökmez.
- `lang` — aktif dil
- `party.<kar>.emotion`, `party.<kar>.outfit`, `party.<kar>.in_party`
- Atanmamış değişken `nil`'dir: `false`, `0` ve `""` gibi davranır (`flags.yok == false` doğrudur). Tam sayı bölmesi tam çıkmazsa ondalık olur (`7 / 2 == 3.5`). `"a" + 1` metin birleştirir.

### 6.5 Global olay kancaları
`story/_hooks.story` içinde (opsiyonel):

```story
on game_over:
    novel:
        bg siyah
        narrator "Bu bir rüyaydı... değil mi?"   #line:hook_001
    teleport beyaz_oda spawn_center

on room_enter beyaz_oda:
    music white_space
```
Kanca yoksa motor varsayılan davranışı uygular.

### 6.6 Uygulama notları
- Pipeline: **lexer → parser → AST → (doğrulama) → tree-walking interpreter**. Bytecode şimdilik gereksiz.
- Interpreter **coroutine gibi** çalışır: `say`, `wait`, `menu`, `move`, `fade` gibi komutlarda duraklar, motor cevap verince devam eder. `teleport`, `show`, `face` beklemez.
- Çalışma anı hatası (ör. sıfıra bölme) yalnızca o scripti durdurur, konumla loglanır. Bir karede bekleme olmadan 10.000 adımı aşan script (sonsuz döngü) durdurulur.
- `move` çarpışmayı yok sayar (önce yatay, sonra dikey yürür); aynı karaktere yeni bir `move` verilirse eskisi iptal edilir. `teleport` kendiliğinden kararma yapmaz, gerekirse `fade out/in` ile sarılır.
- `deltaslop check` → tanımsız label, olmayan karakter/eşya/oda, eksik çeviri, duplicate `#line` id'leri raporlar.
- Hata mesajları dosya:satır:sütun + insanca açıklama içermeli.

---

## 7. Çeviriler (tr-tr, en-us)

- Script **ana dilde** yazılır (`game.ron`: `source_lang: "tr-tr"`).
- `deltaslop lang-extract` → `#line` etiketsiz satırlara otomatik ID ekler ve `lang/<dil>/<dosya>.ron` tablolarını günceller:

```ron
// lang/en-us/basil_house.ron
{
    "bh_001": "Hey! You finally made it!",
    "bh_002": "...Why didn't you wake up?",
}
```
- Eksik çeviri → ana dil metni gösterilir + debug modda uyarı.
- UI metinleri (menü, "Kaydet", "Eşyalar") `lang/<dil>/ui.ron` içinde.
- Dil oyun içinden değiştirilebilir; assetler (§5.1) ve metinler anında güncellenir.

---

## 8. Kayıt Sistemi

- `SavePolicy`: `Anywhere` (menüden her an), `PointsOnly` (sadece `save_point` objelerinde), `Disabled`.
- Script ile anlık değiştirilir (örn. boss öncesi `save_mode disabled`).
- Kayıt = `GlobalState` + oyun sürümü + zaman damgası + ekran görüntüsü küçüğü (opsiyonel). Format: postcard + sürüm başlığı. Debug için RON export.
- Birden çok slot (varsayılan 3) + 1 autosave.
- Konum: `directories` crate ile platforma uygun kullanıcı veri klasörü.
- **Sürüm uyumu:**
  - `flags` serbest bir map olduğu için yeni değişkenler eski kayıtları bozmaz. Eksik değişkenler varsayılan değeri alır.
  - postcard kendini tanımlayan bir format **değildir**: `GlobalState`'e alan eklemek ya da alan çıkarmak eski kayıtları okunamaz hale getirir. Bu yüzden kayıt başlığında `save_format: u32` tutulur. Şema her değiştiğinde bu sayı artırılır ve bir önceki sürümden yeni sürüme açık bir migrasyon fonksiyonu yazılır (`v1 → v2 → ...` zinciri). Tanınmayan bir sürüm oyunu çökertmez: kayıt "uyumsuz" olarak işaretlenir.

---

## 9. Savaş Sistemi (özet)

Savaş ayrı bir moddur (`Combat`) ve **ayrı dosyada tasarlanır: `docs/COMBAT.md` (taslak)**. Motorun geri kalanı savaşa yalnızca şu arayüzle bağlıdır:

- Script `battle <encounter_id> [music ..]:` ile savaşı başlatır.
- Savaş `win` veya `lose` sonucuyla biter; script `on win:` / `on lose:` bloklarıyla karşılık verir.
- `on lose` yazılmamışsa → `game_over` (o da `_hooks.story`'deki `on game_over` ile override edilebilir).
- Savaş, `GlobalState` içindeki parti statlarını (HP, MP, seviye) okur ve sonunda günceller.
- Savaş sonunda EXP, o savaşta alınan hasara göre ağırlıklı olarak düşmemiş üyelere dağıtılır (§3 EXP). Bunun için savaş, üye başına alınan toplam hasarı tutar.
- Veriler: `data/enemies/`, `data/patterns/`, `data/encounters/` (formatları COMBAT.md'de).

Bu arayüz sabit kaldığı sürece savaşın iç detayları motorun diğer kısımlarını etkilemeden değişebilir.

---

## 10. Debug ve Geliştirici Araçları
Geliştirici araçları (F1, F5, konsol) ham oyun klasöründen çalışırken açıktır; `.pak`'tan çalışırken kapalıdır, `--debug` ile açılır.
- `F1` debug overlay: FPS, aktif oda, oyuncu konumu, çarpışma kutuları, obje ID'leri.
- `F5` hot reload (oda + scriptler).
- `` ` `` veya `F12` konsol (Esc/F12 kapatır): her satır tek satırlık bir script komutudur ve ana kanalda çalışır: `jump <label>`, `set flags.x = 1`, `teleport ...`, `give item ...`, `battle ...`. Blok açan komutlar (`menu:`, `if ...:`) olmaz. Ayrıca `help`, `clear`; ↑/↓ geçmiş. Konsol açıkken oyun tuş almadan çalışmaya devam eder.
- `--start-room <oda>[/<spawn>]` / `--start-label <label>` CLI argümanları: başlık ekranı atlanır, yeni oyun o odada başlar (spawn yazılmazsa `start_spawn`, o odada yoksa ilk spawn) ve/veya label odanın `on_load`'undan sonra çalışır.
- `deltaslop check <oyun>`: script/veri parse hataları, tanımsız label, olmayan oda/spawn/karakter/savaş/düşman/desen/para birimi, tekrarlanan `#line` id, ambiyansta yasak komut → **hata** (çıkış kodu 1). Eksik görsel/ses/font, eksik çeviri, adı olmayan eşya, bilinmeyen konuşmacı/duygu → **uyarı**.

---

## 11. Yol Haritası (Kilometre Taşları)

Her adım **çalışan bir şeyle** bitmeli. Bir sonrakine geçmeden önce kabul kriterleri sağlanmalı.

| # | Hedef | Kabul kriteri |
|---|---|---|
| **M0** | Workspace iskeleti, pencere, sanal 640×480, input soyutlaması | `cargo run -p runner -- games/demo` siyah ekran + FPS açar; `cargo test` geçer |
| **M1** | Tiled oda yükleme, tile çizimi, grid hareketi (§4.2), kare bazlı çarpışma, kamera, kapılar | Demo'da 2 oda arası kapıyla gezilebiliyor; kısa basış yön değiştiriyor, basılı tutmak kesintisiz yürütüyor |
| **M2** | Sprite map + animasyon, parti takibi, lider değiştirme | 3 kişilik parti lideri takip ediyor |
| **M3** | `.story` lexer/parser/interpreter + diyalog kutusu + portre + menu | §6.1 örneği (savaş hariç) çalışıyor; parser'ın birim testleri var. Not: `set`, `give`, `emotion`, `room.*` bu aşamada bellekteki geçici bir duruma yazar; kalıcılık ve kayıt M4'te gelir |
| **M4** | GlobalState, envanter, para, oda kalıcı durumu, kayıt/yükleme + save modları | Para topla → kaydet → kapat → yükle → para duruyor |
| **M5** | Çeviri sistemi + yerelleştirilmiş assetler + `lang-extract` | Oyun içinden tr↔en geçince metin ve tabela görseli değişiyor |
| **M5.5** | Ses: `music`, `sfx`, `stop music`, oda `music` property'si | Odalar arası geçişte müzik değişiyor, efekt çalıyor |
| **M6** | `Novel` modu, hook'lar, game over | Varsayılan ve override edilmiş game over çalışıyor |
| **M7** | Savaş v1 (`docs/COMBAT.md`'deki **sabit kararlar** kadarı) | Demo'da bir düşmanla baştan sona savaş, win/lose script'e dönüyor |
| **M8** | `deltaslop pack` + `deltaslop check`, debug konsolu | `.pak` ile oyun açılıyor; `check` hatalı scriptte satır numarası veriyor |
| **M9** | COMBAT.md fikir havuzundan seçilenler | Tasarımcı kararına göre |

---

## 12. Açık Sorular (karar verilmedi)

> Savaşla ilgili açık sorular `COMBAT.md` §7'de.
- Seviye atlama formülü ve stat büyümesi `game.ron`'da veri olarak mı tanımlansın?
