# Sonraki Sürüm

Samet onayladı (2026-12-25), 2026-12-26'da başlanacak. Fikirler Gemini Neon ve Opus 5.6'dan birbirinden habersiz alındı; yavrular Samet'in fikri.

## Önce
1. Hata yüzü: `StopFailure` şu an mutlu yüz ve tik gösteriyor. Sersem hareket ve kırmızı işaret olacak.
2. Balon: `sbypass: Bash onayı bekliyor (+1)`. Araç adı ve bekleyen diğer oturum sayısı; komut metni gösterilmez.
3. Alt ajan yavruları: çalışan her alt ajan için maskotun küçük bir kopyası arkasından yürür, iş bitince zıplayıp kaybolur. En çok kaç yavru görüneceği ayarlardan seçilir (Samet istedi): Kapalı, 2, 4, 8, Sınırsız; varsayılan 4. Fazlası `+3` gibi sayı. Sınırsızda yavrular ekrana sığacak kadar küçülür ve sıklaşır. Uyarı gelince yerlerinde bekler, ses çıkarmazlar.
   - Önce denenecek: `SubagentStart` ve `SubagentStop` olaylarının CLI ve masaüstünde gelip gelmediği. Biten olayı gelmeyen yavru kalmamalı.
   - Yeni hook gerektirir; kurulu olanlar hook'ları yeniden kurmalı.
4. Sessize alma: tek menüde 5 ve 30 dakika, süre bitince kendiliğinden açılır.
5. 30 saniyeden kısa işlerde "bitti" yalnızca balon. Süre bilinmiyorsa uzun sayılır.
6. Onayda `!`, soruda `?` işareti.

## Hareketler
- Sürüklerken sallanma, bırakınca ezilip toparlanma.
- Uyarı görülünce rahatlama zıplaması; küsmüşse önce yüzünü döner.
- Tam ekranda önce yalnızca kafasını çıkarır, sonra yürüyerek gelir.
- Videoyu durdururken ekrana vurur.
- Uyanınca gerinme, uykuya geçerken yatma.
- Bütün hareketler Windows'ta animasyonlar kapalıyken sade kalır.

## En son
- Videonun olduğu ekranda belirme.
- Klavye kısayoluyla bekleyen oturuma geçme.
- Mikrofon kullanılırken sessiz kalma.
- Bilgisayar kilitliyken sürelerin beklemesi.

## Yapılmayacak
- Balonda onayla/reddet düğmesi: uygulama izin kararı vermez.
