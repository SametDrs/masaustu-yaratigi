# Deneme Sonuçları

## 1. görev: ekran ve video (2026-12-25)
| Deneme | Sonuç |
|---|---|
| Tam ekran videonun üstünde görünme | Geçti (Samet gördü) |
| Alttaki sayfaya tıklama | Geçti |
| Çalan videoyu durdurma ve devam ettirme | Geçti, Edge ile |
| Kullanıcının durdurduğu videoyu başlatmama | Geçti |
| Chrome ile durdurma | Denenmedi |

Karar (Samet): Yaratık çalışırken ya da boştayken, tam ekran video varsa görünmez.

Deneme kodu bu commit'teki `src-tauri/src/spike.rs` dosyasındadır; 5. görev örnek alabilir.

## 2. görev: hook olayları, CLI (2026-12-25)
| Durum | Gelen olaylar |
|---|---|
| Normal bitiş | `UserPromptSubmit`, `Stop` |
| Onay verme | `PermissionRequest`, onaydan sonra aynı `tool_input` alanlarıyla `PostToolUse`, `Stop` |
| Onay reddi | `PermissionRequest`, `Interrupt` (`permission_denied`) |
| Soru | `PreToolUse` ve 6 ms sonra `PermissionRequest`, ikisi de `AskUserQuestion`; cevapta `PostToolUse`, `tool_input` içine `answers` ve `annotations` eklenmiş |
| Arka plan alt ajanı | `Stop` ve `background_tasks` içinde `running`; ajan bitince `UserPromptSubmit`, boş listeli `Stop` |
| Auto mode | Dosya oluşturma ve komutta `PermissionRequest` gelmedi |

- Bir turda 2,3 sn arayla iki `Stop` geldi. Nedeni bilinmiyor.
- `Interrupt` (`stop`), `Stop` olayından 1,7 sn sonra geldi. Yanıt sürerken Esc ayrıca görülmedi.
- Süreç zinciri: `claude.exe` ← `powershell.exe` ← `warp.exe`. Gerçek pencere Warp; deneme kodu `powershell.exe` seçti, bu yanlış.
- Sunucu kapalıyken davranış henüz denenmedi.

## 2. görev: hook olayları, Claude masaüstü (2026-12-25)
| Durum | Sonuç |
|---|---|
| Normal bitiş | `UserPromptSubmit`, `Stop` geldi |
| Soru | CLI ile aynı sıra: `PreToolUse`, 5 ms sonra `PermissionRequest`, cevapta `PostToolUse` |
| Yarıda kesme | `Interrupt` (`stop`) geldi, ardından `Stop` gelmedi |
| Dosya izni | Geçti: default modda `Write` için `PermissionRequest` geldi. Onaydan sonra `PostToolUse` görülmedi. Auto modda izin sorulmadı |

- Süreç zinciri: `claude.exe` ← `claude.exe` ← `sihost.exe`. Pencere, üstteki `claude.exe` sürecinde bulundu.

## 7. görev: gerçek deneme (2026-12-25)
- Claude Code CLI ile onay bekleme akışı, 5 ve 10 saniyelik deneme süreleriyle: Samet "CLI'da çalışıyor" dedi. Maddeler tek tek raporlanmadı, tarayıcı belirtilmedi.
- Claude masaüstü ile henüz denenmedi. Karar (Samet): en son denenecek.
- Tam ekran video denemesi, CLI ile, 5 ve 10 saniyelik deneme süreleriyle: Samet "hepsi geçti" dedi. Denenenler: çalışırken gizlenme, tam ekran videonun üstünde çıkıp ortaya yürüme, videoyu durdurma, tıklayınca Warp'ın öne gelmesi ve videonun devam etmesi.
- Sinirlenme kademeleri, CLI ile, yarı sürelerle (`YARATIK_HIZ=2`): Samet "hepsi düzgünce çalışıyor" dedi. Sorulanlar: sıra, küsünce videonun duruk kalması, tıklayınca dönüş ve devam, yürürken tıklama.
- Uygulama kapalıyken Claude Code, `claude -p` ile: iş hatasız bitti, bağlantı 31 ms'de reddedildi. Sonda `SessionEnd hook [http://127.0.0.1:47831/claude] failed: connect ECONNREFUSED` satırı göründü. Etkileşimli oturumda uyarı görünüp görünmediğine bakılmadı.

## 8. görev: kurulum (2026-12-25)
- Kişisel kurulum dosyası çalıştı, uygulama kullanıcı klasörüne kuruldu ve açıldı.
- `--hook-kur` gerçek `settings.json` üzerinde çalıştı (Samet onayladı): yedek alındı, 10 hook eklendi, mevcut hook'lar ve diğer ayarlar aynı kaldı.
- Otomatik açılış denemesi, normal sürelerle: Samet "testler tamam" dedi. Sorulanlar: yeni oturumda kendiliğinden açılma, kendi maskotunun görünmesi, "iş bitti" balonu, oturum kapanınca açık kalma.
- Kurulumdaki hook sorusu, sürükleme, ayarlar penceresi (maskot değiştirme ve ekleme) ve Dene (`012f3aa`): Samet "hepsi çalışıyor" dedi.
- Kaldırma (Windows ayarlarından): uygulama ve verisi silindi, 10 hook kalktı, `settings.json` ilk kurulumdan önceki yedekle aynı içeriğe döndü, silmeden önce yeni yedek alındı.

## Sonraki sürüm
- Alt ajan olayları, Claude Code CLI 2.1.358, `claude -p` ile ayrı klasörde (2026-12-25): `SubagentStart` ve `SubagentStop` geliyor, aynı `agent_id` ile eşleşiyor ve `http` hook ile de çalışıyor. Paralel iki alt ajanda ikisi de ayrı geldi. Claude masaüstünde ve yarıda kesilen alt ajanda denenmedi.

## agy hook'ları (2026-12-25, agy 1.6.4, CLI, 15 kısa çalıştırma)
Çalışma klasöründeki `.agents/hooks.json` ile, `agy -p` kipinde denendi. Genel ayarlara dokunulmadı.

- `SessionStart`, `PreInvocation`, `PreToolUse`, `PostToolUse`, `PostInvocation`, `Stop` geliyor. Klasör hook'u ayrıca güven onayı istemedi.
- `PreToolUse` yanıtı boş ya da `{}` olunca araçlar hook yokmuş gibi çalıştı. `-p` kipi hiç onay sormadığı için etkileşimli kipte `{}` hâlâ denenmedi.
- Hook'lar agy'yi bekletir. Boş bir `cmd /c node` yaklaşık 53 ms sürdü.
- `Stop` tek ajanda bir kez, `fullyIdle: true` ile geldi. Bir alt ajanla (tek örnek) üç kez geldi: "bitti" için `fullyIdle: true` yetmez, `conversationId` ile `rootConversationId` de aynı olmalı.
- Süre aşımında `Stop` gelmiyor; geçersiz modelde hiç hook çalışmıyor. Yani hata her zaman duyulmaz.
- Claude'un başlattığı agy'de hook ortamında `CLAUDECODE` değişkeni var; yanlış "bitti" bununla ayıklanabilir.
- İletici (`--agy-olay`, release derlemesi, `cmd /c` ile, 15'er kez): uygulama kapalıyken ortanca 26 ms, açıkken 32 ms; boş `cmd /c` 10 ms. Çıktı hep boş, kod hep `0`. Girdi hiç gelmezse 0,93 saniyede çıkıyor.
- Aynı iletici klasör hook'u olarak 3 kısa `agy -p` çalıştırmasında denendi: agy'yi durdurmadı, `PreInvocation`, `ask_question` için `PreToolUse` ve `PostToolUse`, `Stop` ulaştı, süreç olarak `agy.exe` bulundu.
- Denenmeyenler: durum satırındaki onay işareti, konsol penceresinin yanıp sönmesi, Antigravity masaüstü, kota ve bağlantı hatası.

## Sessiz hook'lar ve otomatik kapanış (2026-12-26, Claude Code CLI 2.1.358, `claude -p`)
- Uygulama kapalıyken eski `http` hook'u `UserPromptSubmit` olayında `connect ECONNREFUSED 127.0.0.1:47831` hatası gösterdi. Yeni `command` hook'u `UserPromptSubmit`, `PermissionRequest`, `PostToolUse` ve `Stop` olaylarında çıktısız ve hatasız bitti.
- İletici (`--claude-olay`, release derlemesi, Git Bash'ten, 3 kez) uygulama kapalıyken 57-64 ms sürdü.
- Geliştirme derlemesiyle iki oturum açıldı, süreçleri öldürüldü: ilkinden sonra uygulama açık kaldı, ikincisinden 3,6 saniye sonra kapandı.
- Denenmeyenler: Claude masaüstü ve agy ile kapanış.
- Elle deneme, `0.4.0-samet-deneme-2` kurulumuyla: Samet "yavrular çıktı, hepsi çalışıyor" dedi. Sorulanlar: yeni oturumda açılma, terminal kapanınca kapanma, **Çık** sonrası hook hatası olmaması, iki alt ajanla iki yavru. Maddeler tek tek raporlanmadı.

## 0.5.0: fırlatma, yan ekran, replikler (2026-12-26)
Geliştirme derlemesinin ayrı kimlikli bir kopyasında, yan yana iki eşit ekranda (ölçek 1), betikle oynatılan fareyle denendi. Samet elle denemedi.

- Geçenler: tek ekranda fırlatma ve paraşüt, yan ekrana fırlatma, orada kalma ve yerin kaydedilmesi, elle yan ekrana taşıma, geri fırlatma, vuruş, sallama ve fırlatma replikleri.
- Denemeden sonra `76f081c` ile replik zamanlaması düzeltildi; pencerede yeniden denenmedi, yalnızca testler çalıştırıldı.
- Denenmeyenler: `Esc`, ölçeği farklı ekranlar, tepsiden susturma, yan ekrandayken yeniden başlatma, 0.4.0'dan otomatik güncelleme.
