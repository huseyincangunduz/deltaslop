# deltaslop

> **Bu proje artık aktif olarak geliştirilmiyor.** Kod MIT lisanslıdır; fork'layıp dilediğiniz gibi kullanabilirsiniz.

Omori/Undertale tarzı 2D JRPG'ler ve görsel roman tarzı oyunlar için Rust ile yazılmış, veri ve script odaklı bir oyun motoru. Oyuna özel her şey (odalar, diyaloglar, karakterler, savaşlar, çeviriler, görseller, sesler) `games/<oyun>/` altındaki dosyalardır. Yeni bir oyun yapmak için motor koduna dokunmak gerekmez.

Tam tasarım: [docs/DESIGN.md](docs/DESIGN.md) · Savaş: [docs/COMBAT.md](docs/COMBAT.md) · Kararlar: [docs/DECISIONS.md](docs/DECISIONS.md)

## Gereksinimler

- [Rust](https://rustup.rs) (stable)
- Linux'ta ses için ALSA geliştirme paketi:
  - Fedora: `sudo dnf install alsa-lib-devel`
  - Debian/Ubuntu: `sudo apt install libasound2-dev`

## Çalıştırma

```sh
cargo run -p runner -- games/demo
```

Bu komut demo oyunu ham dosyalarından açar (geliştirme modu). Geliştirme modunda dosyaları düzenleyip `F5` ile yeniden yükleyebilirsin.

Seçenekler:

| Seçenek | Ne yapar |
|---|---|
| `--start-room <oda>[/<spawn>]` | Başlık ekranını atlar, yeni oyunu bu odada başlatır. Spawn yazılmazsa `start_spawn`, o odada yoksa odanın ilk spawn'ı kullanılır. |
| `--start-label <label>` | Başlık ekranını atlar, oda yüklendikten sonra bu label'ı çalıştırır. |
| `--debug` | Paketten çalışırken de geliştirici araçlarını açar. |

Örnek: `cargo run -p runner -- games/demo --start-room bahce --start-label sandik`

### Tuşlar

| Tuş | Oyunda |
|---|---|
| Yön tuşları | Yürü / menüde gezin |
| Shift | Koş |
| Z / Enter | Etkileşim, onay |
| X / Backspace | İptal, geri |
| C / Esc | Menü |
| A / S | Savaşta önceki / sonraki parti üyesi |

Geliştirici araçları (yalnızca ham klasörden çalışırken ya da `--debug` ile):

| Tuş | |
|---|---|
| F1 | Debug bilgisi: FPS, oda, konum, çarpışma kutuları |
| F5 | Odayı, scriptleri ve görselleri yeniden yükle |
| `` ` `` veya F12 | Konsol |

Konsola yazılan her satır tek satırlık bir script komutudur ve oyundaki gibi çalışır: `set flags.x = 1`, `give item elma 2`, `give money 25 altın`, `teleport ev kapi_ici`, `jump <label>`, `battle haydut`. `help` kısa bir liste gösterir, ↑/↓ önceki komutları getirir, Esc ya da F12 konsolu kapatır.

## Oyun klasörü

```
games/demo/
├─ game.ron          # başlık, başlangıç odası, parti, font, para birimleri, savaş ayarları
├─ rooms/*.tmj       # Tiled haritaları (JSON), tileset'ler .tsj veya gömülü
├─ story/*.story     # diyalog ve olay scriptleri
├─ data/
│  ├─ characters/    # karakter statları, sprite, savaş atışı
│  ├─ enemies/       # düşmanlar
│  ├─ patterns/      # mermi desenleri
│  └─ encounters/    # savaşlar (düşman grubu, arka plan, müzik)
├─ lang/<dil>/*.ron  # çeviriler ve arayüz metinleri
└─ assets/           # sprites, portraits, fullbody, backgrounds, battle, tilesets, audio, fonts
```

Her alanın ayrıntısı DESIGN.md'de. `games/demo` her özelliğin çalışan bir örneğini içerir.

## Geliştirici araçları (`deltaslop` CLI)

```sh
cargo run -p tools -- check games/demo          # hataları bul
cargo run -p tools -- pack games/demo           # build/game.pak üret
cargo run -p tools -- lang-extract games/demo   # #line id'leri ve çeviri tablolarını güncelle
```

- **`check`** oyunu açmadan hataları `dosya:satır:sütun` ile listeler.
  - **Hata** sayılanlar oyunu bozan şeylerdir: script/veri parse hataları; tanımsız label; olmayan oda, spawn, karakter, savaş veya para birimi; tekrarlanan `#line` id; ambiyans scriptinde oyuncuyu bekleten komut. Hata varsa çıkış kodu 1 olur.
  - **Uyarı** sayılanları motor yedek değerle atlatır: eksik görsel/ses/font, çevrilmemiş satır, adı olmayan eşya.
- **`pack`** önce `check` çalıştırır, hata varsa paket yapmaz. Hata yoksa motorun okuduğu bütün dosyaları (veri, script, görsel, ses, font) tek bir `build/game.pak` dosyasına koyar. Başka bir yere yazmak için `-o <dosya>` kullan.
- **`lang-extract`** scriptlerdeki her satıra `#line:<id>` ekler ve `lang/<dil>/` tablolarını oluşturur ya da günceller.

## Paketleme ve dağıtım

1. Hataları temizle:
   ```sh
   cargo run -p tools -- check games/oyunum
   ```
2. Oyunu paketle:
   ```sh
   cargo run -p tools -- pack games/oyunum
   ```
   Çıktı: `games/oyunum/build/game.pak`
3. Motoru release modunda derle:
   ```sh
   cargo build --release -p runner
   ```
   Çıktı: `target/release/runner` (Windows'ta `runner.exe`)
4. İkisini aynı klasöre koy:
   ```
   OyunAdi/
   ├─ runner              # istersen yeniden adlandır, ör. OyunAdi / OyunAdi.exe
   ├─ game.pak
   └─ LICENSE-font.txt    # kullandığın fontun lisansı (pakete girmez, elle ekle)
   ```
   `runner` argümansız açılınca yanındaki `game.pak`'ı yükler, yani çift tıklamak yeter. Elle açmak için şunlardan birini kullan:
   - `runner game.pak`
   - `runner OyunAdi/` (içinde `game.pak` olan klasör)

Paketten çalışan oyunda F1, F5 ve konsol kapalıdır. Test için `--debug` ile açabilirsin.

Notlar:
- Exe her platform için o platformda derlenmeli: Linux için Linux'ta, Windows için Windows'ta. `game.pak` ise her platformda aynıdır.
- Linux'ta oyuncunun sisteminde ALSA kütüphanesi (`libasound.so.2`) gerekir; çoğu masaüstü dağıtımda zaten yüklüdür.
- Kayıtlar ve ayarlar oyun klasörüne değil, kullanıcı veri klasörüne yazılır. Klasör adı `game.ron`'daki `id`'dir:
  - Linux: `~/.local/share/deltaslop/<id>/`
  - Windows: `%APPDATA%\deltaslop\<id>\`
  - macOS: `~/Library/Application Support/deltaslop/<id>/`
- Yeni bir sürüm yayınlarken `game.ron`'daki `version`'ı artır; değer kayıt dosyalarına yazılır.

## Geliştirme

```sh
cargo test --workspace
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
```

Crate'ler:
- `crates/story`: `.story` dilinin lexer'ı, parser'ı ve yorumlayıcısı
- `crates/data`: veri tipleri ve dosya kaynağı (`vfs`, `.pak`)
- `crates/engine`: macroquad ile pencere, çizim, ses, oyun döngüsü
- `crates/tools`: `deltaslop` CLI
- `runner`: oyunu açan program

`story` ve `data` pencere açmadan test edilebilir; macroquad'a bağımlı değiller.

## Lisans

[MIT](LICENSE). İstisna: demodaki Noto Sans Mono fontu SIL Open Font License 1.1 ile lisanslıdır ([lisans metni](games/demo/assets/fonts/NotoSansMono-OFL.txt)).
