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
    narrator "Güneşli bir sabah. Bahçede kuşlar ötüyor."  #line:bahce_001
    show ada happy
    ada "Eve girmeden önce Deniz'e bir uğrayalım."  #line:bahce_002

label deniz_konus:
    show deniz
    show ada
    if not flags.deniz_ile_konustu:
        set flags.deniz_ile_konustu = true
        emotion deniz happy
        show deniz
        deniz "{b}Nihayet!{/b} Sabahtan beri sizi bekliyorum.{w=0.4} Bir şey göstereceğim."  #line:bahce_003
        move deniz up 1
        face deniz right
        deniz "Evin içinde eski bir {color=yellow}anahtar{/color} olmalı. Bahçedeki çiti o açıyor."  #line:bahce_004
        move deniz to 14 6
        face deniz left
    menu:
        "Nasılsın?":  #line:bahce_005
            call deniz_halini_anlat
        "Partiyi düzenleyelim":  #line:bahce_006
            jump parti_duzeni
        "Kayıt kuralları":  #line:bahce_007
            call kayit_kurallari
        "Para ne durumda?":  #line:bahce_008
            # `money` en küçük birim cinsinden bir sayıdır (burada 250 = 25 altın).
            # `|money` pipe'ı onu menüdeki gibi yazar: "24 altın 5 gümüş".
            if money >= 250:
                deniz "{var:money|money} paran var. Zengin oldun!"  #line:bahce_009
            elif money > 0:
                deniz "Sadece {var:money|money} mı? Kanepenin altına bir bak."  #line:bahce_010
            else:
                deniz "Cebin boş görünüyor. Evdeki kanepenin altına baktın mı?"  #line:bahce_011
        "Sana borcum vardı":  #line:bahce_012
            if money >= 50:
                take money 5 altın
                deniz "5 altın, tamam. Kalan: {var:money|money}."  #line:bahce_013
            else:
                deniz "Önemli değil, sonra ödersin."  #line:bahce_014
        "Görüşürüz":  #line:bahce_015
            emotion deniz neutral
            show deniz
            deniz "Görüşürüz!"  #line:bahce_016
            hide deniz
            end
    deniz "Başka bir şey olursa buradayım."  #line:bahce_017

label kayit_kurallari:
    # save_mode: menüden kayıt serbest / yalnızca kayıt noktalarında / kapalı.
    deniz "Kayıt kurallarını ben belirliyorum. Bugün nasıl olsun?"  #line:bahce_018
    menu:
        "Her yerde kaydedilebilsin":  #line:bahce_019
            save_mode anywhere
            deniz "Tamam, menüden istediğin an kaydedebilirsin."  #line:bahce_020
        "Yalnızca kayıt noktalarında":  #line:bahce_021
            save_mode points_only
            deniz "Kayıt için parlayan yıldızları bul."  #line:bahce_022
        "Hiç kaydedilmesin":  #line:bahce_023
            save_mode disabled
            deniz "Artık hiçbir yerde kaydedemezsin. Cesursun!"  #line:bahce_024
    return

label deniz_halini_anlat:
    if party.deniz.emotion == "happy":
        deniz "Harikayım! {shake}Heyecandan titriyorum!{/shake}"  #line:bahce_025
    else:
        emotion deniz sad
        show deniz
        deniz "Eh işte... Biraz yorgunum."  #line:bahce_026
    return

label parti_duzeni:
    menu:
        "Cem biraz dinlensin":  #line:bahce_027
            if party.cem.in_party:
                leave cem
                narrator "Cem gruptan ayrıldı."  #line:bahce_028
            else:
                narrator "Cem zaten grupta değil."  #line:bahce_029
        "Cem geri gelsin":  #line:bahce_030
            if party.cem.in_party:
                narrator "Cem zaten grupta."  #line:bahce_031
            else:
                join cem
                narrator "Cem gruba katıldı."  #line:bahce_032
        "Bora öne geçsin":  #line:bahce_033
            leader bora
            narrator "Artık Bora önde."  #line:bahce_034
        "Ada önde olsun":  #line:bahce_035
            leader ada
        "Ada pijamasını giysin":  #line:bahce_036
            outfit ada pajama
            narrator "Ada pijamasını giydi. Neden olmasın?"  #line:bahce_037
        "Ada normal kıyafetine dönsün":  #line:bahce_038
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
    cinar "Sabah yürüyüşü yapıyorum. Günde yüz tur!"  #line:bahce_039
    if has_item("elma"):
        cinar "Elma mı o? Bir tane alabilir miyim?"  #line:bahce_040
        menu:
            "Al, senin olsun":  #line:bahce_041
                take item elma
                emotion cinar happy
                show cinar
                cinar "Teşekkürler!"  #line:bahce_042
            "Kusura bakma":  #line:bahce_043
                emotion cinar angry
                show cinar
                cinar "Hıh."  #line:bahce_044
    ambient start cinar_volta

label tabela:
    sign "{color=yellow}Uyarı:{/color} Gölde yüzmek yasaktır.\n- Bahçe Yönetimi"  #line:bahce_045

label gol_kenari:
    # Tetik alanı (on_enter): üstüne basınca çalışır.
    if flags.gol_goruldu:
        end
    set flags.gol_goruldu = true
    sfx su_sicramasi
    emotion bora happy
    show bora
    bora "Gölde bir balık zıpladı!{w=0.6} Gördün mü?"  #line:bahce_046

label cit_kilitli:
    # on_touch: çite çarpınca. Anahtar alınınca çit kaybolur (Tiled: condition).
    show ada
    ada "Çit kilitli. Bir anahtar lazım."  #line:bahce_047

label sandik:
    if room.picked:
        narrator "Sandık boş."  #line:bahce_048
    else:
        set room.picked = true
        give item elma 3
        narrator "Sandıktan {var:item.count(\"elma\")} elma çıktı!"  #line:bahce_049
        # EXP düşmemiş üyelere eşit bölünür (kalan parti sırasına göre dağılır).
        give exp 10
        narrator "Parti 10 EXP kazandı. Ada'nın EXP'si: {var:party.ada.exp}."  #line:bahce_050

label kayit_noktasi:
    # save_point objesi kendi script'iyle: önce iyileştir, sonra kayıt menüsü.
    if party.ada.hp < party.ada.max_hp:
        narrator "Işık yaralarını sarıyor."  #line:bahce_051
    heal party
    sfx kayit
    narrator "Parlayan ışığa dokundun. İçin rahatladı."  #line:bahce_052
    save_point
    narrator "Yoluna devam et."  #line:bahce_053

label kader_tasi:
    # M6: novel sahnesi, emit ve iki tür game over (kancalar _hooks.story'de).
    sign "Taşın üstünde mor bir işaret parlıyor."  #line:bahce_058
    menu:
        "Gözlerini kapat":  #line:bahce_059
            stop music 1.0
            fade out 0.5
            novel:
                bg ruya
                fade in 0.5
                show ada
                ada "Burası neresi? Gökyüzü... mor."  #line:bahce_060
                show deniz happy
                deniz "Rüyadasın Ada. Ama korkma, ben de buradayım."  #line:bahce_061
                show ada sad
                ada "Uyanmak istiyorum."  #line:bahce_062
                bg gol
                show deniz
                deniz "O zaman gölü hatırla. Sabah, su, ışık."  #line:bahce_063
                hide deniz
                show ada happy
                ada "...Göl!"  #line:bahce_064
                fade out 0.5
            fade in 0.5
            music bahce
            emit ruya_goruldu
        "Taşa dokun":  #line:bahce_065
            # on game_over kancası bayrak yoksa varsayılan ekranı açar.
            set flags.ozel_son = false
            narrator "Soğuk bir rüzgar esiyor..."  #line:bahce_066
            game_over
        "Taşa iki elinle sarıl":  #line:bahce_067
            # Bayrak açık: kanca kendi sonunu oynatır.
            set flags.ozel_son = true
            narrator "Taş elinin altında ısınıyor..."  #line:bahce_068
            game_over
        "Uzaklaş":  #line:bahce_069
            end

label gelecek:
    # M7: savaş. Karşılaşma: data/encounters/haydutlar.ron (iki haydut,
    # orman arka planı). `music savas` karşılaşmanın müziğini ezer.
    # Savaşta: oklar hareket, Z ateş, A/S veya Shift+sol/sağ karakter değiştir.
    sign "Tabelanın arkasından iki haydut fırladı!"  #line:bahce_054
    battle haydutlar music savas:
        on win:
            narrator "Haydutlar kaçıp gitti. Kazandın!"  #line:bahce_056
        on lose:
            # `on lose:` yazılmasaydı game over olurdu (o da _hooks.story'deki
            # `on game_over:` ile değiştirilebilir). Burada kendi sonumuz var.
            narrator "Haydutlar seni yere serip kaçtı..."  #line:bahce_070
            heal party
            narrator "Biraz dinlendikten sonra kendine geldin."  #line:bahce_071
    # Henüz tasarlanmamış komutlar: parse edilir, uyarıyla atlanır.
    camera shake
    credits
    sign "Hepsi bu kadar."  #line:bahce_057
