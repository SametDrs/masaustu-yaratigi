//! The mascots: the Claude one, in the user's own folder or installed with the app, the built-in ones
//! and those added in the settings window.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Manager};

/// The Claude mascot from a folder, the user's own or the installed one. Settings files hold this id.
pub const OWN: &str = "benim";
const BUILT_IN: [&str; 2] = ["pitir", "havai"];
const MOODS: [&str; 6] = ["work", "wait", "done", "sleep", "angry", "sulk"];
/// In a draft, the picture for every mood without one of its own.
const MAIN: &str = "main";
/// Written last, so a folder without it was never finished.
const ABOUT: &str = "maskot.json";
const LIMIT: u64 = 5 * 1024 * 1024;
const TYPES: [&str; 3] = ["svg", "png", "webp"];

#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    /// Index into `TYPES`.
    kind: usize,
    bytes: Vec<u8>,
}

impl Picture {
    /// What the page gets: one byte for the type, then the file. Nothing at all for `None`.
    pub fn pack(picture: Option<Picture>) -> Vec<u8> {
        picture.map_or_else(Vec::new, |p| [vec![p.kind as u8], p.bytes].concat())
    }
}

/// Whether the first element is `<svg`, after any declaration, comments and doctype.
fn is_svg(bytes: &[u8]) -> bool {
    let Ok(text) = std::str::from_utf8(bytes) else { return false };
    let mut rest = text.trim_start_matches('\u{feff}').trim_start();
    loop {
        let end = if rest.starts_with("<?") {
            rest.find("?>").map(|i| i + 2)
        } else if rest.starts_with("<!--") {
            rest.find("-->").map(|i| i + 3)
        } else if rest.starts_with("<!DOCTYPE") {
            // Editors put entities between brackets, each with its own `>`.
            let inside = rest.find('[').filter(|open| rest.find('>').is_some_and(|c| *open < c));
            let from = inside.map_or(Some(0), |open| rest[open..].find(']').map(|i| open + i));
            from.and_then(|from| rest[from..].find('>').map(|i| from + i + 1))
        } else {
            let name = rest.strip_prefix("<svg");
            return name.is_some_and(|n| n.starts_with(|c: char| c.is_whitespace() || c == '>'));
        };
        let Some(end) = end else { return false };
        rest = rest[end..].trim_start();
    }
}

/// The picture in `bytes`, if the content is what the extension says.
fn check(extension: &str, bytes: Vec<u8>) -> Result<Picture, String> {
    let extension = extension.to_ascii_lowercase();
    let kind = TYPES.iter().position(|t| *t == extension);
    let kind = kind.ok_or("Yalnızca SVG, PNG ya da WebP seçilebilir.")?;
    let genuine = match TYPES[kind] {
        "svg" => is_svg(&bytes),
        "png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        _ => bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP"),
    };
    if !genuine {
        return Err(format!("Dosyanın içeriği {} değil.", extension.to_uppercase()));
    }
    Ok(Picture { kind, bytes })
}

/// Reads a file the user picked.
pub fn read(path: &Path) -> Result<Picture, String> {
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(LIMIT + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("Dosya okunamadı ({e})."))?;
    if bytes.len() as u64 > LIMIT {
        return Err("Dosya 5 MB sınırını aşıyor.".into());
    }
    check(path.extension().and_then(|e| e.to_str()).unwrap_or(""), bytes)
}

/// Pictures picked for a mascot that is not added yet, by mood or `main`.
#[derive(Default)]
pub struct Draft(HashMap<&'static str, Picture>);

impl Draft {
    pub fn slot(name: &str) -> Result<&'static str, String> {
        let slot = MOODS.into_iter().chain([MAIN]).find(|slot| *slot == name);
        slot.ok_or_else(|| "Bilinmeyen durum.".into())
    }

    pub fn put(&mut self, slot: &'static str, picture: Option<Picture>) {
        match picture {
            Some(picture) => self.0.insert(slot, picture),
            None => self.0.remove(slot),
        };
    }

    pub fn get(&self, slot: &str) -> Option<Picture> {
        self.0.get(slot).cloned()
    }

    /// The files to write. `work` is always among them, because every mood falls back to it.
    fn files(&self) -> Result<Vec<(&'static str, &Picture)>, String> {
        let any = MOODS.iter().find_map(|mood| self.0.get(mood));
        let main = self.0.get(MAIN);
        let work = self.0.get("work").or(main).or(any).ok_or("Önce bir görsel seç.")?;
        let mut files = vec![("work", work)];
        for mood in &MOODS[1..] {
            // The main picture only needs copies when `work` is another one.
            let shared = main.filter(|main| *main != work && ["wait", "done", "sleep"].contains(mood));
            files.extend(self.0.get(mood).or(shared).map(|picture| (*mood, picture)));
        }
        Ok(files)
    }
}

#[derive(Serialize, Deserialize)]
struct About {
    name: String,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Added {
    pub id: String,
    pub name: String,
}

/// Only ids made by `add` ever become part of a path.
fn is_added(id: &str) -> bool {
    id.strip_prefix("m-").is_some_and(|n| {
        n.len() == 16 && n.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

fn clean(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
    match name.trim() {
        "" => "Maskotum".into(),
        name => name.into(),
    }
}

/// Copies the pictures into a new folder in `root` and returns its id.
pub fn add(root: &Path, name: &str, draft: &Draft) -> Result<String, String> {
    let files = draft.files()?;
    let failed = |e: std::io::Error| format!("Maskot kaydedilemedi ({e}).");
    std::fs::create_dir_all(root).map_err(failed)?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    // Counts up in time, so sorting by id keeps the order of adding.
    let mut number = now.as_micros() as u64;
    let (id, folder) = loop {
        let id = format!("m-{number:016x}");
        let folder = root.join(&id);
        match std::fs::create_dir(&folder) {
            Ok(()) => break (id, folder),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => number += 1,
            Err(e) => return Err(failed(e)),
        }
    };
    let write = || {
        for (mood, picture) in files {
            std::fs::write(folder.join(format!("{mood}.{}", TYPES[picture.kind])), &picture.bytes)?;
        }
        std::fs::write(folder.join(ABOUT), serde_json::to_string(&About { name: clean(name) })?)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_dir_all(&folder);
        failed(e)
    })?;
    Ok(id)
}

fn about(root: &Path, id: &str) -> Option<About> {
    if !is_added(id) {
        return None;
    }
    let folder = root.join(id);
    let about: About = serde_json::from_slice(&std::fs::read(folder.join(ABOUT)).ok()?).ok()?;
    find(&folder, "work").is_some().then_some(about)
}

pub fn list(root: &Path) -> Vec<Added> {
    let entries = std::fs::read_dir(root).into_iter().flatten().flatten();
    let mut list: Vec<Added> = entries
        .filter_map(|entry| {
            let id = entry.file_name().into_string().ok()?;
            let name = clean(&about(root, &id)?.name);
            Some(Added { id, name })
        })
        .collect();
    list.sort_by(|a, b| a.id.cmp(&b.id));
    list
}

pub fn remove(root: &Path, id: &str) -> Result<(), String> {
    if !is_added(id) {
        return Err("Bu maskot kaldırılamaz.".into());
    }
    std::fs::remove_dir_all(root.join(id)).map_err(|e| format!("Maskot kaldırılamadı ({e})."))
}

/// The file for `mood` in `folder`, or the `work` one if that mood is missing.
fn find(folder: &Path, mood: &str) -> Option<(usize, PathBuf)> {
    [mood, "work"].iter().find_map(|name| {
        TYPES.iter().enumerate().find_map(|(kind, extension)| {
            let path = folder.join(format!("{name}.{extension}"));
            path.is_file().then_some((kind, path))
        })
    })
}

fn load(folder: &Path, mood: &str) -> Option<Picture> {
    let (kind, path) = find(folder, mood)?;
    Some(Picture { kind, bytes: std::fs::read(path).ok()? })
}

fn has_pictures(folder: &Path) -> bool {
    MOODS.iter().any(|mood| find(folder, mood).is_some())
}

/// A folder with mascots, and what the Claude one in it is called in the settings window.
type Root = (PathBuf, &'static str);
const BUNDLED: &str = "Claude";

/// A debug build uses the project's folder.
#[cfg(debug_assertions)]
fn own_roots(_: &AppHandle) -> Vec<Root> {
    vec![(Path::new(env!("CARGO_MANIFEST_DIR")).join("../maskot"), BUNDLED)]
}

/// An installed app looks in its data folder, then in the files installed with it.
#[cfg(not(debug_assertions))]
fn own_roots(app: &AppHandle) -> Vec<Root> {
    let paths = app.path();
    let roots = [(paths.app_data_dir(), "Benim"), (paths.resource_dir(), BUNDLED)];
    roots.into_iter().filter_map(|(dir, name)| Some((dir.ok()?.join("maskot"), name))).collect()
}

/// The name of the first one that is there.
fn first_name(roots: &[Root]) -> Option<&'static str> {
    roots.iter().find(|(root, _)| has_pictures(&root.join("claude"))).map(|(_, name)| *name)
}

/// Where the mascots added in the settings window are.
pub fn added_root(app: &AppHandle) -> Result<PathBuf, String> {
    let folder = app.path().app_data_dir().map_err(|e| format!("Veri klasörü bulunamadı ({e})."))?;
    Ok(folder.join("maskot"))
}

/// What `OWN` is called, or `None` if there is no such mascot.
pub fn own_name(app: &AppHandle) -> Option<&'static str> {
    first_name(&own_roots(app))
}

pub fn exists(app: &AppHandle, id: &str) -> bool {
    match id {
        OWN => own_name(app).is_some(),
        _ if BUILT_IN.contains(&id) => true,
        _ => added_root(app).is_ok_and(|root| about(&root, id).is_some()),
    }
}

/// The mascot to show: the chosen one while it exists, otherwise the default.
pub fn resolve(app: &AppHandle, chosen: Option<&str>) -> String {
    match chosen.filter(|id| exists(app, id)) {
        Some(id) => id.into(),
        None if own_name(app).is_some() => OWN.into(),
        None => BUILT_IN[0].into(),
    }
}

/// The picture of a mascot that is not built in, read at runtime. `None` means use the built-in.
pub fn picture(app: &AppHandle, id: &str, mood: &str) -> Option<Picture> {
    // Only known names reach the file system.
    if !MOODS.contains(&mood) {
        return None;
    }
    let own = match id {
        OWN => "claude",
        "agy" => "agy",
        _ if is_added(id) => return load(&added_root(app).ok()?.join(id), mood),
        _ => return None,
    };
    own_roots(app).iter().find_map(|(root, _)| load(&root.join(own), mood))
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n....";
    const WEBP: &[u8] = b"RIFF\x04\0\0\0WEBPVP8 ";
    const SVG: &[u8] = b"<svg xmlns=\"http://www.w3.org/2000/svg\"/>";

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("mascot-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn png(mark: &str) -> Picture {
        check("png", [PNG, mark.as_bytes()].concat()).unwrap()
    }

    fn draft(pictures: &[(&str, Picture)]) -> Draft {
        let mut draft = Draft::default();
        for (slot, picture) in pictures {
            draft.put(Draft::slot(slot).unwrap(), Some(picture.clone()));
        }
        draft
    }

    #[test]
    fn mascot_order_and_fallback() {
        let folder = std::env::temp_dir().join(format!("mascot-test-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        assert!(load(&folder, "wait").is_none());
        std::fs::write(folder.join("work.webp"), "w").unwrap();
        assert_eq!(TYPES[load(&folder, "wait").unwrap().kind], "webp");
        std::fs::write(folder.join("wait.png"), "p").unwrap();
        assert_eq!(TYPES[load(&folder, "wait").unwrap().kind], "png");
        std::fs::write(folder.join("wait.svg"), "s").unwrap();
        assert_eq!(load(&folder, "wait").unwrap().bytes, b"s");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn content_must_match_the_extension() {
        for (extension, bytes) in [("png", PNG), ("PNG", PNG), ("webp", WEBP), ("svg", SVG)] {
            assert!(check(extension, bytes.to_vec()).is_ok(), "{extension}");
        }
        for (extension, bytes) in [
            ("png", SVG), ("svg", PNG), ("webp", PNG), ("webp", b"RIFF"), ("png", b""),
            ("jpg", PNG), ("", PNG), ("html", SVG),
        ] {
            assert!(check(extension, bytes.to_vec()).is_err(), "{extension}");
        }
    }

    #[test]
    fn svg_may_have_a_prologue_but_nothing_else() {
        for text in [
            "<svg>", "\u{feff}<?xml version=\"1.0\"?>\n<!-- <html> -->\n<svg\nwidth=\"1\">",
            "<!DOCTYPE svg PUBLIC \"a\" \"b\"><svg >",
            "<!DOCTYPE svg [ <!ENTITY a \"b\"> <!ENTITY c \"d\"> ]><svg >",
        ] {
            assert!(is_svg(text.as_bytes()), "{text}");
        }
        for text in ["", "<html><svg></svg></html>", "<svgx>", "svg", "<!-- <svg>", "<!DOCTYPE svg ["] {
            assert!(!is_svg(text.as_bytes()), "{text}");
        }
    }

    #[test]
    fn large_file_is_refused() {
        let folder = Folder::new("large");
        let path = folder.0.join("a.png");
        let mut bytes = PNG.to_vec();
        bytes.resize(LIMIT as usize, 0);
        std::fs::write(&path, &bytes).unwrap();
        assert!(read(&path).is_ok());
        bytes.push(0);
        std::fs::write(&path, &bytes).unwrap();
        assert!(read(&path).unwrap_err().contains("5 MB"));
    }

    #[test]
    fn only_generated_ids_and_known_moods_are_accepted() {
        assert!(is_added("m-0123456789abcdef"));
        for id in ["", "m-", "claude", "..", "m-../../../../aaaa", "m-0123456789ABCDEF", "m-0123456789abcdef0", "m-0123456789abcde\\"] {
            assert!(!is_added(id), "{id}");
            assert!(remove(Path::new("yok"), id).is_err());
        }
        for slot in ["main", "sleep", "work", "wait", "done", "angry", "sulk"] {
            assert_eq!(Draft::slot(slot), Ok(slot));
        }
        for slot in ["", "../work", "Work", "work.svg"] {
            assert!(Draft::slot(slot).is_err());
        }
    }

    #[test]
    fn one_picture_serves_every_mood() {
        for slot in ["main", "work", "sulk"] {
            let folder = Folder::new(&format!("one-{slot}"));
            let id = add(&folder.0, "Ad", &draft(&[(slot, png("1"))])).unwrap();
            for mood in MOODS {
                assert_eq!(load(&folder.0.join(&id), mood), Some(png("1")), "{slot} {mood}");
            }
        }
        assert!(add(Path::new("yok"), "Ad", &Draft::default()).is_err());
    }

    #[test]
    fn main_picture_fills_in_beside_a_separate_work_one() {
        let folder = Folder::new("main");
        let picked = draft(&[("main", png("m")), ("work", png("w")), ("done", png("d"))]);
        let id = add(&folder.0, "Ad", &picked).unwrap();
        let shown = |mood| load(&folder.0.join(&id), mood).unwrap();
        assert_eq!([shown("sleep"), shown("wait")], [png("m"), png("m")]);
        assert_eq!([shown("work"), shown("done")], [png("w"), png("d")]);
        // Left out, so the page replaces them with `wait`.
        assert_eq!([shown("angry"), shown("sulk")], [png("w"), png("w")]);
    }

    #[test]
    fn added_mascots_are_listed_in_order_and_removed() {
        let folder = Folder::new("list");
        let picked = draft(&[("main", png("1"))]);
        let first = add(&folder.0, "..\\..\\ kötü\n ad ", &picked).unwrap();
        let second = add(&folder.0, "  ", &picked).unwrap();
        // A folder of the user's own and one whose copying never finished.
        std::fs::create_dir(folder.0.join("claude")).unwrap();
        std::fs::create_dir(folder.0.join("m-0000000000000000")).unwrap();
        let names: Vec<_> = list(&folder.0).into_iter().map(|a| (a.id, a.name)).collect();
        assert_eq!(names, [(first.clone(), "..\\..\\ kötü ad".into()), (second.clone(), "Maskotum".into())]);
        remove(&folder.0, &first).unwrap();
        assert_eq!(list(&folder.0).len(), 1);
        assert!(about(&folder.0, &first).is_none() && about(&folder.0, &second).is_some());
        assert!(list(Path::new("yok")).is_empty());
    }

    #[test]
    fn the_users_own_mascot_comes_before_the_installed_one() {
        let (data, installed) = (Folder::new("data"), Folder::new("installed"));
        let roots = [(data.0.clone(), "Benim"), (installed.0.clone(), BUNDLED)];
        assert_eq!(first_name(&roots), None);
        let put = |folder: &Folder| {
            std::fs::create_dir(folder.0.join("claude")).unwrap();
            assert_eq!(first_name(&roots[..1]), None, "an empty folder is none");
            std::fs::write(folder.0.join("claude/work.svg"), SVG).unwrap();
        };
        put(&installed);
        assert_eq!(first_name(&roots), Some("Claude"));
        put(&data);
        assert_eq!(first_name(&roots), Some("Benim"));
    }

    #[test]
    fn the_mascot_is_installed_with_the_app() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["bundle"]["resources"]["../maskot/claude/"], "maskot/claude/");
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../maskot/claude");
        for mood in MOODS {
            assert!(is_svg(&std::fs::read(folder.join(format!("{mood}.svg"))).unwrap()), "{mood}");
        }
    }

    #[test]
    fn packed_picture_starts_with_its_type() {
        assert_eq!(Picture::pack(None), b"");
        assert_eq!(Picture::pack(Some(check("webp", WEBP.to_vec()).unwrap()))[..5], *b"\x02RIFF");
    }
}
