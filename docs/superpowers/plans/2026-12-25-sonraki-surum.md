# Masaüstü Yaratığı: sonraki sürüm planı

Fazlar sırayla yapılır, her fazın sonunda otomatik testler koşar. Elle denemeler en sonda, Faz 5 bitince toplu yapılır (Samet, 2026-12-25). Davranış değişince önce tasarım belgesi güncellenir.

## Faz 1: Uyarı netliği
- MIT lisansı: `LICENSE`, README satırı, `package.json` ve `Cargo.toml` içinde `license` alanı. Clawd dosyaları depoda olmadığı için lisansın dışında.
- Hata yüzü: `StopFailure` için ayrı `failed` durumu, sersem sallanma, kırmızı `×`. Pıtır ve Havai'ye yeni yüz çizilir; eklenen maskotlarda `wait` görseli kullanılır. Videoya dokunmaz.
- İşaretler: onayda `!`, soruda `?`.
- Balon: `sbypass: Bash onayı bekliyor (+1)`. `+1`, uyarısı görülmemiş diğer oturumların sayısı. Komut metni gösterilmez.
- Deneme: onay, soru, hata, iki oturum birden.

## Faz 2: Daha az rahatsızlık
- Tepsi menüsünde 5 ve 30 dakika sessize alma; süre bitince kendiliğinden açılır.
- 30 saniyeden kısa işlerde "bitti" yalnızca balon. Süre bilinmiyorsa uzun sayılır.
- Hareket alanı: ayarlarda başlangıç ve bitiş yüzdesi. Elle bırakılan yer serbest, kendi yürüyüşü aralıkta.

## Faz 3: Dövme tepkileri ve hareketler
- 3. tıklamada canı yanar, 6. tıklamada kaçar; köşede "lütfen dur" der, dokunulmazsa sakinleşir.
- Uyarı varken ilk tıklama yine oturuma götürür, dövme sayılmaz.
- Sallanma, ezilme, rahatlama zıplaması, tam ekranda kafa çıkarma, ekrana vurma, gerinme ve yatma. Animasyonlar kapalıysa sade kalır.

## Faz 4: Alt ajan yavruları
- Önce deneme: `SubagentStart` ve `SubagentStop` CLI'da ve masaüstünde geliyor mu? Gelmiyorsa durup sana sorarım.
- Yeni hook için ayrıca onayını alırım; kurulu olanlar hook'ları yeniden kurmalı.
- Sınır ayardan: Kapalı, 2, 4, 8, Sınırsız; varsayılan 4, fazlası `+3`.

## Faz 5: Kalanlar ve sürüm
- Not ettiğimiz hata: terminal açıkken ortaya gelme. Önce yeniden üretilir, sonra çözüm seçilir.
- Videonun olduğu ekranda belirme, klavye kısayolu, mikrofonda sessizlik, kilitliyken sürelerin beklemesi.
- Claude masaüstü denemesi, tam test, v0.2.0. Yayın senin onayınla; pakette varsayılan Pıtır kalır.
