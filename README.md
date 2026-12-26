# Masaüstü Yaratığı

Claude Code (deneysel olarak Antigravity de) onay ya da cevap beklediğinde veya işi bitirdiğinde, video izlerken dalan kullanıcıyı kademeli olarak uyaran Windows 11 uygulaması. Uygulama yalnızca `127.0.0.1:47831` adresini dinler; oturum, proje ve ayar bilgilerin bilgisayarından çıkmaz. İnternete yalnızca yeni sürüm için, GitHub'a bağlanır; bunu [Ayarlar'dan kapatabilirsin](#güncelleme).

![Pıtır onay beklendiğini haber veriyor: balon çıkıyor, ortaya yürüyor, kızarıyor ve yerine dönüyor](docs/tanitim.gif)

## Ne yapar
- Oturum yokken yaratık uyur, Claude çalışırken görev çubuğunun üstünde gezer. Pıtır ve Havai çalışırken laptop tutar.
- Onay, cevap ya da bitiş uyarısında balon çıkar ve aşağıdaki sıra izlenir.

| Süre | Tavır |
|---|---|
| 10 sn | Yürüyerek ortaya gelir, kısa ses |
| 15 sn | Sabırsızlanır, ayağını yere vurur |
| 20 sn | Kızarır, zıplar, sağa sola yürür |
| 30 sn | Kaşlarını çatar, videoyu durdurur, kısa ses |
| 40 sn | Küser, sırtını dönüp oturur, arada omzunun üstünden bakar |

- "İş bitti" uyarısında video durmaz, yaratık kaşlarını çatar ve kısa ses çıkarır.
- Oturumun penceresine dönünce ya da yaratığa tıklayınca uyarı kesilir. Yaratığın durdurduğu video, cevap verince ya da videoya dönünce devam eder; senin durdurduğuna dokunmaz.
- Balondaki işaret ne olduğunu söyler: `!` onay, `?` soru, kırmızı `×` hata. Bekleyen başka oturum varsa sayısı `(+1)` gibi yazılır.
- 30 saniyeden kısa süren işin "bitti" uyarısı yalnızca balondur.
- Dalmadıysan rahatsız etmez: video oynamıyorsa ve bilgisayarı kullanıyorsan ya da terminal zaten ekranda görünüyorsa bir süre yalnızca balon çıkar.
- Uyarı, oynayan videonun olduğu ekranda çıkar; video yoksa yaşadığı ekranda.
- Mikrofon kullanılırken ses çıkarmaz. Bilgisayar kilitliyken süreler bekler.
- Çalışan her alt ajan için arkasında küçük bir yavru yürür, iş bitince zıplayıp kaybolur.
- Uyarı yokken art arda tıklarsan canı yanar, sürdürürsen kaçar. 4 saniye dokunmazsan sakinleşir.
- Hızla savurup bırakırsan uçar, yan ekrana da geçebilir; bkz. [Sürükleme ve fırlatma](#sürükleme-ve-fırlatma).
- Arada konuşur: uyurken 8-15 dakikada bir uyanır; vurulunca, sallanınca ve fırlatılınca da bir şey söyler. Susturulmuşken ya da uyarı varken konuşmaz.
- Fareyi tıklamadan üstünde birkaç kez gezdirirsen gözlerini kapatır, kalp çıkar; canı yanmışsa yatışır.
- Fareyi üstünde yarım saniye kıpırdatmadan tutarsan [oturum kartı](#oturum-kartı) açılır.

## Denemek için
1. [Son sürümden](https://github.com/SametDrs/masaustu-yaratigi/releases/latest) `masaustu-yaratigi-setup.exe` dosyasını indirip çalıştır. İmzasız olduğu için Windows uyarabilir: **Ek bilgi**, sonra **Yine de çalıştır**.
2. Hook sorusuna **Evet** de.
3. Yeni bir Claude Code oturumu aç. Yaratık sağ altta belirir, Claude çalışırken gezer.
4. Claude'a onay isteyecek bir iş ver ve başka bir pencereye geç. Önce balon çıkar, 10 saniye sonra yaratık ortaya yürür. Beklemeden görmek için **Ayarlar > Dene**.
5. Kaldırmak için Windows'ta **Ayarlar > Uygulamalar > Yüklü uygulamalar**'dan `masaustu-yaratigi` uygulamasını kaldır; hook'lar da silinir.

## Derleme ve kurulum
Gerekenler: Node.js, Rust ve Tauri 2'nin Windows ön koşulları (C++ derleme araçları, WebView2).

```
npm install
npm run tauri build
```

Kurulum dosyası `src-tauri/target/release/bundle/nsis/` altında oluşur. Kurulum sonunda hook'ların eklenip eklenmeyeceğini sorar; onaylamazsan sonradan **Ayarlar > Claude bağlantısı** bölümünden kurabilirsin.

## Hook'lar
Hook'lar yoksa ya da eksikse ve Antigravity bağlı değilse yaratık bunu her sürümde bir kez balonla söyler; tıklarsan Ayarlar açılır. Hiçbir şey kendiliğinden kurulmaz.

Sistem tepsisindeki simgenin menüsünden **Ayarlar**'ı aç. **Claude bağlantısı** satırında:

- **Kur:** `%USERPROFILE%\.claude\settings.json` dosyasına uygulamanın hook'larını ekler. `CLAUDE_CONFIG_DIR` ayarlıysa o klasördeki `settings.json` kullanılır.
- **Kaldır:** yalnızca bu uygulamanın hook'larını siler. `CLAUDE_CONFIG_DIR` ayarlıysa iki dosyayı da temizler.

Aynı satır son olayın ne kadar önce geldiğini gösterir. "Bu açılışta olay gelmedi" tek başına arıza değildir, açık oturum olmayabilir. Claude ayarındaki `disableAllHooks` hook'ları kapatıyorsa bunu da söyler; bu ayarı değiştirmez, proje ve yönetici ayarlarını göremez.

Diğer hook'lar ve ayarlar korunur. Dosya değişmeden önce yanına `settings.json.yedek-<tarih-saat>` adlı bir yedek alınır. Dosya geçerli JSON değilse (yorum satırı da buna dahil) dokunulmaz ve hata gösterilir. Açık Claude Code oturumları değişikliği görmezse yeniden başlat.

Hook'lar kuruluyken uygulama, Claude Code oturumu açılınca ya da sürdürülünce kendiliğinden başlar, son oturum da kapanınca birkaç saniye içinde kapanır. Görmediğin bir "bitti" uyarısı varsa sen görene kadar bekler. Uygulama kapalıyken hook'lar sessizce geçer, sohbette hata göstermez. Tepsiden **Çık** yalnızca bir sonraki oturum açılana kadar geçerlidir. Uygulamayı yeni bir yere kurduysan ya da eski bir sürümden geçtiysen **Ayarlar > Claude bağlantısı** satırındaki **Yeniden kur** düğmesine bas. Bunu yapmazsan eski hook'lar uygulama kapalıyken sohbette hata göstermeye devam eder, 0.1.0'dan geçenlerde alt ajan yavruları da görünmez.

Uygulamayı kaldırmak hook'ları da siler.

## Antigravity (deneysel)
**Ayarlar > Antigravity bağlantısı > Kur** ile `~/.gemini/config/hooks.json` dosyasına uygulamanın hook'ları eklenir. Dosyadan önce yedek alınır, başka hook'lara dokunulmaz. Uyarı Antigravity'den gelirse ekranda Havai görünür.

| Durum | `agy` CLI | Masaüstü uygulaması |
|---|---|---|
| Çalışıyor, bitti, soru soruyor | Var | Olmalı, denenmedi |
| Onay bekliyor | **Ayarlar**'daki ayrı anahtarla | Algılanamaz |
| Hata | Var, ama süre aşımı gibi bazı hatalar bildirilmiyor | Aynı |

- Onay anahtarı `agy`'nin durum satırını kullanır. Kendi durum satırın varsa ona dokunmaz ve açılmaz. Durum satırı bildirimleri birbirini geçerse, nadiren, verilmiş bir onay bir sonraki olaya kadar yeniden görünebilir.
- İstem metni, araç içeriği ve e-posta uygulamaya gönderilmez, saklanmaz.
- Yönetici olarak açılmış `agy` görünmeyebilir.
- Hiçbir izin kararı vermez. Uygulama kapalıyken `agy` beklemeden devam eder.
- Alt ajan yavruları Antigravity'de yoktur. Claude Code'un başlattığı `agy` ayrıca uyarı vermez.
- Her hook'ta kısa bir konsol penceresi yanıp sönebilir; bu Antigravity'nin Windows'taki bilinen bir sorunudur.

## Ayarlar
Tepsi simgesinin menüsünden **Ayarlar**'ı aç. Değişiklikler hemen uygulanır.

- **Maskot:** Claude (seçim yapmadıysan bu görünür), Pıtır, Havai ya da kendi eklediğin. **+ Ekle** ile SVG, PNG ya da WebP seçersin (dosya başına en çok 5 MB). Bir görsel yeter; istersen uyku, çalışma, bekleme, bitiş, kızgın ve küs için ayrı görsel verebilirsin. Zıplama, sallanma, `z`, `!` ve tik işaretlerini uygulama ekler.
- **Ses:** aç, kapat, düzeyini ayarla. **Dinle** uyarı sesini bir kez çalar.
- **Videoyu durdur:** kapalıysa yaratık videoya hiç dokunmaz.
- **Sabır:** Sakin'de tablodaki süreler iki katına çıkar, Aceleci'de yarıya iner.
- **Kısayol:** `Ctrl+Alt+Y` yaratığa tıklamakla aynıdır: uyarıyı susturur, oturumun penceresini öne getirir. Uyarı yokken yeniden basınca 10 dakika içinde geldiğin pencereye, örneğin videoya döner. Türkçe klavyede `AltGr+Y` de aynı işi görür.
- **Dalmadıysam bekle:** bilgisayarı kullanırken en çok 2 dakika, terminal görünürken 30 saniye yalnızca balon çıkarır. Yalnızca son klavye ya da fare hareketinin zamanına bakar, ne yazdığını okumaz.
- **Alt ajan yavruları:** en çok kaç yavru görüneceği. Kapalı, 2, 4, 8 ya da Sınırsız; varsayılan 4. Fazlası `+3` gibi sayıyla yazılır.
- **Hareket alanı:** görev çubuğunda gezeceği aralık, yüzdeyle. %0-%100 seçilirse ekranın bir ucundan öbürüne gider.
- **Konum:** sürüklediğin yaratığı birincil ekrandaki ilk yerine döndürür.
- **Claude bağlantısı:** hook'ların durumunu gösterir, kurar ya da kaldırır.
- **Dene:** bütün tavırları yaklaşık 12 saniyede oynatır, videoya dokunmaz. Yaratığa tıklamak ya da gerçek bir uyarı denemeyi bitirir.
- **Otomatik güncelle:** varsayılan açık, bkz. [Güncelleme](#güncelleme). Kapalıyken uygulama internete hiç bağlanmaz.
- **Sürüm:** kurulu sürümü gösterir. **Sürümler sayfası** GitHub sayfasını tarayıcıda açar.

`%APPDATA%\com.masaustuyaratigi.app\maskot\claude\` klasöründe `work`, `wait` gibi adlarla kendi görsellerin varsa listede **Claude** yerine **Benim** olarak onlar görünür (geliştirme derlemesinde yalnızca projedeki `maskot/claude/` okunur).

## Oturum kartı
Fareyi yaratığın üstünde kıpırdatmadan tutunca açık oturumların listesi çıkar. Her satırda proje, durum ve süre yazar: `portfolyo onay bekliyor 1 dk`, `sbypass çalışıyor 4 dk`. Cevap bekleyenler en üsttedir. Satıra tıklayınca o oturumun penceresi öne gelir; penceresi bulunamayan satır tıklanamaz. Fareyi çekince kart kapanır.

## Güncelleme
Uygulama her açılışta GitHub'daki son sürüme bakar. Yenisi varsa arka planda indirir, sakin bir anda sessizce kurup yeniden açılır. Uyarı, susturma, deneme, ilk tanışma balonu, açık oturum kartı ya da ayarlar penceresi varken, video yaratık yüzünden dururken, yaratık elindeyken ve bıraktıktan sonraki 20 saniyede kurmaz, bekler. Yalnızca bu projenin anahtarıyla imzalanmış paketi kurar. Kurulamayan sürümü 24 saat geçmeden yeniden denemez. İnternet yoksa sessizce geçer. Hook'ların değişmez.

GitHub'a dosya isteğinden başka bir şey gönderilmez. **Ayarlar > Otomatik güncelle** kapalıysa hiç bağlanmaz; ayar dosyası bozuksa ya da okunamıyorsa da bağlanmaz. Beklerken kapatırsan inen paket atılır; yeniden açarsan sonraki açılışta bakar. 0.1.0'da bu özellik yoktur; yeni sürümü bir kez elle kurman gerekir.

## Susturma
Tepsi menüsünde **5 dakika sustur** ve **30 dakika sustur**. Bu sürede balon, ses ve video durdurma yoktur. Süre bitince kendiliğinden açılır; **Susturmayı bitir** ile erken de açabilirsin. Hâlâ bekleyen uyarılar balondan başlar.

## Sürükleme ve fırlatma
Yaratığı farenin sol tuşuyla tutup istediğin yere bırak. Havada kalmaz: paraşütle, hafif sallanarak tam altındaki görev çubuğuna iner; yeni yeri orası olur ve hatırlanır. Çok alçaktan bırakırsan paraşütsüz düşer. İnerken yeniden tutabilirsin. Sürüklemek tıklama sayılmaz. Esc sürüklemeden vazgeçirir.

Hızla savurup bırakırsan elinin hızıyla uçar, paraşütü vardığı yerde açılır. Yanda başka ekran yoksa kenardan seker. Yan ekrana fırlatabilir ya da elinle taşıyabilirsin; indiği ekranda yaşamaya devam eder, uygulama yeniden açılınca da oradadır. O ekran çıkarılırsa birincil ekrana gelir, takılınca geri döner. Windows'ta animasyonlar kapalıysa fırlatma yoktur.

## Bilinen sınırlar
- Yalnızca Windows 11 ve Claude Code (CLI ile masaüstü uygulamasının yerel oturumları). Bulut oturumları desteklenmiyor. Antigravity desteği deneyseldir.
- Bazı oyunların özel tam ekran modunda yaratık görünmeyebilir.
- Hangi ekranda olursa olsun öndeki pencere tam ekransa, uyarı gelene kadar yaratık gizlenir.
- Uyarı, yaratık başka ekranda yaşasa da videonun olduğu ekranda çıkar; bitince yaratık kendi ekranına döner.
- Ekranlar arası geçiş yan yana duran ekranlarda fırlatarak olur; üst üste duranlarda elle taşıman gerekir.
- Oturumun penceresi bulunamazsa o pencereye dönmek algılanmaz; yaratığa tıklamak yalnızca uyarıyı susturur.
- Geçmiş tutulmaz; oturum kartı yalnızca açık oturumları gösterir.

## Lisans
[MIT](LICENSE). `maskot/claude/` içindeki görseller bu lisansın dışındadır: Claude Code karakterini gösterirler, karakterin hakları Anthropic'indir. Bu proje Anthropic'in değildir ve onun tarafından desteklenmez.
