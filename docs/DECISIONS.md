# Kararlar

Tasarımı netleştiren küçük kararlar. Her satır: tarih — karar — kısa gerekçe.

- 2026-12-06 — CLI binary adı `deltaslop` (`deltaslop pack/check/lang-extract`). Kök klasör adı `deltaslop/`.
- 2026-12-06 — Takım lideri = `party[0]`; ayrı `leader` alanı yok, `leader()` metodu döndürür. Tek doğruluk kaynağı.
- 2026-12-06 — Yeni obje türü `kind: spawn`: oyunda görünmez, `teleport` ve kapılar partiyi buradan doğurur; `facing` property'si var.
- 2026-12-06 — `data/encounters/` klasörü proje yapısına eklendi (COMBAT.md'de zaten kullanılıyordu).
- 2026-12-06 — EXP: yalnızca HP ≥ 1 üyelere; savaş EXP'si alınan hasara göre ağırlıklı (`exp_damage_weight`, varsayılan 0.5), `give exp` eşit.
- 2026-12-06 — Script ID'leri tırnaksız (`music battle_01`), tırnaklı yazım da kabul edilir.
- 2026-12-06 — İki script kanalı: ana (tek script + FIFO kuyruk, input kilitler) ve ambiyans (paralel, bekleten komutlar yasak).
- 2026-12-06 — M3'te durum değiştiren komutlar bellekteki geçici duruma yazar; kalıcılık M4'te.
- 2026-12-06 — Tiled tileset'leri gömülü veya `.tsj` olmalı; `.tsx` (XML) desteklenmez.
- 2026-12-06 — Kayıt başlığında `save_format: u32` + sürümler arası migrasyon zinciri (postcard şema değişikliğine dayanıksız).
- 2026-12-06 — `show`: `novel:` içinde varsayılan fullbody, dışında portre; `fullbody`/`portrait` ile açıkça seçilebilir.
- 2026-12-06 — Obje bağlamı olmadan `room.*` kullanımı hata: konumla raporlanır, script durur, oyun çökmez.
- 2026-12-06 — `game.ron` yoksa varsayılanlar + uyarı; varsa ama bozuksa `dosya:satır:sütun` ile hata (yazarın ayarlarını sessizce yok saymamak için).
- 2026-12-06 — Varsayılan tuşlar: oklar, Z/Enter onay, X/Backspace iptal, C/Esc menü, Shift koşu, F1 debug, F5 reload. `KeyBindings` ile değiştirilebilir.
- 2026-12-06 — Pencere 1280×960 (2×) açılır, yeniden boyutlandırılabilir; ekran en büyük tam sayı ölçekle ortalanır, küçük pencerede ölçek 1 kalır (kırpılır).
- 2026-12-06 — Kullanıcı mesajları "Türkçe / English" şeklinde iki dilli.
