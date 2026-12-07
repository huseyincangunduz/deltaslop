# Savaş Sistemi — Taslak

> **Durum: TASLAK.** Ana hatlar belli, detaylar tartışılıyor. Bu dosya yeni fikirlerle sık sık değişecek.
> Genel motor tasarımı için `DESIGN.md`. Savaş, motorun geri kalanına yalnızca §6'daki arayüzle bağlıdır.

**Sabit kararlar**
- Gerçek zamanlı kurşun cehennemi; saldırı ve savunma fazları dönüşümlü.
- Oyuncunun arenada **tek bir ruhu** var; o an kontrol edilen karakteri temsil eder. Saldırı fazında düşmanların ruhları da arenaya girer ve hasar yalnızca onlara verilir (M7 sonrası eklendi).
- Diğer parti üyeleri otomatik saldırır; karakterler arasında tuşla geçiş yapılır.
- **Duygu sistemi savaşı etkilemez** (duygular yalnızca anlatıya aittir, bkz. `DESIGN.md` §3).
- Sonuç ikilidir: `win` / `lose`. `lose` varsayılan olarak game over tetikler, override edilebilir.

---

## 1. Akış

```
Giriş animasyonu
 └─► [SALDIRI FAZI ~6 sn] ─► [SAVUNMA FAZI ~6-10 sn] ─► tekrar ...
                                  │
          düşman HP=0 ─► on win   │   parti tamamen düşerse ─► on lose (varsayılan: game_over)
```

## 2. Saldırı fazı
- Ekranda arena + düşman(lar) ve **tek bir "ruh"**. Oyuncu bu ruhu ok tuşlarıyla hareket ettirir. Ruhun görseli oyun başına tanımlanır (`game.ron`: `soul_sprite`); kalp zorunlu değil.
- Ruh her zaman **o an kontrol edilen karakteri** temsil eder (başta lider). Diğer üyelerin arenada ruhu yoktur.
- **Düşman ruhları**: saldırı fazı başlarken ayakta kalan her düşmanın ruhu arenanın üstüne dizilir ve düşmanın verisindeki davranışla hareket eder: `Flee` (oyuncu yaklaşınca kaçar, duvara sıkışınca yana kayar), `Wander` (rastgele dolaşır), `Chase` (üstüne gelir, dokunursa mermi gibi hasar verir). Düşmanın üstteki görseli vurulmaz.
- **Z**: kontrol edilen karakter kendi atış desenini ruhun konumundan, **ruhun son hareket ettiği yöne** ateşler (başta yukarı; her karakterin deseni farklı: düz, yayılan, yavaş-güçlü...). Bu atışlar arena duvarında biter.
- Diğer üyeler **otomatik** saldırır: atışları parti panelindeki yerlerinden çıkıp düşman ruhlarına doğru gider, daha düşük hasar verir.
- **Karakter değiştirme**: `A`/`S` (önceki/sonraki) veya `Shift + ok`. Ruh aynı yerde kalır, sadece temsil ettiği karakter değişir. Kimin kontrol edildiği; ruhun karaktere özel renk tonu (`soul_tint`, karakter verisinde) ve parti panelinde vurgulanan üye ile gösterilir. Kısa bir bekleme süresi (cooldown) ile spam engellenir.
- Faz sonunda sayaç dolar → savunma fazı.

## 3. Savunma fazı
- Düşman mermi desenleri (`data/patterns/*.ron`) oynatılır; oyuncu **aynı tek ruhla** kaçar. Savunma fazında da karakter değiştirilebilir.
- Hasar **kontrol edilen karaktere** gider → hangi karakterle savunacağın stratejik bir seçim (yüksek HP'li "tank"a geçmek gibi).

## 4. Fikir havuzu (henüz karar verilmedi)
- **Sıyırma (graze) → Gerilim barı:** Mermiye çok yakın geçmek bar doldurur; bar ile özel yetenek/iyileştirme (Deltarune TP benzeri, ama saldırı fazında harcanır).
- **Combo:** Değiştirme anında yeni karakterin ilk atışı ekstra güçlü ("tag-in" bonusu) → değiştirmeyi ödüllendirir.
- **Düşük HP'de otomatik geri çekilme:** HP'si 0 olan üye "düşer", ruhu seçilemez; eşya ile kaldırılabilir.
- **Konuşma/ACT benzeri:** Saldırı fazında `X` ile düşmana etkileşim — barışçıl çözüm için ileride.

## 5. Veri

> v1'de uygulanan biçim (M7). Kod: `crates/data/src/battle.rs`. Tüm alanlar isteğe bağlıdır.

```ron
// data/enemies/haydut.ron  (id = dosya adı)
(
    name_key: "enemy_haydut",               // yoksa enemy_<id>
    hp: 60, attack: 4, defense: 1, exp: 15, money: 20,
    sprite: "haydut",                       // assets/battle/haydut.png; yoksa id
    patterns: ["yayilan_bicak", "yaprak_yagmuru"],   // savunma fazlarında sırayla
    // saldırı fazındaki ruhu. behavior: Flee | Wander | Chase. color yoksa kırmızı.
    soul: (behavior: Flee, speed: 70, radius: 7, color: (200, 120, 230),
          flee_range: 90, wander_time: 2.0),
)

// data/patterns/yayilan_bicak.ron
(
    duration: 6.0,                          // savunma fazının süresi
    emitters: [
        // at: Enemy | Top | Bottom | Left | Right (kenarlarda rastgele nokta)
        // aim: AtPlayer | Inward (kenardan içeri) | Angle(derece; 0 = sağ, 90 = aşağı)
        // every: 0 → tek atış. bullet: assets/battle/bullets/<ad>.png (sağa bakar, uçtuğu yöne döner)
        (at: Enemy, start: 0.0, every: 0.4, count: 5, spread_deg: 60,
         speed: 140, bullet: "bicak", aim: AtPlayer, radius: 4),
    ],
)

// data/encounters/haydutlar.ron
(
    enemies: ["haydut", "haydut"],
    background: "orman",                    // assets/battle/bg/orman.png; yoksa siyah
    music: "savas",                         // script'teki `music` bunu ezer
    attack_time: 6.0,                       // saldırı fazı süresi
)

// data/characters/ada.ron içinde savaş alanları
(
    attack: 6, defense: 1,
    soul_tint: (220, 90, 90),               // kontrol edilirken ruhun rengi; yoksa beyaz
    shot: (every: 0.18, count: 1, spread_deg: 0, speed: 380, power: 1.0),
    auto_shot: (every: 0.9, power: 0.5, speed: 300),   // başkası kontrol edilirken
)

// game.ron — oyun geneli savaş ayarları (varsayılanlar)
battle: (soul_speed: 150, soul_radius: 4, invulnerable: 1.0, switch_cooldown: 0.3, intro: 1.2,
        graze_range: 12, hit_sfx: "hasar", graze_sfx: "siyirma",
        foe_hit_sfx: "vurus", foe_down_sfx: "dusman_dustu", win_sfx: "zafer", lose_sfx: "kayip"),   // ses id'leri boşsa ses yok
```
- `encounters/<id>.ron` yoksa ama `enemies/<id>.ron` varsa, `battle <id>` o tek düşmanla savaşır.
- Hasar: `max(1, saldırı − savunma)`. Kontrol edilen üyenin atışı `attack × shot.power`; diğer üyeler `auto_shot` ile (varsayılan 0,9 sn'de bir `attack × 0,5`) düşman ruhlarına sırayla otomatik ateş eder.
- `game.ron`: `battle_party_max` (varsayılan 4, motor üst sınırı 20), `exp_damage_weight` (0,5), `soul_sprite` (`assets/battle/` içinde; yoksa yerleşik elmas).
- Saldırı fazında ruhun yanında küçük bir ok ateş yönünü gösterir. Hasar alınca `hit_sfx`, mermi vurmadan `graze_range` kadar yakından geçince `graze_sfx` çalar; düşman ruhuna isabette `foe_hit_sfx`, düşman düşünce `foe_down_sfx`, kazanınca `win_sfx`, parti tamamen düşünce `lose_sfx` (sıyırma şimdilik yalnızca ses; fikir havuzundaki gerilim barı yok).
- Tuşlar: oklar hareket, `Z` ateş (basılı tut), `A`/`S` veya `Shift + sol/sağ` karakter değiştir.

## 6. Sonuç
- `battle` komutu iki sonuç üretir: `win` / `lose`.
- `on lose` yazılmamışsa → `game_over` (o da `_hooks.story`'deki `on game_over` ile override edilebilir).
- Kazanınca düşmanların EXP'si, savaş boyunca alınan hasara göre ağırlıklı olarak düşmemiş (HP ≥ 1) üyelere dağıtılır. Formül `DESIGN.md` §3 "Deneyim puanı"nda. Savaş bunun için üye başına alınan toplam hasarı tutar.

---

## 7. Açık sorular
- ~~Savaşta en fazla kaç kişi aktif olabilir?~~ → `battle_party_max`, varsayılan 4, en fazla 20 (M7).
- ~~Faz süreleri sabit mi, düşmana göre mi değişir?~~ → savunma: desenin `duration`'ı; saldırı: encounter'ın `attack_time`'ı (M7).
- ~~`soul_tint` kalsın mı?~~ → kaldı, panel vurgusuyla birlikte (M7).
- ~~HP'si 0 olan üye~~ → düşer, ruh sıradakine geçer; herkes düşerse `lose`. Kaldırma (eşya) henüz yok (M7).
- Rastgele karşılaşma olacak mı, yoksa sadece haritada görünen düşmanlar mı? (Öneri: sadece görünen düşmanlar, `on_touch`)
- §4'teki fikirlerden hangileri v1'e girer?
