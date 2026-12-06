# Global olay kancaları (DESIGN.md §6.5). Bir olayı dinleyen her kanca
# sırayla, ana kanalda çalışır.

on game_over:
    # Kader taşının "Taşa dokun" seçeneği: varsayılan game over ekranı.
    # Kancanın içinde `game_over` motorun kendi ekranını açar.
    if not flags.ozel_son:
        game_over
    set flags.ozel_son = false
    novel:
        bg ruya
        show ada sad
        narrator "Her şey karardı."  #line:hooks_001
        ada "Ben... bayıldım mı?"  #line:hooks_002
        # Sahne açıkken ışınlan: dünya göründüğünde zaten evdesin.
        teleport ev kapi_ici
        heal party
        show ada
        narrator "Gözlerini evde açtın. Yaraların iyileşmiş."  #line:hooks_003

on ruya_goruldu:
    # `emit ruya_goruldu` ile tetiklenir (kader taşı).
    set flags.ruya_sayisi = flags.ruya_sayisi + 1
    narrator "Bu, gördüğün {var:flags.ruya_sayisi}. rüya."  #line:hooks_004

on room_enter ev:
    # Odanın kendi on_load'ından sonra, eve her girişte.
    set flags.ev_ziyareti = flags.ev_ziyareti + 1
    if flags.ev_ziyareti == 5:
        narrator "Bu eve epey alıştın."  #line:hooks_005

on room_enter:
    # Oda belirtilmezse her odada çalışır.
    set flags.son_oda_girisi = flags.son_oda_girisi + 1
