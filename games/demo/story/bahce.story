# Bahçe. Bu demo, M3'te çalışan her komutu en az bir kez kullanır.
# Tiled'daki objeler bu label'ları on_interact / on_enter / on_touch /
# on_load / ambient property'leriyle çağırır.

label bahce_yuklendi:
    # Oda her yüklendiğinde çalışır (odanın on_load property'si).
    # Açılış sahnesi yalnızca ilk seferde oynar.
    if flags.acilis_goruldu:
        end
    set flags.acilis_goruldu = true
    fade out 0
    wait 0.5
    fade in 1.5
    narrator "Güneşli bir sabah. Bahçede kuşlar ötüyor."
    show ada happy
    ada "Eve girmeden önce Deniz'e bir uğrayalım."

label deniz_konus:
    show deniz
    show ada
    if not flags.deniz_ile_konustu:
        set flags.deniz_ile_konustu = true
        emotion deniz happy
        show deniz
        deniz "{b}Nihayet!{/b} Sabahtan beri sizi bekliyorum.{w=0.4} Bir şey göstereceğim."
        move deniz up 1
        face deniz right
        deniz "Evin içinde eski bir {color=yellow}anahtar{/color} olmalı. Bahçedeki çiti o açıyor."
        move deniz to 14 6
        face deniz left
    menu:
        "Nasılsın?":
            call deniz_halini_anlat
        "Partiyi düzenleyelim":
            jump parti_duzeni
        "Kayıt kuralları":
            call kayit_kurallari
        "Para ne durumda?":
            if money >= 250:
                deniz "{var:money} altının var. Zengin oldun!"
            elif money > 0:
                deniz "Sadece {var:money} altın mı? Kanepenin altına bir bak."
            else:
                deniz "Cebin boş görünüyor. Evdeki kanepenin altına baktın mı?"
        "Sana borcum vardı":
            if money >= 50:
                take money 50
                deniz "50 altın, tamam. Kalan: {var:money}."
            else:
                deniz "Önemli değil, sonra ödersin."
        "Görüşürüz":
            emotion deniz neutral
            show deniz
            deniz "Görüşürüz!"
            hide deniz
            end
    deniz "Başka bir şey olursa buradayım."

label kayit_kurallari:
    # save_mode: menüden kayıt serbest / yalnızca kayıt noktalarında / kapalı.
    deniz "Kayıt kurallarını ben belirliyorum. Bugün nasıl olsun?"
    menu:
        "Her yerde kaydedilebilsin":
            save_mode anywhere
            deniz "Tamam, menüden istediğin an kaydedebilirsin."
        "Yalnızca kayıt noktalarında":
            save_mode points_only
            deniz "Kayıt için parlayan yıldızları bul."
        "Hiç kaydedilmesin":
            save_mode disabled
            deniz "Artık hiçbir yerde kaydedemezsin. Cesursun!"
    return

label deniz_halini_anlat:
    if party.deniz.emotion == "happy":
        deniz "Harikayım! {shake}Heyecandan titriyorum!{/shake}"
    else:
        emotion deniz sad
        show deniz
        deniz "Eh işte... Biraz yorgunum."
    return

label parti_duzeni:
    menu:
        "Cem biraz dinlensin":
            if party.cem.in_party:
                leave cem
                narrator "Cem gruptan ayrıldı."
            else:
                narrator "Cem zaten grupta değil."
        "Cem geri gelsin":
            if party.cem.in_party:
                narrator "Cem zaten grupta."
            else:
                join cem
                narrator "Cem gruba katıldı."
        "Bora öne geçsin":
            leader bora
            narrator "Artık Bora önde."
        "Ada önde olsun":
            leader ada
        "Ada pijamasını giysin":
            outfit ada pajama
            narrator "Ada pijamasını giydi. Neden olmasın?"
        "Ada normal kıyafetine dönsün":
            outfit ada default

label cinar_volta:
    # Ambiyans kanalı: oyuncuyu bekletmez, diğer scriptlerle paralel çalışır.
    move cinar to 21 6
    face cinar down
    wait 1.5
    move cinar to 17 6
    face cinar down
    wait 1.5
    jump cinar_volta

label cinar_konus:
    ambient stop cinar_volta
    show cinar
    cinar "Sabah yürüyüşü yapıyorum. Günde yüz tur!"
    if has_item("elma"):
        cinar "Elma mı o? Bir tane alabilir miyim?"
        menu:
            "Al, senin olsun":
                take item elma
                emotion cinar happy
                show cinar
                cinar "Teşekkürler!"
            "Kusura bakma":
                emotion cinar angry
                show cinar
                cinar "Hıh."
    ambient start cinar_volta

label tabela:
    sign "{color=yellow}Uyarı:{/color} Gölde yüzmek yasaktır.\n- Bahçe Yönetimi"

label gol_kenari:
    # Tetik alanı (on_enter): üstüne basınca çalışır.
    if flags.gol_goruldu:
        end
    set flags.gol_goruldu = true
    sfx su_sicramasi
    emotion bora happy
    show bora
    bora "Gölde bir balık zıpladı!{w=0.6} Gördün mü?"

label cit_kilitli:
    # on_touch: çite çarpınca. Anahtar alınınca çit kaybolur (Tiled: condition).
    show ada
    ada "Çit kilitli. Bir anahtar lazım."

label sandik:
    if room.picked:
        narrator "Sandık boş."
    else:
        set room.picked = true
        give item elma 3
        narrator "Sandıktan {var:item.count(\"elma\")} elma çıktı!"
        # EXP düşmemiş üyelere eşit bölünür (kalan parti sırasına göre dağılır).
        give exp 10
        narrator "Parti 10 EXP kazandı. Ada'nın EXP'si: {var:party.ada.exp}."

label kayit_noktasi:
    # save_point objesi kendi script'iyle: önce iyileştir, sonra kayıt menüsü.
    if party.ada.hp < party.ada.max_hp:
        narrator "Işık yaralarını sarıyor."
    heal party
    narrator "Parlayan ışığa dokundun. İçin rahatladı."
    save_point
    narrator "Yoluna devam et."

label gelecek:
    # Sonraki kilometre taşlarının komutları: parse edilir, şimdilik
    # uyarıyla atlanır (konsola bakın).
    sign "Bu tabela henüz gelmemiş komutları dener. Uyarılar konsolda."
    music gizem
    stop music 1.0
    camera shake
    emit tabela_okundu
    novel:
        bg orman
        narrator "Bu satır M6'da görünecek."
    battle haydutlar music savas:
        on win:
            narrator "Kazandın."
        on lose:
            game_over
    credits
    sign "Hepsi bu kadar."
