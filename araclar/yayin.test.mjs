import { createHash, generateKeyPairSync, sign } from "node:crypto";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { afterEach, beforeEach, expect, test } from "vitest";
import { fileURLToPath } from "node:url";
import { prepare, startedAs } from "./yayin.mjs";

const NOW = new Date("2027-01-02T03:04:05Z");
const SETUP = Buffer.from("MZ kurulum");
let root;
let target;

/** Signs like the Tauri CLI: minisign, with everything once more in base64. */
function signer(id = "12345678") {
  const { publicKey, privateKey } = generateKeyPairSync("ed25519");
  const raw = publicKey.export({ format: "der", type: "spki" }).subarray(12);
  const twice = (lines) => Buffer.from(lines.join("\n") + "\n").toString("base64");
  return {
    pubkey: twice(["untrusted comment: key", Buffer.concat([Buffer.from(`Ed${id}`), raw]).toString("base64")]),
    sign(data, comment) {
      const main = sign(null, createHash("blake2b512").update(data).digest(), privateKey);
      const all = sign(null, Buffer.concat([main, Buffer.from(comment)]), privateKey);
      return twice(["untrusted comment: signature", Buffer.concat([Buffer.from(`ED${id}`), main]).toString("base64"),
        `trusted comment: ${comment}`, all.toString("base64")]);
    },
  };
}

const ours = signer();
const comment = (version) => `timestamp:1\tfile:kurulum.exe\tversion:${version}`;
const setupPath = (version = "1.2.3") =>
  join(target, "release/bundle/nsis", `masaustu-yaratigi_${version}_x64-setup.exe`);
const run = (notes) => prepare({ root, target, notes, now: NOW });

function versions(conf, pack = conf, cargo = conf) {
  const config = { version: conf, plugins: { updater: { pubkey: ours.pubkey } } };
  writeFileSync(join(root, "src-tauri/tauri.conf.json"), JSON.stringify(config));
  writeFileSync(join(root, "package.json"), JSON.stringify({ version: pack }));
  writeFileSync(join(root, "src-tauri/Cargo.toml"),
    `[package]\nname = "x"\nversion = "${cargo}"\n\n[dependencies]\ntauri = { version = "2" }\n`);
}

beforeEach(() => {
  root = mkdtempSync(join(tmpdir(), "yayin-"));
  target = join(root, "hedef");
  mkdirSync(join(root, "src-tauri"));
  mkdirSync(join(target, "release/bundle/nsis"), { recursive: true });
  versions("1.2.3");
  writeFileSync(setupPath(), SETUP);
  writeFileSync(`${setupPath()}.sig`, `${ours.sign(SETUP, comment("1.2.3"))}\n`);
});

afterEach(() => rmSync(root, { recursive: true, force: true }));

function refuses(reason) {
  expect(() => run()).toThrow(reason);
  expect(existsSync(join(target, "release/bundle/yayin"))).toBe(false);
}

test("the_manifest_names_the_package_of_its_own_release", () => {
  const { folder } = run("İlk not");
  const signature = readFileSync(`${setupPath()}.sig`, "utf8").trim();
  expect(JSON.parse(readFileSync(join(folder, "latest.json"), "utf8"))).toEqual({
    version: "1.2.3",
    notes: "İlk not",
    pub_date: "2027-01-02T03:04:05.000Z",
    platforms: {
      "windows-x86_64": {
        url: "https://github.com/SametDrs/masaustu-yaratigi/releases/download/v1.2.3/masaustu-yaratigi-setup.exe",
        signature,
      },
    },
  });
  expect(readFileSync(join(folder, "masaustu-yaratigi-setup.exe"))).toEqual(SETUP);
  expect(run().manifest.notes).toBe("Masaüstü Yaratığı 1.2.3");
});

test("it_knows_itself_however_its_path_is_written", () => {
  const path = fileURLToPath(new URL("yayin.mjs", import.meta.url));
  expect(startedAs(path)).toBe(true);
  if (process.platform === "win32") {
    for (const drive of [path[0].toLowerCase(), path[0].toUpperCase()]) {
      expect(startedAs(drive + path.slice(1))).toBe(true);
    }
    expect(startedAs(path.replace("yayin.mjs", "YAYIN.MJS"))).toBe(true);
  }
  expect(startedAs(fileURLToPath(import.meta.url))).toBe(false);
  expect(startedAs(join(root, "yok.mjs"))).toBe(false);
});

test("a_missing_file_is_named", () => {
  rmSync(`${setupPath()}.sig`);
  refuses("İmza dosyası okunamadı");
  rmSync(setupPath());
  refuses("Kurulum paketi okunamadı");
});

test("versions_that_differ_are_refused", () => {
  versions("1.2.3", "1.2.2");
  refuses("package.json: 1.2.2");
  versions("1.2.3", "1.2.3", "1.2.4");
  refuses("src-tauri/Cargo.toml: 1.2.4");
  // The package of the version before is still there, that of this one is not.
  versions("1.2.4");
  refuses("Kurulum paketi okunamadı");
});

test("a_signature_that_installed_apps_would_refuse_is_refused_here", () => {
  const signed = (signature) => writeFileSync(`${setupPath()}.sig`, signature);
  signed(ours.sign(SETUP, comment("1.2.2")));
  refuses("İmza 1.2.2 sürümü için, uygulama 1.2.3");
  signed(ours.sign(SETUP, "timestamp:1"));
  refuses("İmza bilinmeyen sürümü için");
  signed(ours.sign(Buffer.from("MZ eski"), comment("1.2.3")));
  refuses("İmza bu pakete ait değil");
  signed(signer("87654321").sign(SETUP, comment("1.2.3")));
  refuses("başka bir anahtarla imzalanmış");
  signed("");
  refuses("okunamadı");
});
