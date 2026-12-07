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
    ada "Burası hep böyle {color=#88ccff}serin{/color} miydi?"  #line:ev_001
    face ada up
    unlock_input
    # İlk girişte otomatik kayıt (başlıktaki "Devam Et" en yeni kaydı açar).
    autosave

label kanepe:
    # DESIGN.md §6.1'deki örnek: objenin kalıcı durumu (room.*).
    if room.picked:
        narrator "Burada başka bir şey yok."  #line:ev_002
    else:
        # Birim yazılırsa motor çevirir (game.ron: currency). Birimsiz
        # `give money 250` en küçük birim demektir.
        give money 25 altın
        narrator "Kanepenin altında 25 altın buldun!"  #line:ev_003
        set room.picked = true

label masa:
    if has_item("elma"):
        narrator "Masada başka elma kalmadı."  #line:ev_004
    else:
        give item elma
        narrator "Masadan bir elma aldın."  #line:ev_005

label anahtar:
    give item anahtar
    set flags.anahtar_alindi = true
    # music: odanın müziğinin yerine geçer; odadan çıkınca bahçenin müziği gelir.
    music gizem
    show ada happy
    ada "Eski bir anahtar! Bahçedeki çiti bu açar herhalde."  #line:ev_006

label yatak:
    menu:
        "Biraz uyu":  #line:ev_007
            # stop music <sn>: müziği sn saniyede kısarak durdurur. Bahçeye
            # uyanınca odanın music property'si müziği yeniden başlatır.
            stop music 1.0
            fade out 1.0
            call horlama
            wait 1
            teleport bahce baslangic
            fade in 1.0
            narrator "Bahçede uyandın. Garip bir rüyaydı."  #line:ev_008
        "Vazgeç":  #line:ev_009
            end

label horlama:
    narrator "Zzz..."  #line:ev_010
    return
