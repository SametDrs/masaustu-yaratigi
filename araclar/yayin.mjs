// Yayın dosyalarını hazırlar, hiçbir şey yayınlamaz. Önce imzalı derleme gerekir (komutlar CLAUDE.md içinde):
//   node araclar/yayin.mjs ["sürüm notu"]
// Sonuç, derleme klasöründeki `bundle/yayin/` altında: `latest.json` ve `masaustu-yaratigi-setup.exe`.
// İkisi de GitHub'da `v<sürüm>` etiketli yayına eklenir.
import { createHash, createPublicKey, verify } from "node:crypto";
import { copyFileSync, mkdirSync, readFileSync, realpathSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const SITE = "https://github.com/SametDrs/masaustu-yaratigi/releases/download";
const ASSET = "masaustu-yaratigi-setup.exe";

function read(path, what) {
  try {
    return readFileSync(path);
  } catch {
    throw new Error(`${what} okunamadı: ${path}`);
  }
}

/** Sürüm üç dosyada da aynı olmalı. */
function versionOf(root) {
  const text = (path) => read(join(root, path), "Sürümün yazdığı dosya").toString("utf8");
  const versions = {
    "src-tauri/tauri.conf.json": JSON.parse(text("src-tauri/tauri.conf.json")).version,
    "package.json": JSON.parse(text("package.json")).version,
    "src-tauri/Cargo.toml": /^\[package\][^[]*?^version\s*=\s*"([^"]+)"/m.exec(text("src-tauri/Cargo.toml"))?.[1],
  };
  const [version, ...others] = new Set(Object.values(versions));
  if (!version || others.length > 0) {
    const list = Object.entries(versions).map(([path, found]) => `${path}: ${found}`).join(", ");
    throw new Error(`Sürümler aynı değil (${list}).`);
  }
  return version;
}

/** Kurulu uygulamaların bakacağı gibi bakar: paket `pubkey` ile ve bu sürüm için mi imzalanmış? */
function check(setup, signature, pubkey, version) {
  const lines = (base64) => Buffer.from(base64, "base64").toString("utf8").split(/\r?\n/);
  const key = Buffer.from(lines(pubkey)[1] ?? "", "base64");
  const [, main = "", comment = "", all = ""] = lines(signature);
  const signed = Buffer.from(main, "base64");
  const trusted = comment.replace(/^trusted comment: /, "");
  if (key.length !== 42 || signed.length !== 74 || signed.toString("latin1", 0, 2) !== "ED") {
    throw new Error("İmza ya da açık anahtar okunamadı.");
  }
  if (!key.subarray(2, 10).equals(signed.subarray(2, 10))) {
    throw new Error("Paket başka bir anahtarla imzalanmış; tauri.conf.json içindeki pubkey ile eşleşmiyor.");
  }
  const der = Buffer.concat([Buffer.from("302a300506032b6570032100", "hex"), key.subarray(10)]);
  const publicKey = createPublicKey({ key: der, format: "der", type: "spki" });
  const good = (data, by) => verify(null, data, publicKey, by);
  const hash = createHash("blake2b512").update(setup).digest();
  if (!good(hash, signed.subarray(10))
    || !good(Buffer.concat([signed.subarray(10), Buffer.from(trusted)]), Buffer.from(all, "base64"))) {
    throw new Error("İmza bu pakete ait değil; imzalı derlemeyi yeniden al.");
  }
  const signedFor = trusted.split("\t").find((part) => part.startsWith("version:"))?.slice(8);
  if (signedFor !== version) {
    throw new Error(`İmza ${signedFor ?? "bilinmeyen"} sürümü için, uygulama ${version}.`);
  }
}

/** Dosyaları denetler ve yazar. Bir şey eksikse ya da tutmuyorsa hiçbirini yazmadan hata verir. */
export function prepare({ root, target, notes, now = new Date() }) {
  const version = versionOf(root);
  const path = join(target, "release/bundle/nsis", `masaustu-yaratigi_${version}_x64-setup.exe`);
  const setup = read(path, "Kurulum paketi");
  const signature = read(`${path}.sig`, "İmza dosyası").toString("utf8").trim();
  const { pubkey } = JSON.parse(readFileSync(join(root, "src-tauri/tauri.conf.json"), "utf8")).plugins.updater;
  check(setup, signature, pubkey, version);
  const manifest = {
    version,
    notes: notes || `Masaüstü Yaratığı ${version}`,
    pub_date: now.toISOString(),
    platforms: { "windows-x86_64": { url: `${SITE}/v${version}/${ASSET}`, signature } },
  };
  const folder = join(target, "release/bundle/yayin");
  mkdirSync(folder, { recursive: true });
  copyFileSync(path, join(folder, ASSET));
  writeFileSync(join(folder, "latest.json"), `${JSON.stringify(manifest, null, 2)}\n`);
  return { folder, manifest };
}

/** Komut satırındaki `path` bu dosya mı? Windows'ta aynı yol farklı harflerle de yazılabilir (`c:\`). */
export function startedAs(path, url = import.meta.url) {
  try {
    return realpathSync.native(path) === realpathSync.native(fileURLToPath(url));
  } catch {
    return false;
  }
}

if (process.argv[1] && startedAs(process.argv[1])) {
  const root = fileURLToPath(new URL("..", import.meta.url));
  try {
    const target = resolve(process.env.CARGO_TARGET_DIR || join(root, "src-tauri/target"));
    const { folder, manifest } = prepare({ root, target, notes: process.argv[2] });
    console.log(`Hazır: ${folder}\nHiçbir şey yayınlanmadı. İki dosyayı da v${manifest.version} etiketli yayına ekle.`);
  } catch (error) {
    console.error(`Yayın dosyaları hazırlanmadı. ${error.message}`);
    process.exitCode = 1;
  }
}
