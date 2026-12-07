# CLAUDE.md

Bu repo, Omori/Undertale tarzı 2D JRPG'ler için Rust ile yazılan veri ve script odaklı bir oyun motorudur.
**Tam tasarım: `docs/DESIGN.md`.** Bir işe başlamadan önce oradaki ilgili bölümü oku.
Savaş sistemi ayrıca `docs/COMBAT.md`'de ve **taslak** halindedir: M7'ye kadar savaş kodu yazma; M7'de yalnızca "Sabit kararlar" kısmını uygula, fikir havuzundaki maddeler için önce sor.

## Çalışma şekli
- Yol haritası `docs/DESIGN.md` §11'dedir. **Her seferinde tek bir kilometre taşı (M0, M1, ...) üzerinde çalış.** Kabul kriteri sağlanmadan sonrakine geçme.
- Her kilometre taşının sonunda: ne yapıldığını, nasıl test edileceğini ve tasarımdan sapmaları kısaca yaz.
- Tasarımda belirsiz veya çelişkili bir şey varsa tahmin etme, sor. Küçük kararları kendin ver ve `docs/DECISIONS.md`'ye bir satır ekle.

## Kurallar
- Rust stable, edition 2021. `cargo fmt` ve `cargo clippy -- -D warnings` temiz olmalı.
- `crates/story` ve `crates/data` **macroquad'a bağımlı olamaz**; pencere açmadan test edilebilmeli.
- Motor, oyuna özel hiçbir şeyi koda gömmez. Oyuna özel her şey `games/<oyun>/` altındaki veridir. Yeni bir özellik "motor koduna dokunmadan" kullanılabilir olmalı.
- Eksik asset / çeviri / label oyunu **çökertmez**: yedek değer kullan ve uyarı logla.
- Kullanıcıya dönük hata mesajları (script, veri) `dosya:satır:sütun` içerir ve Türkçe/İngilizce sade dille açıklar.
- `unwrap()` yalnızca testlerde. Kütüphane kodunda `thiserror`, binary'lerde `anyhow`.
- Kod tanımlayıcıları ve yorumlar İngilizce; oyun içi örnek içerik Türkçe olabilir.
- Her yeni script komutu için: parser testi + interpreter testi + `games/demo` içinde bir kullanım örneği.

## Komutlar
- Çalıştır: `cargo run -p runner -- games/demo` (paketten: `... -- games/demo/build/game.pak`; doğrudan bir odada: `--start-room ev --start-label <label>`)
- Linux bağımlılığı (ses): ALSA geliştirme paketi (Fedora `alsa-lib-devel`, Debian/Ubuntu `libasound2-dev`)
- Test: `cargo test --workspace`
- Çeviri id'leri/tabloları: `cargo run -p tools -- lang-extract games/demo`
- Paketle/kontrol: `cargo run -p tools -- check games/demo`, `... -- pack games/demo`

## Öğrenme notu
Repo sahibi Rust öğreniyor. Rust'a özgü, alışılmadık bir kalıp (lifetime, trait object, `Rc<RefCell<>>`, makro vb.) kullandığında kodun yanına bunun neden seçildiğini anlatan kısa bir yorum ekle.
