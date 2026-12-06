# Savaş Sistemi — Taslak

> **Durum: TASLAK.** Ana hatlar belli, detaylar tartışılıyor. Bu dosya yeni fikirlerle sık sık değişecek.
> Genel motor tasarımı için `DESIGN.md`. Savaş, motorun geri kalanına yalnızca §6'daki arayüzle bağlıdır.

**Sabit kararlar**
- Gerçek zamanlı kurşun cehennemi; saldırı ve savunma fazları dönüşümlü.
- Arenada **tek bir ruh** var; o an kontrol edilen karakteri temsil eder.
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
- **Z**: kontrol edilen karakter kendi atış desenini ruhun konumundan ateşler (her karakterin farklı: düz, yayılan, yavaş-güçlü...).
- Diğer üyeler **otomatik** saldırır: atışları arenanın kenarındaki sabit konumlarından (parti paneli/portre alanı) çıkar, daha düşük hasar verir.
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

```ron
// data/enemies/haydut.ron
(
    id: "haydut",
    name_key: "enemy_haydut",
    hp: 120, attack: 8, defense: 2, exp: 20, money: 50,
    sprite: "haydut-battle",
    patterns: ["yayilan_bicak", "yagmur"],   // savunma fazlarında sırayla/rastgele
)

// data/patterns/yayilan_bicak.ron
(
    duration: 6.0,
    emitters: [
        (at: Enemy, start: 0.0, every: 0.4, count: 5, spread_deg: 60,
         speed: 140, bullet: "bicak", aim: AtPlayer),
    ],
)
```
Encounter tanımı (birden çok düşman, arka plan, müzik) `data/encounters/*.ron`.

## 6. Sonuç
- `battle` komutu iki sonuç üretir: `win` / `lose`.
- `on lose` yazılmamışsa → `game_over` (o da `_hooks.story`'deki `on game_over` ile override edilebilir).
- Kazanınca düşmanların EXP'si, savaş boyunca alınan hasara göre ağırlıklı olarak düşmemiş (HP ≥ 1) üyelere dağıtılır. Formül `DESIGN.md` §3 "Deneyim puanı"nda. Savaş bunun için üye başına alınan toplam hasarı tutar.

---

## 7. Açık sorular
- Savaşta en fazla kaç kişi aktif olabilir? (Öneri: 4)
- Faz süreleri sabit mi, düşmana göre mi değişir?
- Ruhun karaktere özel renk tonu (`soul_tint`) kalsın mı, sadece parti paneli vurgusu yeterli mi?
- Rastgele karşılaşma olacak mı, yoksa sadece haritada görünen düşmanlar mı? (Öneri: sadece görünen düşmanlar, `on_touch`)
- §4'teki fikirlerden hangileri v1'e girer?
