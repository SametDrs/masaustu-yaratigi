# Masaüstü Yaratığı 1. Aşama Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Claude Code onay beklediğinde ya da işi bitirdiğinde, video izleyen kullanıcıyı kademeli olarak uyaran masaüstü yaratığı.

**Architecture:** Claude Code'un http hook'ları olayları `127.0.0.1:47831` adresindeki Rust sunucusuna yollar. Saf bir durum makinesi oturumları ve dürtme kademesini hesaplar, arayüze tek bir `View` gönderir. Arayüz, monitörü kaplayan şeffaf ve tıklamayı geçiren bir penceredir; yaratığı çizer ve yürütür.

**Tech Stack:** Tauri 2, Rust, `windows` crate, `axum`, `serde`, TypeScript, Vite, Vitest, npm.

**Spec:** `docs/superpowers/specs/2026-12-24-masaustu-yaratigi-design.md`

## Global Constraints

- Windows 11. Kaynaklar: Claude Code CLI ve Claude masaüstü uygulamasının yerel Code oturumları. agy 2. aşamadır; veri tipinde `Agent::Claude | Agent::Agy` baştan bulunur.
- Kademeler: 0 sn balon, 20 sn ekran ortası ve kısa ses, 60 sn video duraklatma. "İş bitti" 60 sn kademesine geçmez.
- Boyut: görev çubuğunda 96 px, ortada 256 px.
- Sunucu yalnızca `127.0.0.1` dinler. Hook `timeout` değeri 2 saniyedir. Yanıt her zaman `200` ve `{}`; izin kararı asla dönmez.
- `~/.claude/settings.json`, Samet açıkça onaylamadan ve yedek alınmadan değişmez. Mevcut hook'lar korunur.
- `maskot/claude/` `.gitignore` içindedir; paylaşımdan önce hakları çözülmelidir. Varsayılan maskot bu klasördür; klasör yoksa Pıtır görünür.
- Panel, geçmiş, ayar ekranı ve otomatik başlatma yok.
- Commit mesajlarına yapay zekâ imzası eklenmez.

## Review Focus

1. Paralel araçlar: biri onay beklerken başka aracın `PostToolUse` olayı gelir. Bekleme silinmemeli. (Task 3)
2. `Stop` gelir ama `background_tasks` doludur. "Bitti" denmemeli. (Task 3)
3. Samet videoyu kendi durdurmuştur. Yaratık onu başlatmamalı. (Task 5)
4. Port doludur ya da uygulama iki kez açılır. İkinci kopya sessizce kapanmalı. (Task 4)
5. `settings.json` bozuk ya da yorumludur. Dosyaya dokunulmamalı, hata gösterilmeli. (Task 8)

---

### Task 1: Ekran ve video denemesi

**Files:**
- Create: `package.json`, `vite.config.ts`, `index.html`, `src/main.ts`, `src-tauri/` (Tauri 2 `vanilla-ts` şablonu), `.gitignore`
- Create: `docs/denemeler.md`

**Interfaces:**
- Produces: `main` etiketli pencere: şeffaf, çerçevesiz, hep üstte, odak almaz, görev çubuğunda görünmez, birincil monitörü kaplar, `set_ignore_cursor_events(true)`.

- [ ] **Step 1:** `git init` yap, şablonu kur. `.gitignore`: `node_modules/`, `dist/`, `src-tauri/target/`, `maskot/claude/`.
- [ ] **Step 2:** `maskotlar.html` içindeki Pıtır çiziminin `wait` hâlini `public/pitir/wait.svg` olarak çıkar ve pencerede göster. Geçici global kısayollar ekle: `Ctrl+Alt+P` çalan medya oturumunu `TryPauseAsync` ile durdurur, `Ctrl+Alt+R` aynı oturumu `TryPlayAsync` ile başlatır (`GlobalSystemMediaTransportControlsSessionManager`).
- [ ] **Step 3:** `npm run tauri dev` çalıştır. Samet ile dene: Chrome'da tam ekran YouTube açıkken yaratık görünüyor mu, alttaki sayfa tıklanıyor mu, video duruyor ve devam ediyor mu.
- [ ] **Step 4:** Sonuçları `docs/denemeler.md` dosyasına yaz. Yaratık görünmüyor ya da video durmuyorsa **dur**, tasarımı Samet ile değiştir.
- [ ] **Step 5:** Kısayolları kaldır, commit: `iskelet ve ekran denemesi`.

### Task 2: Hook denemesi

**Files:**
- Create: `spikes/hook-dinle.mjs`, `spikes/hook-settings.json`
- Create: `src-tauri/tests/fixtures/*.json`
- Modify: `docs/denemeler.md`

**Interfaces:**
- Produces: `hook-settings.json` içindeki hook bloğu (Task 8 kullanır) ve gerçek olay örnekleri (Task 3 kullanır).

- [ ] **Step 1:** `hook-dinle.mjs`, `127.0.0.1:47831/claude` adresine gelen her gövdeyi, zamanı ve bağlanan sürecin PID değerini yazar; `200` ve `{}` döner.
- [ ] **Step 2:** `hook-settings.json` şu olaylara `{"type":"http","url":"http://127.0.0.1:47831/claude","timeout":2}` ekler: `UserPromptSubmit`, `PermissionRequest`, `PreToolUse` (matcher `AskUserQuestion`), `PostToolUse`, `PostToolUseFailure`, `Stop`, `StopFailure`, `Interrupt`, `SessionEnd`.
- [ ] **Step 3:** CLI denemesi: boş bir klasörde `claude --settings <dosya>`. Masaüstü denemesi: aynı bloğu yalnızca o klasörün `.claude/settings.local.json` dosyasına koy ve klasörü Claude masaüstünde aç. Global ayara dokunma.
- [ ] **Step 4:** İkisinde de dene: normal bitiş, onay verme, onay reddi, Esc, soru, alt ajan, auto mode. Yanıtla: `PermissionRequest` geliyor mu; auto mode'da kendiliğinden onaylanan işte de geliyor mu; PID'den üst süreçlere çıkınca pencere bulunuyor mu; sunucu kapalıyken Claude Code ne gösteriyor.
- [ ] **Step 5:** Yanıtları `docs/denemeler.md` dosyasına yaz. Örnekleri fixture yap; yol, kullanıcı adı ve prompt metinlerini temizle. Bir varsayım tutmadıysa Task 3'ten önce planı düzelt.
- [ ] **Step 6:** Commit: `hook denemesi ve örnek olaylar`.

### Task 3: Oturum durumu ve dürtme kademesi

**Files:**
- Create: `src-tauri/src/event.rs`, `src-tauri/src/state.rs`
- Test: aynı dosyalarda `#[cfg(test)]`

**Interfaces:**
- Produces:
```rust
pub enum Agent { Claude, Agy }
pub enum Kind {
    Working,
    Waiting { tool: String, input: serde_json::Value },
    ToolDone { tool: String, input: serde_json::Value },
    Done { background: bool },
    Failed,
    Interrupted,
    Closed,
}
pub struct Event { pub agent: Agent, pub session: String, pub project: String, pub kind: Kind }
pub fn parse_claude(body: &[u8]) -> Option<Event>;

pub enum Mood { Sleep, Work, Wait, Done }
pub enum Stage { Calm, Bubble, Center, Pause }
pub struct View { pub agent: Agent, pub mood: Mood, pub stage: Stage, pub text: String, pub session: Option<String> }
impl State {
    pub fn new() -> Self;
    pub fn apply(&mut self, e: Event, now: Instant);
    pub fn seen(&mut self, session: &str);
    pub fn view(&self, now: Instant) -> View;
}
```
`View`, `Mood`, `Stage`, `Agent` serde ile küçük harfli metin olarak yazılır.

- [ ] **Step 1: Testleri yaz.** Zaman `now` ile verilir, `sleep` yok:
  - `parse_all_fixtures`: Task 2 örneklerinin hepsi beklenen `Kind` değerini verir; bilinmeyen olay ve bozuk JSON `None` döner.
  - `project_is_cwd_last_part`: `C:\\x\\sbypass` → `"sbypass"`.
  - `waiting_stages`: 0 sn `Bubble`, 19 sn `Bubble`, 20 sn `Center`, 59 sn `Center`, 60 sn `Pause`; metin `"sbypass: onay bekliyor"`.
  - `question_text`: `AskUserQuestion` için `"sbypass: sana soru sordu"`.
  - `done_never_pauses`: 600 sn sonra `Center`; 4 dakikalık iş için `"sbypass bitti, 4 dk"`, 60 sn altı için `"sbypass bitti"`.
  - `failed_text`: `"sbypass hata verdi"`; kademeleri `Done` ile aynı.
  - `parallel_tool_keeps_waiting`: `Bash` beklerken `Read` için `ToolDone` gelirse `Wait` sürer; aynı `tool` ve `input` ile gelirse `Work` olur.
  - `question_events_are_one_alert`: `AskUserQuestion` için `PreToolUse` ve ardından `PermissionRequest` tek uyarıdır, sayaç yeniden başlamaz.
  - `question_answer_clears_waiting`: `AskUserQuestion` için `ToolDone`, `input` farklı olsa da (`answers`, `annotations`) beklemeyi bitirir.
  - `repeated_done_is_ignored`: ikinci `Done` sayacı ve süreyi değiştirmez; görülmüş bitişi yeniden uyarıya çevirmez.
  - `background_stop_is_work`: `Done { background: true }` → `Work`, `Calm`.
  - `interrupt_is_calm` ve `closed_removes_session`: sonuç `Sleep`, `Calm`.
  - `seen_silences`: `seen` sonrası `Calm`; aynı oturumda yeni `Waiting` gelirse sayaç 0'dan başlar.
  - `waiting_beats_done`: iki oturumdan onay bekleyen görünür; iki bekleyenden eskisi görünür.
- [ ] **Step 2:** `cargo test --manifest-path src-tauri/Cargo.toml` → FAIL.
- [ ] **Step 3:** İki dosyayı yaz. `Interrupted` oturumu boşta bırakır; görülen `Done` da boşta sayılır.
- [ ] **Step 4:** Aynı komut → PASS.
- [ ] **Step 5:** Commit: `oturum durumu ve dürtme kademeleri`.

### Task 4: Yerel sunucu

**Files:**
- Create: `src-tauri/src/server.rs`

**Interfaces:**
- Consumes: `parse_claude`, `Event`
- Produces: `pub async fn serve(port: u16, tx: mpsc::Sender<(Event, Option<u32>)>) -> std::io::Result<()>`; `u32`, bağlanan sürecin PID değeridir (`GetExtendedTcpTable`). Port sabiti: `pub const PORT: u16 = 47831;`

- [ ] **Step 1: Testleri yaz:** `valid_event_is_forwarded`, `bad_json_returns_200_and_empty_object`, `origin_header_is_rejected` (tarayıcı sayfası sahte olay yollayamasın; `403`), `busy_port_returns_error`.
- [ ] **Step 2:** `cargo test server` → FAIL.
- [ ] **Step 3:** `POST /claude` yaz. Gövde sınırı 4 MB. Kanal doluysa olayı düşür, yanıtı bekletme.
- [ ] **Step 4:** `cargo test server` → PASS.
- [ ] **Step 5:** Commit: `yerel hook sunucusu`.

### Task 5: Video ve pencere

**Files:**
- Create: `src-tauri/src/media.rs`, `src-tauri/src/window.rs`

**Interfaces:**
- Produces:
```rust
pub trait Player { fn playing(&self) -> Vec<String>; fn pause(&self, id: &str) -> bool; fn play(&self, id: &str) -> bool; }
pub struct Media<P: Player> { /* duraklatılan kimlikler */ }
impl<P: Player> Media<P> { pub fn pause_all(&mut self); pub fn resume(&mut self); }
pub fn window_of(pid: u32) -> Option<isize>;   // üst süreçlere çıkar, görünür ilk pencere
pub fn foreground() -> isize;
pub fn focus(hwnd: isize) -> bool;
pub fn fullscreen() -> bool;   // öndeki pencere monitörünü tam kaplıyor; masaüstü, kabuk ve kendi penceremiz sayılmaz
```

- [ ] **Step 1: Sahte `Player` ile testler:** `resumes_only_what_it_paused`, `nothing_playing_does_nothing`, `pause_twice_resumes_once`, `failed_pause_is_not_resumed`.
- [ ] **Step 2:** `cargo test media` → FAIL.
- [ ] **Step 3:** `Media` ve Windows `Player` uygulamasını yaz. `window.rs` için Task 2'de çalışan yolu kullan; pencere bulunamazsa `None`. Konsol kabukları (`powershell.exe`, `pwsh.exe`, `cmd.exe`, `bash.exe`, `conhost.exe`) pencere sahibi sayılmaz; `claude.exe` ← `powershell.exe` ← `warp.exe` zincirinde sonuç Warp penceresidir. `explorer.exe` hiçbir zaman seçilmez.
- [ ] **Step 4:** `cargo test media` → PASS.
- [ ] **Step 5:** Commit: `video duraklatma ve pencere bulma`.

### Task 6: Yaratık ve yürüme

**Files:**
- Create: `src/motion.ts`, `src/mascot.ts`, `src/style.css`, `public/pitir/{sleep,work,wait,done}.svg`
- Modify: `src/main.ts`, `index.html`
- Test: `src/motion.test.ts`

**Interfaces:**
- Consumes: Tauri olayı `view`: `{ view: View, visible: boolean }`
- Produces:
```ts
type Pose = { x: number; y: number; size: number; tilt: number };
function step(from: Pose, target: Pose, gait: 'walk' | 'float', dtMs: number): Pose;
function mascotUrl(agent: 'claude' | 'agy', mood: 'sleep' | 'work' | 'wait' | 'done'): Promise<string>;
```
Arayüz, yaratığın fiziksel piksel dikdörtgenini `hitbox` komutuyla bildirir; tıklanınca `clicked` komutunu çağırır.

- [ ] **Step 1: Testleri yaz:** `reaches_center_without_jump` (16 ms adımda konum farkı en çok 30 px, sonunda boyut 256), `turns_back_midway` (hedef değişince sıçrama yok), `returns_to_96`, `float_path_is_curved`, `tilts_toward_direction`, `hides_below_bottom_edge` (`visible` false olunca hedef ekranın alt kenarının dışıdır), `enters_from_bottom_edge`.
- [ ] **Step 2:** `npx vitest run` → FAIL.
- [ ] **Step 3:** `step` yaz. Yolculuk yaklaşık 2 sn sürer. `prefers-reduced-motion` açıksa yürüme yerine 300 ms yumuşak geçiş.
- [ ] **Step 4:** Görünümü yaz: Pıtır çizimlerini `maskotlar.html` dosyasından SVG'ye çıkar; balon, `z`, `!`, tik ve durum hareketlerini ekle. `mascotUrl` sırası: istenen durum, aynı klasörde `work`, sonra Pıtır; uzantı sırası `svg`, `png`, `webp`. Balon metni `textContent` ile yazılır.
- [ ] **Step 5:** `Center` hedefe varınca cama vurma hareketi ve WebAudio ile 150 ms'lik iki kısa vuruş sesi çal; aynı uyarıda bir kez.
- [ ] **Step 6:** `npx vitest run` → PASS. Commit: `yaratık görünümü ve yürüme animasyonu`.

### Task 7: Parçaları bağlama

**Files:**
- Create: `src-tauri/src/app.rs`
- Modify: `src-tauri/src/main.rs`, `src-tauri/tauri.conf.json`

**Interfaces:**
- Consumes: Task 3, 4, 5, 6 arayüzleri
- Produces: çalışan uygulama; sistem tepsisinde `Hook'ları kur`, `Hook'ları kaldır`, `Çık`.

- [ ] **Step 1: Test yaz:** `fn actions(prev: &View, next: &View, focused: bool) -> Vec<Action>`, `enum Action { PauseVideo, ResumeVideo, MarkSeen }`:
  - `Pause` kademesine geçiş → bir kez `PauseVideo`
  - `Pause` kademesinden çıkış → `ResumeVideo`
  - oturum penceresi öndeyken `Calm` dışı kademe → `MarkSeen`
  - `fn visible(view: &View, fullscreen: bool) -> bool`: tam ekranda `Calm` → `false`; tam ekranda `Bubble`, `Center`, `Pause` → `true`; tam ekran değilken her zaman `true`
- [ ] **Step 2:** `cargo test app` → FAIL; yaz; → PASS.
- [ ] **Step 3:** 250 ms döngü: olayları uygula, `actions` çalıştır, `View` ya da görünürlük değiştiyse `view` olayını `{ view, visible }` olarak yayınla. Tam ekran durumu en az 500 ms aynı kalmadan görünürlük değişmez; uyarı gelince hemen görünür. Pencere kimliği oturumla birlikte saklanır. Pencere bulunamadıysa odak kontrolü atlanır, tıklama yalnızca susturur.
- [ ] **Step 4:** İmleci 33 ms'de bir yokla; `hitbox` içindeyse tıklamayı al, dışındaysa geçir. `clicked`: `seen`, video devam, pencereyi öne getir.
- [ ] **Step 5:** `tauri-plugin-single-instance` ekle. Port başka programdaysa tepsi bildirimi göster ve kapan. Çıkışta duraklatılan videoyu devam ettir.
- [ ] **Step 6:** `spikes/hook-settings.json` ile gerçek bir CLI oturumunda dört durumu doğrula. Commit: `uygulama akışı`.

### Task 8: Hook kurulumu ve son deneme

**Files:**
- Create: `src-tauri/src/install.rs`, `README.md`
- Modify: `src-tauri/src/app.rs`

**Interfaces:**
- Produces: `pub fn add_hooks(json: &str) -> Result<String, String>`, `pub fn remove_hooks(json: &str) -> Result<String, String>`

- [ ] **Step 1: Testleri yaz:** `keeps_existing_hooks`, `adding_twice_changes_nothing`, `remove_restores_original`, `invalid_json_is_error`, `keeps_key_order`.
- [ ] **Step 2:** `cargo test install` → FAIL; yaz (`serde_json` `preserve_order`; bizim hook'lar URL ile tanınır); → PASS.
- [ ] **Step 3:** Tepsi eylemi: önce `settings.json.yedek-<tarih>` oluştur, sonra geçici dosyaya yazıp yer değiştir. Hata olursa asıl dosya aynı kalır.
- [ ] **Step 4:** Samet'e eklenecek satırları göster ve **onay iste**. Onaydan sonra kur.
- [ ] **Step 5:** Samet ile parça parça dene, her adımda 3-4 madde: tam ekran video + onay (0, 20, 60 sn), iş bitti, terminale dönünce video devam, masaüstü uygulaması, yaratığa tıklama, uygulama kapalıyken Claude Code.
- [ ] **Step 6:** `README.md`: kurulum, kaldırma, maskot değiştirme, `maskot/claude/` hakları notu. `npm run tauri build` → hatasız. Commit: `hook kurulumu ve belgeler`.
