# Masaüstü Yaratığı

Claude Code (deneysel olarak Antigravity de) onay beklediğinde ya da işi bitirdiğinde, video izleyen kullanıcıyı kademeli olarak uyaran Windows 11 uygulaması. Tauri 2, Rust, TypeScript, Vite.

## Belgeler
- Tasarım: `docs/superpowers/specs/2026-12-24-masaustu-yaratigi-design.md`
- 1. aşama planı: `docs/superpowers/plans/2026-12-25-asama-1-claude-code.md`
- 0.2.0 planı: `docs/superpowers/plans/2026-12-25-sonraki-surum.md`
- 0.3.0 planı: `docs/superpowers/plans/2026-12-25-surum-0.3.0.md`
- 0.4.0 planı: `docs/superpowers/plans/2026-12-25-surum-0.4.0.md`
- 0.4.0 ek planı: `docs/superpowers/plans/2026-12-26-surum-0.4.0-ek.md`
- 0.5.0 planı: `docs/superpowers/plans/2026-12-26-surum-0.5.0.md`
- Deneme sonuçları: `docs/denemeler.md`

Davranış değişirse önce tasarımı güncelle. Ana kaynak Claude Code'dur (CLI ve masaüstü); agy kaynağı deneyseldir ve Claude Code'un davranışını değiştirmez.

## Komutlar
- Çalıştır: `npm run tauri dev`
- Arayüz derlemesi: `npm run build`
- Rust testleri: `cargo test --manifest-path src-tauri/Cargo.toml`
- Arayüz testleri: `npx vitest run`
- Güncelleme denemesi (yalnızca geliştirme derlemesi): `YARATIK_GUNCELLEME=<latest.json adresi>`; değişken yoksa güncellemeye bakılmaz.

Paket yöneticisi npm'dir.

### Yayın
1. Sürümü `tauri.conf.json`, `package.json` ve `Cargo.toml` içinde yükselt.
2. `TAURI_SIGNING_PRIVATE_KEY` (gizli anahtar dosyasının yolu) ve `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` ortam değişkenleriyle: `npm run tauri build -- --config src-tauri/tauri.yayin.conf.json`
3. `node araclar/yayin.mjs "sürüm notu"` paketi ve imzayı denetler, `src-tauri/target/release/bundle/yayin/` altına `latest.json` ve `masaustu-yaratigi-setup.exe` yazar; hiçbir şey yayınlamaz.
4. İki dosyayı da `v<sürüm>` etiketli GitHub yayınına ekle. Ön sürüm (pre-release) güncelleyiciye görünmez.

Gizli anahtar ve parolası depoya, belgeye ya da çıktıya yazılmaz.

## Değişmez kurallar
- `~/.claude/settings.json` ve `~/.gemini` ayarlarına kullanıcı onayı ve yedek olmadan dokunma. Mevcut hook'ları koru.
- Sunucunun hook yanıtı her zaman `200` ve `{}` olur; iletici (`relay.rs`, Claude ve agy) hiçbir şey yazdırmaz ve `0` ile çıkar. İzin kararı asla dönme.
- Sunucu yalnızca `127.0.0.1` dinler. Dışarıya veri gönderme. Tek istisna güncelleme denetimi (`update.rs`): GitHub'dan yalnızca dosya ister, bilgi göndermez; **Otomatik güncelle** kapalıyken hiç bağlanmaz.
- Yalnızca uygulamanın duraklattığı videoyu devam ettir.
- Pencere odak çalmaz ve yaratık dışında tıklamayı geçirir.
- Test örneklerine gerçek prompt, kullanıcı adı ya da yol koyma.
- Commit mesajları kısa ve Türkçe olur.

## Maskotlar
- Durum dosyaları: `sleep`, `work`, `wait`, `done`, `angry`, `sulk`. Pıtır ve Havai'de ayrıca `failed` vardır; kendi eklenen maskotta hata için `wait` kullanılır.
- Maskot ayarlar penceresinden seçilir. Seçim yoksa Claude için varsayılan `maskot/claude/` klasörüdür; yoksa Pıtır görünür. Gösterilen uyarı ya da iş agy'ninse Havai görünür.
- `maskot/claude/` depoda ve pakettedir, listede **Claude** adıyla görünür. MIT lisansının dışındadır: karakterin hakları Anthropic'te. Veri klasöründeki `maskot/claude/` onun yerine geçer ve **Benim** adını alır.
