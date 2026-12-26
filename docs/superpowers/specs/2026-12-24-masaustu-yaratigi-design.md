# Masaüstü Yaratığı: Kısa Tasarım

## Amaç
Samet, Claude Code ya da Antigravity (agy) çalışırken video izleyip dalıyor; işin bittiğini ya da onay beklendiğini fark etmiyor. Yaratık bunu fark ettirir.

## Kapsam
- Windows 11. Dört kaynak: Claude Code CLI, Claude masaüstü uygulaması (yerel Code oturumları), agy CLI, Antigravity masaüstü uygulaması.
- Ekranda tek ortak yaratık durur; uyarı hangi ajandansa onun maskotu görünür (2026-12-25, eskiden ajan başına bir yaratıktı). Sıra (Samet onayladı): 1. aşama Claude Code CLI ve masaüstü, 2. aşama agy CLI ve masaüstü.
- İlk sürümde yok: panel (0.4.0'da oturum kartı geldi), geçmiş, bu dördü dışında ajan desteği, bulut oturumları, dosya bırakma, proje başına ayrı yaratık.
- Başarısızlık ölçütü: dalmışken yine fark edilmemesi ya da gereksiz yere rahatsız etmesi.

## Davranış
| Durum | Yaratık |
|---|---|
| Oturum yok | Uyur |
| Çalışıyor | Görev çubuğunun üstünde yavaşça gezer |
| Onay ya da cevap bekliyor | 0 sn: balon. 10 sn: ekran ortası ve kısa ses. 30 sn: videoyu duraklatır. Aradaki tavırlar "Sinirlenme" bölümünde |
| İş bitti | 0 sn: balon. 10 sn: ekran ortası ve kısa ses. Sonraki tavırlar onaydakiyle aynı. Videoya dokunmaz |
| Hata verdi | Sersem yüz ve kırmızı `×`. Süreler "İş bitti" ile aynı. Videoya dokunmaz |

- Oturumun penceresi (terminal ya da masaüstü uygulaması) zaten öndeyse dürtmez.
- O pencereye dönmek "gördü" sayılır: dürtme kesilir. Yaratığın duraklattığı video cevapla devam eder (bkz. "Videoya dönüş").
- Öndeki pencere tam ekransa yaratık çalışırken, boştayken ve uyarı görüldükten sonra gizlenir. Onay, soru, hata ya da bitiş uyarısı varsa görünür: alt kenardan yürüyerek girer, uyarı bitince aynı yoldan çıkar.
- Yaratığa tıklamak dürtmeyi susturur ve oturumun penceresini öne getirir.
- Birden çok oturumda onay bekleyen öne geçer; balonda proje adı ve onay isteyen araç yazar: `sbypass: Bash onayı bekliyor (+1)`. `+1`, uyarısı görülmemiş diğer oturumların sayısıdır. Komut metni gösterilmez.
- Onayda `!`, soruda `?` işareti çıkar.

## Ortaya yürüme animasyonu
- 10 sn kademesinde yaratık ortaya ışınlanmaz: durduğu yerden ekranın ortasına kesintisiz ilerler ve yol boyunca 96 px'ten 256 px'e büyür.
- Claude maskotu adım adım sallanarak yürür. Havai yay çizerek süzülür. Gittiği yöne hafifçe eğilir.
- Varınca cama vurma hareketi yapar, ses o anda çıkar.
- "Gördü" sayılınca aynı yolu yürüyerek yerine döner. Yoldayken görülürse oradan geri döner.
- Windows'ta animasyonlar kapalıysa yürüme yerine yumuşak geçiş kullanılır.

## Yaklaşımlar
1. **Hook'lar + yerel Tauri uygulaması (seçilen):** Olaylar anında ve kesin gelir. Bedeli, `settings.json` dosyasına hook eklemek.
2. **Transcript dosyalarını izlemek:** Ayara dokunmaz, ama onay anını güvenilir göstermez.
3. **Yalnızca Windows bildirimi:** En kolayı, ama video izlerken kolay kaçar.

## Teknik kararlar
- Tauri + Rust; şeffaf, hep üstte, yaratık dışında tıklamayı geçiren pencere.
- Hook'lar yalnızca `127.0.0.1` üzerindeki uygulamaya gider, kısa timeout ile. Uygulama kapalıyken Claude Code'u engellemez.
- Claude hook'ları `command` türündedir ve `--claude-olay` ile uygulamanın kendi ileticisini çalıştırır (Samet'in isteği, 2026-12-26). Eski `http` hook'ları uygulama kapalıyken her olayda `ECONNREFUSED` hatası gösteriyordu. İletici hiçbir şey yazdırmaz, her durumda `0` ile çıkar. Eski hook'lar **Yeniden kur** ile yerinde değiştirilir; o zamana kadar çalışmayı sürdürür.
- Olaylar: `UserPromptSubmit`, `PermissionRequest`, `PreToolUse` (`AskUserQuestion`), `PostToolUse`, `Stop`, `StopFailure`, `Interrupt`, `SessionEnd`.
- Otomatik açılış (Samet'in kararı, 2026-12-25): Claude oturumu açılınca ya da sürdürülünce `SessionStart` command hook'u `--baslat` ile yaratığı başlatır. Zaten açıksa yalnızca yeni oturumu bildirir.
- Otomatik kapanış (Samet'in isteği, 2026-12-26): son Claude ya da agy süreci bitince uygulama yaklaşık 3 saniye sonra kapanır. Süreçlere bakılır, `SessionEnd` olayına değil: terminal kapatılınca o olay gelmeyebilir, `/clear` ise oturumu kapatmadan gönderir. Görülmemiş "bitti" uyarısı ve açık ayarlar penceresi kapanmayı bekletir. Elle açılan uygulama hiç oturum görmediyse açık kalır. Açılışta terminallerde çalışan oturumlar da sayılır.
- `Stop` geldiğinde `background_tasks` doluysa "bitti" denmez.
- Mevcut hook'lar korunur; `settings.json` değişmeden önce yedeklenir ve Samet'in onayı alınır.
- Video duraklatma: Windows medya oturumu API'si.

## agy kaynağı
0.3.0, deneysel. Samet istedi (2026-12-25). Kararlar Gemini Neon ve Opus 5.6'nın eleştirisiyle verildi; ölçümler `docs/denemeler.md` içinde.

- Hook dosyası: `~/.gemini/config/hooks.json`; belgeye göre CLI ve masaüstü uygulaması ikisi de okur. Yalnızca `command` hook var. Olayı uygulamanın kendi programı iletir: `masaustu-yaratigi.exe --agy-olay`.
- İletici yalnızca gözlemler: hiçbir şey yazdırmaz ve her durumda `0` ile çıkar. Boş çıktı "görüşüm yok" demektir; karar (`allow`, `ask`, `deny`, `auto_approve`, `continue`) asla dönmez. Uygulama kapalıysa hemen çıkar, toplam 1 saniyeyi aşmaz.
- İletici yalnızca gereken alanları `127.0.0.1` üzerindeki `/agy` adresine yollar: olay adı, oturum kimlikleri, klasör, araç adı, bitiş bilgisi, turdaki model çağrısının sırası (`invocationNum`), durum satırından onay ve boşta bilgisi, agy'nin süreç kimliği. İstem metni, araç içeriği, e-posta ve konuşma dosyası yolu okunup atılır; saklanmaz.
- Olaylar: `PreInvocation` (çalışıyor), `ask_question` için `PreToolUse` ve `PostToolUse` (soru, cevap), `Stop`. Araç süzgeci olmayan hook kurulmaz.
- `invocationNum: 0` turun ilk model çağrısıdır (agy'nin kendi hook belgesi; 0 ile başladığı denemede de görüldü): önceki turun bitişi hiç duyulmadıysa bile yeni istem sayılır, süre baştan başlar. Arka plan işi agy'yi uyandırınca da 0 gelir; son `Stop` arka planda iş kaldığını söylediyse tur sürüyor sayılır.
- Alt ajan olayları (`conversationId` ile `rootConversationId` farklı) yok sayılır; agy için yavru gösterilmez.
- `Stop` sırası: hata ya da `ERROR` ise hata; `USER_CANCELED` ise kesildi; `fullyIdle: false` ise arka planda sürüyor; yoksa bitti.
- `CLAUDECODE` ortam değişkeni doluysa hiçbir şey yollanmaz: agy'yi Claude başlatmıştır, uyarıyı Claude'un olayı verir.
- Oturumun süreci, ileticinin üstündeki kabuk olmayan (`cmd`, `powershell`, `pwsh`, `conhost`) ilk süreçtir. Süreç bulunamazsa olay yok sayılır. Sunucu, bildirilen sürecin bağlanan ileticiyi gerçekten başlattığına bakar; başlatmadıysa olayı atar. agy oturumları `agy:` önekiyle tutulur, Claude oturumlarına karışamaz.
- Bitiş olayı gelmeyen çalışma 30 dakika sessizlikten sonra unutulur. Cevapsız soru süreye bakılarak kapanmaz: agy kapanınca, yeni tur başlayınca ya da durum satırı 5 dakika boyunca `agent_state: idle` dedikten sonra biter. Soru açıkken agy'nin `idle` deyip demediği denenmedi, süre bu yüzden uzun.
- CLI'da onay: ayrı bir anahtardır, varsayılan kapalı. `~/.gemini/antigravity-cli/settings.json` içindeki `statusLine` yalnızca boşsa kurulur; kullanıcının durum satırı varsa dokunulmaz ve bu söylenir. Yalnızca `tool_confirmation_pending` değişimi kullanılır, soru beklerken yok sayılır. İletici durum tutmaz, her seferinde son hâli yollar; değişimi uygulama bulur. Bitişten sonraki 2 saniyede gelen onay işareti gecikmiş sayılır, uyarı vermez. Cevaptan sonraki 2 saniyede gelen işaret bekletilir; bu sürede geri alınmazsa yeni onaydır ve uyarı verir. Böylece tek bir kayıp ya da sırası karışmış bildirim sonraki onayı susturmaz.
- Masaüstünde onay algılanamaz: belgelenmiş bir işaret yok. Süreye bakıp tahmin edilmez, ayarlarda söylenir.
- Antigravity, `~/.gemini/config` ya da `~/.gemini/antigravity-cli` klasörü varsa bulunmuş sayılır; yalnız `~/.gemini` yetmez (Gemini CLI de oluşturur).
- Kurulum yalnızca ayarlardaki **Antigravity bağlantısı** satırından yapılır; kurulum programı sormaz. Dosya değişmeden önce yedeklenir, yabancı hook'lar korunur, geçersiz JSON'a dokunulmaz. Kaldırma programı Claude ve agy bağlantılarını birbirinden bağımsız kaldırır.
- **Kaldır** CLI onaylarını da kaldırır; onay anahtarı bağlantı kurulmadan açılamaz.
- Hook komutu tırnaksız yazılır, çünkü `cmd /c` üzerinden çalışır. Yolda boşluk ya da özel karakter varsa Windows'un kısa adı (8.3) kullanılır, o da yoksa kurulum açıklamayla reddedilir.
- Ekranda tek yaratık vardır. Gösterilen uyarı ya da iş agy'ninse Havai görünür; ikisi de sakin çalışıyorsa Claude'un maskotu kalır.

## Maskot
- Ajan başına alt klasör: `maskot/claude/`, `maskot/agy/`. agy için özgün denizanası Havai kullanılır.
- Görseller koddan ayrı `maskot/` klasöründe durur: `sleep`, `work`, `wait`, `done`, `angry`, `sulk`. SVG, PNG (512 × 512 px, şeffaf) ya da animasyonlu WebP olabilir.
- Eksik durumda `work` görseli kullanılır. Ayarlardan maskot seçilmediyse Claude için varsayılan, `maskot/claude/` içindeki Samet'in dosyalarıdır. Bu klasör 0.4.0'dan beri depoda ve pakettedir; silinmişse yerleşik özgün maskot Pıtır görünür.
- Zıplama, sallanma, `z`, `!`, `?`, `×` ve tik işaretlerini uygulama ekler; görselin içinde olmaz.
- Hata yüzü (`failed`) yalnızca yerleşik maskotlarda vardır; eklenen maskotlarda `wait` görseli kullanılır.
- `maskot/claude/` içindeki SVG'ler, Samet'in verdiği dosyanın düzenlenmiş hâlleri: Claude Code karakteri, hakları Anthropic'te. Samet herkese açık pakete eklenmesini istedi (2026-12-26); kaldırılması istenebileceği kendisine söylendi. Listede **Claude** adıyla görünür, MIT lisansının dışındadır.
- Çalışma görselinde (`work`) yerleşik maskotların da önünde kendi renklerinde bir dizüstü bilgisayar vardır (0.4.0, Samet'in isteği). Kullanıcının eklediği görsellere dokunulmaz.

## Önce denenecek riskler
1. Tarayıcıdaki tam ekran videonun üstünde görünmek.
2. Chrome'daki videoyu duraklatıp devam ettirmek.
3. Tıklayınca doğru pencereyi öne getirmek.
4. Hook'ların iki masaüstü uygulamasında da gerçekten çalışması.
5. Antigravity masaüstünde onay beklendiğini anlamak.

Exclusive fullscreen oyunlarda yaratık görünmeyebilir; orada ses devreye girer.

## Sinirlenme
Samet istedi (2026-12-25): uzun süre bakılmayınca yaratık farklı animasyonlar yapsın ve sinirlensin. Sırayı Samet belirledi: kızarma sabırsızlanmadan sonra, küsme video durduktan sonra. 15, 20 ve 40 saniye bu sıraya göre önerildi.

| Süre | Tavır |
|---|---|
| 10 sn | Yürüyerek ortaya gelir, kısa ses |
| 15 sn | Sabırsızlanır, ayağını yere vurur |
| 20 sn | Kızarır, zıplar, sağa sola yürür |
| 30 sn | Kaşlarını çatar, videoyu durdurur, kısa ses |
| 40 sn | Küser, sırtını dönüp oturur, arada omzunun üstünden bakar |

- "Gördü" sayılınca sakinleşir ve yerine döner.
- "İş bitti" uyarısında 30 sn'de video durmaz, kaşlarını çatar ve kısa ses çıkar.
- 1. aşama planındaki 20 ve 60 saniyenin yerine bu süreler geçerlidir.

## Ayarlar penceresi
Samet istedi (2026-12-25). Tepsi menüsündeki **Ayarlar** ile açılır, değişiklik hemen uygulanır ve saklanır.

- Maskot: yerleşik olanlar, pakettekiler (**Claude**) ya da veri klasöründeki kendi görsellerin (**Benim**) ve kullanıcının eklediği SVG, PNG ya da WebP görseller. Tek görsel yeter.
- Ses: açık/kapalı ve düzey.
- Videoyu durdur: kapalıysa videoya hiç dokunulmaz.
- Sabır: Sakin süreleri ikiye katlar, Aceleci yarıya indirir.
- Konum sıfırlama, Claude hook'larının durumu, kurulması ve kaldırılması.
- Açılışta okunamayan ayar dosyasının üstüne yazılmaz; o açılıştaki değişiklikler saklanmaz. Bozuk dosyanın üstüne yazılmadan önce `ayarlar.json.bozuk` adıyla kopyası alınır.
- Dene: bütün tavırları yaklaşık 12 saniyede, videoya dokunmadan gösterir. Gerçek uyarı denemeyi keser.

## Sürükleme
Samet istedi (2026-12-25). Yaratık sol tuşla tutulup istenen yere bırakılır; yeni yeri orası olur ve hatırlanır.

- Havada kalmaz (Samet'in isteği, 2026-12-26; eskiden yukarıda bırakılan yerde dururdu). Bırakılınca paraşüt açılır, hafif sallanarak tam altındaki görev çubuğuna iner; yeni yeri orasıdır. Çok alçaktan bırakılırsa paraşütsüz düşer.
- İnerken yeniden tutulabilir. Ortaya gelme ya da gizlenme inişi keser. Eskiden havada kaydedilmiş yer de görev çubuğuna iner.
- Windows'ta animasyonlar kapalıysa paraşüt yerine yumuşak geçişle iner.
- Basılıyken fare 12 pikselden fazla kayarsa sürükleme sayılır; dövme serisi sürerken bu sınır 32 pikseldir, el kayınca seri sıfırlanmaz (Samet istedi, 2026-12-26). Ayarlarda yoktur.
- Sürüklemek tıklama sayılmaz, uyarıyı kapatmaz. Esc sürüklemeyi iptal eder.
- Uyarı ortadayken bırakılırsa o da iner ve uyarı görev çubuğunun üstünde sürer; yalnızca balon varken bırakılırsa süresi gelince yine ortaya yürür.

## Fırlatma ve yan ekran
Samet istedi (2026-12-26, 0.5.0). Amaç maskotla oynamak ve onu istenen ekrana atabilmek.

- Hızlı bırakılınca elin hızıyla yay çizerek uçar. Yükselişi bitip düşmeye başlayınca paraşütü açılır, yatay hızı söner ve görev çubuğuna iner. Alçaktaysa paraşütsüz düşer. Yavaş bırakılınca bugünkü gibi tam altına iner.
- Yanda ekran varsa kenarı geçip aynı hızla sürer, yoksa kenardan seker. Üst kenardan çıkmaz. Elle sürüklenerek de öbür ekrana taşınır.
- Pencere yarım saniyede öbür ekrana geçmezse maskot bu ekranda kalır: uçuyorsa kenardan seker. Sonraki 3 saniyede geç kalan geçiş olursa maskot pencerenin olduğu ekranda sürer, evi de orası olur. Bu arada yeniden tutulduysa ya da bırakıldıysa evi değişmez.
- Elle taşırken fare öbür ekrana 24 piksel girince geçer; sınırda titreyen el maskotu gidip getirmez.
- Elle öbür ekrana taşınırken Esc'e basılırsa ilk ekranına döner, evi değişmez.
- İndiği ekran yeni evidir ve hatırlanır (Samet'in kararı). Uyarı yine videonun ekranında çıkar; video yoksa evinin ekranında. Bitince evine döner.
- Evinin ekranı çıkarılırsa ana ekranda durur, takılınca geri gider. Konum sıfırlama ana ekrana döndürür.
- Uçarken yeniden tutulabilir. Ortaya gelme ya da gizlenme uçuşu keser. Windows'ta animasyonlar kapalıysa fırlatma yoktur.
- Yaklaşım: tek pencere ekranlar arasında taşınır; geçişte maskot çok kısa kaybolabilir ve iki ekranda birden yarım görünmez. İki ekranı kaplayan tek pencere farklı ölçeklerde bozulur, ekran başına pencere bu iş için fazla karmaşıktır.

## Replikler
Samet istedi (2026-12-26, 0.5.0). Metinler ve sayılar Claude'un önerisi, elle denemede kesinleşecek.

- Uyurken 8-15 dakikada bir uyanır, 4 saniye konuşur ve yeniden uyur. Vurunca (3. tıklama), elde sallanınca, fırlatılınca ve yere inince de konuşabilir.
- Yalnızca küçük balondur: ses, ortaya gelme ve video durdurma yoktur. Uyarı, tanışma balonu ve oturum kartı her zaman önce gelir.
- Susturulmuşken, ekran kilitliyken ve maskot gizliyken uykudan uyanıp konuşmaz.
- Uyanma, uyarı, susturma, tanışma balonu, oturum kartı, gizlenme ya da elle tutmayla hemen biter; süre baştan sayılır. Susturulmuşken hiçbir replik çıkmaz, dövme cümleleri de.
- Fırlatınca hep, inince iki seferde bir konuşur; yavaş bırakınca konuşmaz. Fırlatma repliği uçuş boyunca, en az 2,5 saniye durur; iniş repliği onu bekler.
- Sallama tutuş başına bir kez konuşturur: 1 saniyede 4 yön değişimi, her biri en az 60 piksel. Sallama ve uzun tutma cümleleri birbirini kesmez; sallanınca konuştuysa o tutuşta uzun tutma cümlesi çıkmaz.
- Aynı replik art arda gelmez. Ayarı yoktur.

## Daha az rahatsızlık
Sonraki sürüm, 2. faz. Ayrıntılar Claude'un önerisi, elle denemede kesinleşecek.

- Susturma: tepsi menüsünde **5 dakika sustur** ve **30 dakika sustur**. Bu sürede balon, ortaya gelme, ses ve video durdurma yoktur; süre bitince kendiliğinden açılır, istenirse menüden erken bitirilir. Bitince hâlâ görülmemiş uyarılar balondan başlar. Uygulama yeniden açılırsa susturma sürmez.
- 30 saniyeden kısa süren işte "bitti" yalnızca balondur, ortaya gelmez. Süre bilinmiyorsa uzun sayılır. Sabır ayarı bu 30 saniyeyi değiştirmez.
- Hareket alanı: ayarlarda çalışma alanının genişliğine göre başlangıç ve bitiş yüzdesi. Varsayılan %0-%100 değildir: ayar yapılmadıysa eski kısa gezinti sürer. Elle bırakılan yer serbesttir, kendi yürüyüşü aralıkta kalır. Uyarıda ortaya gelme aralıktan etkilenmez.

## Dövme tepkileri
Samet istedi. Tıklama sayıları (3 ve 6) onun kararı, kalan sayılar elle denemede kesinleşecek öneriler.

- Uyarı yokken yapılan art arda tıklamalar sayılır. 1 ve 2: küçük ezilme. 3: canı yanar (sersem yüz, titreme). 6: görev çubuğu boyunca sağa sola koşar. Koşarken tıklanırsa ters yöne döner ve kaçış uzar.
- Serinin ilk tıklaması eskisi gibi oturumun penceresini öne getirir, sonrakiler getirmez.
- Köşede koşarken tıklanırsa ya da 1,5 saniyeden uzun elde tutulursa küçük balonda birkaç cümleden biri çıkar: "Artık canımı yakma, lütfen dur" gibi. Ses çıkmaz.
- 4 saniye dokunulmazsa sakinleşir ve yerine yürür.
- Uyarı varken ilk tıklama uyarıyı kapatıp oturuma götürür, dövme sayılmaz. Yeni uyarı gelirse tepki hemen kesilir.
- Windows'ta animasyonlar kapalıysa koşmaz; yalnızca yüz ve balon değişir.

## Hareketler
- Sürüklerken hızına göre sallanır, bırakınca ezilip toparlanır.
- Uyarı görülünce rahatlar: bir kez zıplar, sonra yerine yürür. Küsmüşse önce yüzünü döner.
- Tam ekranda uyarı gelince önce yalnızca kafasını çıkarır, kısa süre sonra yürüyerek gelir. Kademe süreleri değişmez.
- Videoyu durdururken ekrana vurur.
- Uyanınca gerinir, uykuya geçerken yatar.
- Windows'ta animasyonlar kapalıysa bunların hiçbiri oynamaz.

## Alt ajan yavruları
Samet'in fikri. Çalışan her alt ajan için maskotun küçük bir kopyası arkasında durur ve onunla yürür.

- Olaylar: `SubagentStart` ve `SubagentStop`. İkisi yeni hook'tur; eski kurulumda ayarlar penceresi **Yeniden kur** önerir.
- Bütün oturumların alt ajanları toplanır. Alt ajan bitince yavru zıplayıp kaybolur.
- Bitişi hiç gelmeyen yavru kalmaz: oturum bitince, hata verince, kesilince ya da kapanınca o oturumun yavruları gider; en geç 2 saatte silinir.
- En çok kaç yavru görüneceği ayarlardan seçilir: Kapalı, 2, 4, 8, Sınırsız; varsayılan 4. Fazlası `+3` gibi sayıyla yazılır. Sınırsızda ekrana sığacak kadar küçülüp sıklaşırlar.
- Uyarı gelince yerlerinde bekler, ses çıkarmazlar; ortaya yalnızca büyük maskot yürür.
- Tıklanmazlar, tıklama altlarındaki pencereye geçer. Maskot gizliyken onlar da gizlidir.

## Çevreye uyum
Sonraki sürüm, 5. faz. Kısayol tuşu ve süreler Claude'un önerisi, elle denemede kesinleşecek.

- Uyarı, oynayan videonun olduğu ekranda çıkar. Video yoksa ya da bulunamazsa evinin ekranında (0.5.0; başta birincil ekran). Uyarı bitince yaklaşık 3 saniye sonra evinin ekranına döner. Uyarı sürerken ekran değiştirmez.
- `Ctrl+Alt+Y` ekrandaki uyarıya tıklamakla aynıdır: susturur ve oturumun penceresini öne getirir. Ayarlardan kapatılır.
- Mikrofon kullanılırken uyarı ses çıkarmaz, görüntü aynı kalır.
- Bilgisayar kilitliyken süreler bekler, video durdurulmaz. Kilit açılınca uyarı kaldığı yerden sürer.

## Dalmadıysan rahatsız etme
0.3.0. Samet planı onayladı (2026-12-25); süreler Claude'un önerisi, elle denemede kesinleşecek.

- Uyarı iki durumda balonda bekletilir:
  - Video oynamıyor ve klavye ya da fare son 10 saniyede kullanıldı: en çok 2 dakika.
  - Bekleyen oturumun penceresi ekranda görünüyor ama önde değil: ilk 30 saniye.
- Bekletme bitince kademeler balondan başlar ve normal sırayla ilerler. Bir uyarı en çok bir kez bekletilir; bekletme bittikten sonra yeniden başlamaz. İki durum birlikte olursa toplam bekletme yine en çok 2 dakikadır.
- Video oynuyorsa ve pencere görünmüyorsa kademeler eskisi gibidir. Video oynayıp oynamadığı ya da pencerenin görünürlüğü bilinemezse bekletilmez.
- Pencere, küçültülmemişse ve alanının en az yarısı başka pencerelerin altında değilse görünür sayılır.
- Yalnızca son girişin zamanı okunur. Hangi tuşa basıldığı ya da farenin nereye tıkladığı okunmaz ve saklanmaz.
- Ayar: **Dalmadıysam bekle**, varsayılan açık. Sabır ayarı bu süreleri de ölçekler. Deneme düğmesi bekletilmez.

## Videoya dönüş
0.3.0. Samet planı onayladı (2026-12-25).

- `Ctrl+Alt+Y` ya da yaratığa tıklama uyarıdan oturumun penceresine götürürken o an öndeki pencere hatırlanır. Uyarı yokken kısayola yeniden basılınca o pencere öne gelir ve unutulur.
- Pencere kapandıysa, yerine başka bir pencere geldiyse ya da 10 dakika geçtiyse hiçbir şey olmaz.
- Yaratığın durdurduğu video, oturumun penceresine geçince değil, cevap verilince devam eder: cevap, o oturumun beklemeyi bitiren olayıdır. Olay gelmezse hatırlanan pencereye dönülünce devam eder. Hatırlanan pencere yoksa (terminale tıklamadan gidildiyse) oturumun penceresinden ayrılıp başka bir pencerede 2 saniye kalmak dönüş sayılır.
- Uyarı yalnızca susturulduysa (pencere bulunamadıysa) video hemen devam eder.
- Oturum biterse, uygulama kapanırsa ya da video durduktan sonra 10 dakika geçerse video bırakılır; yalnızca uygulamanın durdurduğu ve kullanıcının dokunmadığı video oynatılır.

## Bağlantı sağlığı
0.4.0. Samet beyin fırtınasından plan çıkarılıp uygulanmasını istedi (2026-12-25); ayrıntılar Claude'un önerisi.

- Ayarlar penceresi Claude ve Antigravity için son olayın ne kadar önce geldiğini gösterir. Olay yoksa "Bu açılışta olay gelmedi" yazar; bu tek başına arıza sayılmaz, çünkü açık oturum olmayabilir.
- Yalnızca kaynak ve zaman bellekte tutulur. Proje adı, araç, komut ve yol gösterilmez, hiçbiri diske yazılmaz.
- Kullanıcının Claude ayarında `disableAllHooks` açıksa bu söylenir. Uygulama bu ayarı değiştirmez. Proje ve yönetici ayarları görülemez.
- `CLAUDE_CONFIG_DIR` ayarlıysa hook'lar oradaki `settings.json` dosyasına kurulur. Kaldırma hem orayı hem `~/.claude` klasörünü temizler.
- Hook kurma ve kaldırma tepsi menüsünde yer almaz, yalnızca Ayarlar'dadır. Kurulum programının komut satırı seçenekleri kalır.

## İlk tanışma
0.4.0.

- Açılışta Claude hook'ları yoksa ya da eksikse ve Antigravity bağlı değilse maskot bunu balonla söyler; tıklanınca Ayarlar açılır. Her sürümde bir kez çıkar. Ses, ortaya gelme ve video durdurma yoktur; gerçek uyarı balonun yerini alır.
- Hiçbir şey kendiliğinden kurulmaz.
- Ayarlar'da sürüm numarası ve sürümler sayfasını tarayıcıda açan düğme vardır. Yeni sürüm denetimi "Otomatik güncelleme" bölümündedir.
- Ses düzeyinin yanındaki düğme sesi bir kez çalar.

## Sevme
0.4.0. Sayılar elle denemede kesinleşecek.

- Uyarı yokken fare, tuşa basılmadan maskotun üstünde kısa sürede birkaç kez yön değiştirirse maskot gözlerini kapatır ve kalp çıkar. Üstünden bir kez geçmek sayılmaz. Ses çıkmaz.
- Dövme tepkisi sürüyorsa sevmek onu yatıştırır. Tıklama, sürükleme ve gelen uyarı sevmeyi hemen keser.
- Yavrular büyük maskot dövülünce birbirine sokulur, sevilince birlikte bir kez zıplar.
- Windows'ta animasyonlar kapalıysa yalnızca yüz ve kalp görünür, hareket oynamaz.

## Oturum kartı
0.4.0. Samet istedi (2026-12-26). İlk tasarımdaki "panel yok" kararını değiştirir.

- Fare maskotun üstünde yaklaşık yarım saniye kıpırdamadan durunca açılır. Gezdirmek sevme sayılır, kartı açmaz.
- Her satırda proje, durum ve süre yazar: `sbypass çalışıyor 4 dk`, `portfolyo onay bekliyor 1 dk`, `adisyon bitti`. Komut, araç içeriği ve yol gösterilmez.
- Sıra: cevap bekleyenler, görülmemiş biten ya da hata verenler, çalışanlar, kalanlar. Oturum yoksa "Açık oturum yok" yazar.
- Satıra tıklayınca o oturumun penceresi öne gelir ve uyarısı görülmüş sayılır. Penceresi bulunamayan satır tıklanamaz.
- Yalnızca sakinken ve balon varken açılır; sürüklerken, dövülürken, sevilirken, inerken ve maskot ortadayken açılmaz. Fare karttan ve maskottan ayrılınca kapanır. Kart açıkken maskot gezinmez.
- Kart yalnızca açıkken bilgi ister; hiçbir şey diske yazılmaz.

## Otomatik güncelleme
0.4.0. Samet istedi (2026-12-26).

- Uygulama her açılışta GitHub'daki son sürüme bakar. Yeni sürüm varsa arka planda indirir, sakin bir anda sessizce kurar, sonra yeniden açılır. İnternet yoksa ya da bir hata olursa sessiz geçer.
- Şunlardan biri varken kurmaz, bekler:
  - ekranda ya da gelmek üzere olan bir uyarı
  - susturma (süresi yeniden açılışta kaybolurdu)
  - deneme
  - ilk tanışma balonu
  - yaratığın durdurduğu, henüz devam etmeyen video
  - açık oturum kartı
  - maskot elde ya da bırakılalı 20 saniye olmamış (iniş ve yeni yerin kaydı)
  - açık ya da açılmakta olan ayarlar penceresi
  - son oturum bittiği için kapanmak üzere olan uygulama
- Koşullara kurulum programı başlamadan hemen önce bir kez daha bakılır; bu arada bir şey çıktıysa kurulumdan vazgeçilir ve yeniden beklenir. Bu son bakıştan uygulamanın kapanmasına kadar geçen kısa sürede gelen olay kaybolur.
- Beklerken **Otomatik güncelle** kapatılırsa inen paket atılır; yeniden açılırsa sonraki açılışta bakılır.
- Tauri'nin imzalı güncelleyicisi kullanılır: yalnızca Samet'in gizli anahtarıyla imzalanmış paket kurulur. Gizli anahtar depoya girmez. Kaybolursa kurulu uygulamalar bir daha kendiliğinden güncellenemez.
- Bir sürüm kurulamazsa aynı sürüm 24 saat boyunca yeniden denenmez; yoksa uygulama durmadan kapanıp açılırdı. Vazgeçilen kurulum deneme sayılmaz.
- GitHub'a sürüm dosyası isteğinden başka bir şey gönderilmez: oturum, proje ve ayar bilgisi gitmez. Sunucu yine yalnızca `127.0.0.1` dinler.
- Ayarlar'da **Otomatik güncelle** anahtarı, varsayılan açık. Kapalıyken uygulama internete hiç bağlanmaz. Ayar dosyası bozuksa ya da okunamıyorsa anahtar kapalı sayılır.
- 0.1.0'da güncelleyici yoktur; onu kullananlar 0.4.0'ı bir kez elle kurar.
- Hook'lar güncellemede değişmez. Yeni sürüm yeni hook isterse maskot bunu balonla söyler.
