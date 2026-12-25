# Masaüstü Yaratığı

Claude Code (deneysel olarak Antigravity de) onay beklediğinde ya da işi bitirdiğinde, video izleyen kullanıcıyı kademeli olarak uyaran Windows 11 uygulaması. Tauri 2, Rust, TypeScript, Vite.

## Belgeler
- Tasarım: `docs/superpowers/specs/2026-12-24-masaustu-yaratigi-design.md`
- 1. aşama planı: `docs/superpowers/plans/2026-12-25-asama-1-claude-code.md`
- 0.2.0 planı: `docs/superpowers/plans/2026-12-25-sonraki-surum.md`
- 0.3.0 planı: `docs/superpowers/plans/2026-12-25-surum-0.3.0.md`
- 0.4.0 planı: `docs/superpowers/plans/2026-12-25-surum-0.4.0.md`
- Deneme sonuçları: `docs/denemeler.md`

Davranış değişirse önce tasarımı güncelle. Ana kaynak Claude Code'dur (CLI ve masaüstü); agy kaynağı deneyseldir ve Claude Code'un davranışını değiştirmez.

## Komutlar
- Çalıştır: `npm run tauri dev`
- Arayüz derlemesi: `npm run build`
- Rust testleri: `cargo test --manifest-path src-tauri/Cargo.toml`
- Arayüz testleri: `npx vitest run`

Paket yöneticisi npm'dir.

## Değişmez kurallar
- `~/.claude/settings.json` ve `~/.gemini` ayarlarına kullanıcı onayı ve yedek olmadan dokunma. Mevcut hook'ları koru.
- Sunucunun hook yanıtı her zaman `200` ve `{}` olur; agy ileticisi hiçbir şey yazdırmaz ve `0` ile çıkar. İzin kararı asla dönme.
- Sunucu yalnızca `127.0.0.1` dinler. Dışarıya veri gönderme.
- Yalnızca uygulamanın duraklattığı videoyu devam ettir.
- Pencere odak çalmaz ve yaratık dışında tıklamayı geçirir.
- Test örneklerine gerçek prompt, kullanıcı adı ya da yol koyma.

## Maskotlar
- Durum dosyaları: `sleep`, `work`, `wait`, `done`, `angry`, `sulk`. Pıtır ve Havai'de ayrıca `failed` vardır; kendi eklenen maskotta hata için `wait` kullanılır.
- Maskot ayarlar penceresinden seçilir. Seçim yoksa Claude için varsayılan `maskot/claude/` klasörüdür; yoksa Pıtır görünür. Gösterilen uyarı ya da iş agy'ninse Havai görünür.
- `maskot/claude/` git'e girmez ve normal pakete gömülmez: karakterin hakları Anthropic'te.
- Samet'in kendi kurulumu istisna (kararı, 2026-12-25): `npm run tauri build -- --config src-tauri/tauri.kisisel.conf.json` maskotu pakete ekler. Bu paket başkasına verilmez.

## Çalışma biçimi
- Kullanıcıyla Türkçe ve kısa konuş.
- Elle denemede her adımda 3-4 madde ver, cevaba göre ilerle.
- Commit mesajları kısa ve Türkçe olur, yapay zekâ imzası eklenmez.
