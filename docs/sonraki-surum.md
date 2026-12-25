# Sonraki Sürüm

Durum (2026-12-25): bu listenin kodu `sonraki-surum` dalında yazıldı, gerçek uygulamada elle denenmedi. 0.3.0 işleri ayrı planda: `docs/superpowers/plans/2026-12-25-surum-0.3.0.md`.

Samet onayladı (2026-12-25). Fikirler Gemini Neon ve Opus 5.6'dan birbirinden habersiz alındı; yavrular Samet'in fikri.

## Önce
0. MIT lisansı (Samet istedi): `LICENSE` dosyası, README'de lisans satırı, `package.json` ve `Cargo.toml` içinde `license` alanı.
1. Hata yüzü: `StopFailure` şu an mutlu yüz ve tik gösteriyor. Sersem hareket ve kırmızı işaret olacak.
2. Balon: `sbypass: Bash onayı bekliyor (+1)`. Araç adı ve bekleyen diğer oturum sayısı; komut metni gösterilmez.
3. Alt ajan yavruları: çalışan her alt ajan için maskotun küçük bir kopyası arkasından yürür, iş bitince zıplayıp kaybolur. En çok kaç yavru görüneceği ayarlardan seçilir (Samet istedi): Kapalı, 2, 4, 8, Sınırsız; varsayılan 4. Fazlası `+3` gibi sayı. Sınırsızda yavrular ekrana sığacak kadar küçülür ve sıklaşır. Uyarı gelince yerlerinde bekler, ses çıkarmazlar.
   - Önce denenecek: `SubagentStart` ve `SubagentStop` olaylarının CLI ve masaüstünde gelip gelmediği. Biten olayı gelmeyen yavru kalmamalı.
   - Yeni hook gerektirir; kurulu olanlar hook'ları yeniden kurmalı.
4. Sessize alma: tek menüde 5 ve 30 dakika, süre bitince kendiliğinden açılır.
5. 30 saniyeden kısa işlerde "bitti" yalnızca balon. Süre bilinmiyorsa uzun sayılır.
6. Onayda `!`, soruda `?` işareti.
7. Hareket alanı (Samet istedi): maskotun görev çubuğu üzerinde gezebileceği aralık ayarlardan yüzdeyle seçilir (başlangıç ve bitiş). %0-%100 seçilince ekranın bir ucundan öbürüne gider. Sürükleyip bırakma ve kaçma bu aralığa nasıl uyacak, uygularken belirlenecek; öneri: elle bırakılan yer serbest, kendi yürüyüşü aralıkta.

## Dövme tepkileri (Samet istedi)
- Art arda tıklanınca canı yanmış gibi tepki verir, tıklama arttıkça tepki büyür (3. tıklamada canı yanar, 6. tıklamada kaçar).
- Dövmeye devam edilirse babasından kaçan çocuk gibi sağa sola koşar.
- Köşeye sıkışırsa ya da tutulup bırakılmazsa küçük balon çıkar: "Artık canımı yakma, lütfen dur" gibi birkaç farklı cümle.
- Bir süre dokunulmazsa sakinleşip eski haline döner.
- Uyarı varken ilk tıklama yine uyarıyı kapatıp oturuma götürür; dövme sayılmaz. Yeni bir uyarı gelirse dövme tepkisi kesilir, uyarı öne geçer.

## Hareketler
- Sürüklerken sallanma, bırakınca ezilip toparlanma.
- Uyarı görülünce rahatlama zıplaması; küsmüşse önce yüzünü döner.
- Tam ekranda önce yalnızca kafasını çıkarır, sonra yürüyerek gelir.
- Videoyu durdururken ekrana vurur.
- Uyanınca gerinme, uykuya geçerken yatma.
- Bütün hareketler Windows'ta animasyonlar kapalıyken sade kalır.

## En son
- Terminal ekranda açıkken maskotun ortaya gelmesi (Samet bildirdi, 2026-12-25). Samet son olarak diğer ekrana tıklamıştı; bu, uygulamanın terminalin görünür olmasına değil öndeki pencere olmasına bakmasıyla uyuşuyor. Çözüm 0.3.0 Faz 1: terminal görünüyorsa ilk 30 saniye yalnızca balon, sonra normal kademeler. Elle doğrulanacak.
- Videonun olduğu ekranda belirme.
- Klavye kısayoluyla bekleyen oturuma geçme.
- Mikrofon kullanılırken sessiz kalma.
- Bilgisayar kilitliyken sürelerin beklemesi.

## Yapılmayacak
- Balonda onayla/reddet düğmesi: uygulama izin kararı vermez.
