# Evin içi.

label ev_giris:
    # on_load: odaya her girişte çalışır; sahne yalnızca ilk seferde.
    if flags.eve_girildi:
        end
    set flags.eve_girildi = true
    lock_input
    move ada up 2
    face ada left
    show ada
    ada "Burası hep böyle {color=#88ccff}serin{/color} miydi?"
    face ada up
    unlock_input
    # İlk girişte otomatik kayıt (başlıktaki "Devam Et" en yeni kaydı açar).
    autosave

label kanepe:
    # DESIGN.md §6.1'deki örnek: objenin kalıcı durumu (room.*).
    if room.picked:
        narrator "Burada başka bir şey yok."
    else:
        give money 250
        narrator "Kanepenin altında 250 altın buldun!"
        set room.picked = true

label masa:
    if has_item("elma"):
        narrator "Masada başka elma kalmadı."
    else:
        give item elma
        narrator "Masadan bir elma aldın."

label anahtar:
    give item anahtar
    set flags.anahtar_alindi = true
    show ada happy
    ada "Eski bir anahtar! Bahçedeki çiti bu açar herhalde."

label yatak:
    menu:
        "Biraz uyu":
            fade out 1.0
            call horlama
            wait 1
            teleport bahce baslangic
            fade in 1.0
            narrator "Bahçede uyandın. Garip bir rüyaydı."
        "Vazgeç":
            end

label horlama:
    narrator "Zzz..."
    return
