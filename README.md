# Masaüstü Yaratığı

Claude Code onay ya da cevap beklediğinde veya işi bitirdiğinde, video izlerken dalan kullanıcıyı kademeli olarak uyaran Windows 11 uygulaması. Uygulama yalnızca `127.0.0.1:47831` adresini dinler ve dışarıya veri göndermez.

## Ne yapar
- Oturum yokken yaratık uyur, Claude çalışırken görev çubuğunun üstünde gezer.
- Onay, cevap ya da bitiş uyarısında balon çıkar ve aşağıdaki sıra izlenir.

| Süre | Tavır |
|---|---|
| 10 sn | Yürüyerek ortaya gelir, kısa ses |
| 15 sn | Sabırsızlanır, ayağını yere vurur |
| 20 sn | Kızarır, zıplar, sağa sola yürür |
| 30 sn | Kaşlarını çatar, videoyu durdurur, kısa ses |
| 40 sn | Küser, sırtını dönüp oturur, arada omzunun üstünden bakar |

- "İş bitti" uyarısında video durmaz, yaratık kaşlarını çatar ve kısa ses çıkarır.
- Oturumun penceresine dönünce ya da yaratığa tıklayınca uyarı kesilir. Yalnızca yaratığın durdurduğu video devam eder.

## Derleme ve kurulum
Gerekenler: Node.js, Rust ve Tauri 2'nin Windows ön koşulları (C++ derleme araçları, WebView2).

```
npm install
npm run tauri build
```

Kurulum dosyaları `src-tauri/target/release/bundle/` altında (`nsis` ve `msi`) oluşur. Birini çalıştır. İlk seferde Başlat menüsünden aç ve hook'ları kur.

## Hook'lar
Sistem tepsisindeki simgenin menüsünden:

- **Hook'ları kur:** `%USERPROFILE%\.claude\settings.json` dosyasına uygulamanın hook'larını ekler.
- **Hook'ları kaldır:** yalnızca bu uygulamanın hook'larını siler.

Diğer hook'lar ve ayarlar korunur. Dosya değişmeden önce yanına `settings.json.yedek-<tarih-saat>` adlı bir yedek alınır. Dosya geçerli JSON değilse (yorum satırı da buna dahil) dokunulmaz ve bildirimle hata gösterilir. Açık Claude Code oturumları değişikliği görmezse yeniden başlat.

Hook'lar kuruluyken uygulama, Claude Code oturumu açılınca ya da sürdürülünce kendiliğinden başlar. Tepsiden **Çık** yalnızca bir sonraki oturum açılana kadar geçerlidir. Uygulamayı yeni bir yere kurduysan ya da eski bir sürümden geçtiysen **Hook'ları kur**'u yeniden seç.

Uygulamayı kaldırmak hook'ları silmez; kaldırmadan önce menüden **Hook'ları kaldır**'ı seç.

## Maskot değiştirme
Claude maskotunun görselleri şu klasöre konur:

```
%APPDATA%\com.masaustuyaratigi.app\maskot\claude\
```

(Geliştirme derlemesinde projedeki `maskot/claude/` klasörü okunur.)

- Dosya adları: `sleep`, `work`, `wait`, `done`, `angry`, `sulk`. `angry` ya da `sulk` yoksa `wait` kullanılır.
- Biçimler: `.svg`, `.png` (512 × 512 px, şeffaf) ya da animasyonlu `.webp`.
- Diğer eksik durumlarda `work` görseli kullanılır. Klasör boşsa ya da yoksa yerleşik maskot Pıtır görünür.
- Zıplama, sallanma, `z`, `!` ve tik işaretlerini uygulama ekler; görselin içinde olmasın.

`maskot/claude/` klasörü depoda yoktur ve normal kurulum paketine girmez: oradaki karakterin hakları bu projeye ait değil.

## Bilinen sınırlar
- Yalnızca Windows 11 ve Claude Code (CLI ile masaüstü uygulamasının yerel oturumları). Bulut oturumları ve agy desteklenmiyor.
- Bazı oyunların özel tam ekran modunda yaratık görünmeyebilir.
- Yaratık yalnızca birincil ekranda durur.
- Oturumun penceresi bulunamazsa o pencereye dönmek algılanmaz; yaratığa tıklamak yalnızca uyarıyı susturur.
- Panel, geçmiş ve ayar ekranı yok.
