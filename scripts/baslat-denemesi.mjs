// `--baslat`, `--hook-kur` ve `--hook-kaldir` denemesi, derlenmiş debug exe ile:
//   npm run build
//   cargo build --manifest-path src-tauri/Cargo.toml --features tauri/custom-protocol
//   node scripts/baslat-denemesi.mjs
// Yaratık zaten çalışıyorsa hiçbir şeye dokunmadan çıkar.
import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { connect } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { setTimeout as sleep } from 'node:timers/promises';
import { fileURLToPath } from 'node:url';

const exe = fileURLToPath(new URL('../src-tauri/target/debug/masaustu-yaratigi.exe', import.meta.url));
const port = 47999;

const processes = () =>
  execFileSync('powershell', ['-NoProfile', '-Command',
    "Get-Process masaustu-yaratigi -ErrorAction SilentlyContinue | ForEach-Object { '{0}|{1}' -f $_.Id, $_.Path }; exit 0",
  ], { encoding: 'utf8' })
    .split(/\r?\n/)
    .filter(Boolean)
    .map((line) => ({ pid: Number(line.split('|')[0]), path: line.split('|')[1] }));
const ours = () => processes().filter((p) => p.path.toLowerCase() === exe.toLowerCase()).map((p) => p.pid);

/** Çıktıyı borudan okur; `close` ancak süreç bitip borular kapanınca (EOF) gelir. */
const run = (arg, env = {}) =>
  new Promise((resolve, reject) => {
    const start = performance.now();
    const child = spawn(exe, [arg], { env: { ...process.env, YARATIK_PORT: String(port), ...env } });
    let out = '';
    let err = '';
    child.stdout.on('data', (data) => (out += data));
    child.stderr.on('data', (data) => (err += data));
    const timer = setTimeout(() => reject(new Error(`${arg}: boru 10 sn içinde kapanmadı`)), 10_000);
    child.on('error', reject);
    child.on('close', (code) => {
      clearTimeout(timer);
      resolve({ code, out, err, ms: Math.round(performance.now() - start) });
    });
    child.stdin.end();
  });

const listening = () =>
  new Promise((resolve) => {
    const socket = connect(port, '127.0.0.1');
    socket.on('connect', () => (socket.destroy(), resolve(true)));
    socket.on('error', () => resolve(false));
  });

const quiet = ({ code, out, err, ms }) => {
  assert.deepEqual({ code, out, err }, { code: 0, out: '', err: '' });
  assert.ok(ms < 3000, `${ms} ms`);
  return ms;
};

if (processes().length) {
  console.error('Yaratık zaten çalışıyor; durdurulmadı, deneme yapılmadı.');
  process.exit(1);
}

const home = mkdtempSync(join(tmpdir(), 'yaratik-'));
try {
  // Aynı anda açılan iki oturum.
  const first = (await Promise.all([run('--baslat'), run('--baslat')])).map(quiet);
  await sleep(4000);
  const started = ours();
  assert.equal(started.length, 1, `çalışan süreç: ${started.length}`);
  assert.ok(await listening(), 'port dinlenmiyor');
  console.log(`boru EOF, yaratık çalışıyor: ${first.join(' ve ')} ms`);

  console.log(`zaten çalışırken: ${quiet(await run('--baslat'))} ms`);
  assert.deepEqual(ours(), started);

  // Boş olan ayarsız sayılır; geliştiricinin kendi Claude klasörüne dokunulmasın.
  const env = { USERPROFILE: home, CLAUDE_CONFIG_DIR: '' };
  const settings = join(home, '.claude', 'settings.json');
  const read = () => JSON.parse(readFileSync(settings, 'utf8'));
  quiet(await run('--hook-kur', env));
  assert.equal(read().hooks.SessionStart[0].hooks[0].command.toLowerCase(), exe.toLowerCase());
  assert.equal(Object.keys(read().hooks).length, 10);
  quiet(await run('--hook-kaldir', env));
  assert.deepEqual(read(), {});
  mkdirSync(join(home, '.claude'), { recursive: true });
  writeFileSync(settings, '{ bozuk');
  const bad = await run('--hook-kur', env);
  assert.equal(bad.code, 1);
  assert.match(bad.err, /JSON/);
  assert.equal(readFileSync(settings, 'utf8'), '{ bozuk');
  assert.deepEqual(ours(), started);
  console.log('--hook-kur ve --hook-kaldir: tamam');
} finally {
  for (const pid of ours()) process.kill(pid);
  rmSync(home, { recursive: true, force: true });
}
