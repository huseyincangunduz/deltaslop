# Backlog

Küçük, ertelenmiş işler. Kilometre taşı dışında; fırsat olunca yapılır.

- (M5 sonrası, kullanıcı bildirdi) Uzun metinler menü kutusundan taşıyor: oyun içi menünün ana listesi sabit genişlikte (`MAIN_W`, `engine/src/menu.rs`), örn. "Language: English". Kutular içeriğe göre genişlemeli; diğer listeler/mesajlar da çeviriyle uzayan metinlere karşı kontrol edilmeli.
- (M5.5) Oyuncu ayarı olarak müzik/efekt ses seviyesi (menüde Ayarlar), başlık ekranı müziği (`game.ron` `title_music`?), müzik geçişlerinde çapraz kısma (crossfade).
- (M6) `credits` komutu: tasarımda tanımsız (kayan metin mi, `credits.ron` mu, bitince başlığa dönüş mü?). Şimdilik uyarıyla atlanıyor.
- (M6) Novel sahnesi için geçişler: `bg` değişiminde çapraz geçiş, karakter giriş/çıkış animasyonu, konumu elle seçme (`show x at left`).
- (M7 sonrası) Mermi davranışları, veri alanı olarak (`data/patterns/*.ron` emitter'ına): `spin_deg` (her atışta açı döner → spiral), `turn_deg` (uçarken kavis), `accel` (hızlanan/yavaşlayan mermi), `homing` (ruhu takip). Motor bir kez öğrenir, desenler sayılarla kurulur.
- (M7 sonrası, kullanıcı fikri) Desenlerde özel nesneler: mermi dışında, kendi görseli ve hareketi olan "aktörler" (ör. desen sırasında sahneye giren ve kendisi mermi atan bir yardımcı/obje, başka bir düşmanın kısa süreliğine belirmesi). Bir emitter'ın başka bir nesneye bağlanması gerekebilir. Tasarımı konuşulacak.
- (M7 sonrası) Mermilerin arena kenarında kesilmesi (şu an ekran dışına kadar uçuyorlar); seçenek olarak `clip_to_arena`.
- (M7 sonrası) Koşullarda para birimi: `if money >= 25 altın` (şu an ifadelerde `money` en küçük birim cinsinden).
- (Kullanıcı bildirdi) Menü yerleşimi: sağ üstteki para kutusu sabit 160 px genişlikte ve `PAD / 2` ile hizalanıyor; genişlik metinden ölçülmeli, yükseklik `list_height` ile hesaplanmalı. 32 px fontta seçim imleçleri (sarı üçgen) dikeyde ortalanmıyor.
