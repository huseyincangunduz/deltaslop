# Backlog

Küçük, ertelenmiş işler. Kilometre taşı dışında; fırsat olunca yapılır.

- (M5 sonrası, kullanıcı bildirdi) Uzun metinler menü kutusundan taşıyor: oyun içi menünün ana listesi sabit genişlikte (`MAIN_W`, `engine/src/menu.rs`), örn. "Language: English". Kutular içeriğe göre genişlemeli; diğer listeler/mesajlar da çeviriyle uzayan metinlere karşı kontrol edilmeli.
- (M5.5) Oyuncu ayarı olarak müzik/efekt ses seviyesi (menüde Ayarlar), başlık ekranı müziği (`game.ron` `title_music`?), müzik geçişlerinde çapraz kısma (crossfade).
- (M6) `credits` komutu: tasarımda tanımsız (kayan metin mi, `credits.ron` mu, bitince başlığa dönüş mü?). Şimdilik uyarıyla atlanıyor.
- (M6) Novel sahnesi için geçişler: `bg` değişiminde çapraz geçiş, karakter giriş/çıkış animasyonu, konumu elle seçme (`show x at left`).
