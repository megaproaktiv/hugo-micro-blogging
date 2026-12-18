//! Sync between the app's content folder and a second local folder (e.g. the content folder of
//! the Hugo blog, which the person keeps in Git themselves). No network, no Git here.
//!
//! Both sides are treated as *content folders*: an article `aws/mock/overcast` lives in
//! `<app content>/aws/mock/overcast/` and `<sync folder>/aws/mock/overcast/`.
//!
//! The sync looks at the files themselves – no transaction files. It compares every file of both
//! folders with the state both had after the last sync (kept privately in the app's data folder,
//! `.hmb-sync-state.json`, never in the blog):
//!   * a file only on one side that was not there at the last sync is new: it is copied over;
//!   * a file changed on one side only is copied over; changed on both sides: the newer one wins;
//!   * a file is deleted only if both sides had it at the last sync and one side deleted it since
//!     (and the other side did not change it). Files someone added by hand (a PDF next to an
//!     article …) are therefore never deleted.
//!
//! Full sync ignores the remembered state: nothing is deleted, everything missing is copied in
//! both directions, and the newer file wins where both differ.

use crate::store::{self, Config, Ontology, Snippet, TxEntry};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

pub struct SyncResult {
    pub log: Vec<String>,
    /// articles that came from the sync folder (shown as "what's new")
    pub imported: Vec<TxEntry>,
}

fn canon(p: &Path) -> PathBuf {
    fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

/// Is something wrong with the two folders? (same folder, one inside the other …)
pub fn folder_problem(cfg: &Config) -> Option<String> {
    let sync = &cfg.sync_dir;
    if sync.as_os_str().is_empty() {
        return Some("Bitte zuerst in den Einstellungen einen Sync-Ordner wählen.".into());
    }
    if !sync.is_dir() {
        return Some(format!("Sync-Ordner nicht gefunden: {}", sync.display()));
    }
    let local = canon(&cfg.content_root());
    let remote = canon(sync);
    if local == remote {
        return Some(
            "Der Sync-Ordner ist derselbe Ordner wie der Content-Ordner der App – die App arbeitet dann schon direkt im Blog. Wähle als Datenordner einen eigenen Ordner (z. B. Dokumente/hmb)."
                .into(),
        );
    }
    if local.starts_with(&remote) || remote.starts_with(&local) {
        return Some(
            "Content-Ordner der App und Sync-Ordner liegen ineinander. Wähle zwei getrennte Ordner, z. B. Dokumente/hmb als Datenordner und den content-Ordner des Blogs als Sync-Ordner."
                .into(),
        );
    }
    let data = canon(&cfg.data_dir);
    if remote.starts_with(&data) {
        return Some("Der Sync-Ordner liegt im Datenordner der App. Wähle zwei getrennte Ordner.".into());
    }
    None
}

fn check(cfg: &Config) -> Result<(PathBuf, PathBuf), String> {
    if let Some(p) = folder_problem(cfg) {
        return Err(p);
    }
    let local = cfg.content_root();
    fs::create_dir_all(&local).map_err(|e| e.to_string())?;
    Ok((local, cfg.sync_dir.clone()))
}

/// Removes folders above `start` that became empty, up to (not including) `stop`.
fn prune_empty(start: &Path, stop: &Path) {
    let mut p = start.parent().map(|p| p.to_path_buf());
    while let Some(d) = p {
        if d == stop || !d.starts_with(stop) {
            break;
        }
        let _ = fs::remove_file(d.join(".DS_Store"));
        if fs::remove_dir(&d).is_err() {
            break;
        }
        p = d.parent().map(|p| p.to_path_buf());
    }
}

/// Files of a folder (recursively, without hidden files), with contents.
fn dir_files(d: &Path) -> BTreeMap<String, Vec<u8>> {
    fn go(d: &Path, prefix: &str, out: &mut BTreeMap<String, Vec<u8>>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with('.') {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                go(&p, &format!("{prefix}{n}/"), out);
            } else {
                out.insert(format!("{prefix}{n}"), fs::read(&p).unwrap_or_default());
            }
        }
    }
    let mut out = BTreeMap::new();
    go(d, "", &mut out);
    out
}

/// Same files with the same contents?
fn same_dir(a: &Path, b: &Path) -> bool {
    dir_files(a) == dir_files(b)
}

/// Tag ontology and snippets are merged in both directions (local wins on differences).
fn merge_extras(cfg: &Config) {
    let (data, sync) = (&cfg.meta_dir(), &store::meta_of(&cfg.sync_dir));
    if canon(data) == canon(sync) {
        return;
    }
    let mut local = Ontology::load(data);
    let remote = Ontology::load(sync);
    for (c, p) in remote.parents {
        local.parents.entry(c).or_insert(p);
    }
    if !local.parents.is_empty() {
        let _ = local.save(data);
        let _ = local.save(sync);
    }
    let mut all: Vec<Snippet> = store::load_snippets(data);
    let seen: BTreeSet<(String, String)> = all.iter().map(|s| (s.created.clone(), s.text.clone())).collect();
    for s in store::load_snippets(sync) {
        if !seen.contains(&(s.created.clone(), s.text.clone())) {
            all.push(s);
        }
    }
    if !all.is_empty() {
        all.sort_by(|a, b| b.created.cmp(&a.created));
        let _ = store::save_snippets(data, &all);
        let _ = store::save_snippets(sync, &all);
    }
}

/// Only one sync per profile at a time (the window, `hmb --sync` and the MCP server may race).
struct SyncLock(PathBuf);

impl SyncLock {
    fn take(cfg: &Config) -> Result<SyncLock, String> {
        let meta = cfg.meta_dir();
        fs::create_dir_all(&meta).map_err(|e| e.to_string())?;
        let path = meta.join(".hmb-sync.lock");
        // a lock older than 10 minutes was left behind by a crash
        if let Ok(m) = fs::metadata(&path).and_then(|m| m.modified()) {
            if m.elapsed().map(|d| d.as_secs() > 600).unwrap_or(false) {
                let _ = fs::remove_file(&path);
            }
        }
        for _ in 0..50 {
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(SyncLock(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    std::thread::sleep(std::time::Duration::from_millis(200))
                }
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("Es läuft gerade schon eine Synchronisierung – bitte gleich noch einmal versuchen.".into())
    }
}

impl Drop for SyncLock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}


pub fn sync(cfg: &Config) -> Result<SyncResult, String> {
    let _lock = SyncLock::take(cfg)?;
    run(cfg, false)
}

pub fn full_sync(cfg: &Config) -> Result<SyncResult, String> {
    let _lock = SyncLock::take(cfg)?;
    run(cfg, true)
}

const STATE_FILE: &str = ".hmb-sync-state.json";

/// Size and modification time of a file, to reuse a hash when the file did not change.
type Stat = (u64, u128);

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
struct Known {
    /// FNV-1a 64 of the content, hex – both sides had exactly this content after the last sync
    hash: String,
    #[serde(default)]
    local: Stat,
    #[serde(default)]
    remote: Stat,
}

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct State {
    sync_dir: PathBuf,
    files: BTreeMap<String, Known>,
}

fn state_path(cfg: &Config) -> PathBuf {
    cfg.meta_dir().join(STATE_FILE)
}

/// The remembered state; empty when it belongs to another sync folder.
fn load_state(cfg: &Config) -> State {
    let st: State = fs::read_to_string(state_path(cfg))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    if canon(&st.sync_dir) != canon(&cfg.sync_dir) {
        return State::default();
    }
    st
}

fn save_state(cfg: &Config, st: &State) -> Result<(), String> {
    let text = serde_json::to_string(st).map_err(|e| e.to_string())?;
    fs::write(state_path(cfg), text).map_err(|e| e.to_string())
}

fn fnv(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn stat_of(p: &Path) -> Option<Stat> {
    let m = fs::metadata(p).ok()?;
    let t = m
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    Some((m.len(), t))
}

/// All files below `root` (relative paths with `/`), without hidden files and nested copies.
fn scan(root: &Path, names: &BTreeSet<String>) -> BTreeMap<String, Stat> {
    fn go(d: &Path, prefix: &str, names: &BTreeSet<String>, out: &mut BTreeMap<String, Stat>) {
        let Ok(rd) = fs::read_dir(d) else { return };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with('.') {
                continue;
            }
            let rel = format!("{prefix}{n}");
            let p = e.path();
            if p.is_dir() {
                if strip_nest(&format!("{rel}/"), names).is_some() {
                    continue; // `content/…` inside the content folder: left to the repair
                }
                go(&p, &format!("{rel}/"), names, out);
            } else if let Some(st) = stat_of(&p) {
                out.insert(rel, st);
            }
        }
    }
    let mut out = BTreeMap::new();
    go(root, "", names, &mut out);
    out
}

/// Hash of a file, reusing the remembered one when size and time are unchanged.
fn hash_of(root: &Path, rel: &str, stat: Stat, known: Option<&Known>, local: bool) -> Option<String> {
    if let Some(k) = known {
        let s = if local { k.local } else { k.remote };
        if s == stat && s != (0, 0) {
            return Some(k.hash.clone());
        }
    }
    fs::read(root.join(rel)).ok().map(|b| fnv(&b))
}

fn copy_file(from_root: &Path, to_root: &Path, rel: &str) -> Result<(), String> {
    let (src, dst) = (from_root.join(rel), to_root.join(rel));
    if let Some(d) = dst.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
    Ok(())
}

fn delete_file(root: &Path, rel: &str) -> Result<(), String> {
    let p = root.join(rel);
    match fs::remove_file(&p) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(format!("{}: {e}", p.display())),
    }
    if let Some(d) = p.parent() {
        let _ = fs::remove_file(d.join(".DS_Store"));
        if fs::remove_dir(d).is_ok() {
            prune_empty(d, root);
        }
    }
    Ok(())
}

#[derive(Clone, Copy, PartialEq)]
enum Op {
    /// copy from the sync folder into the app
    In,
    /// copy from the app into the sync folder
    Out,
    /// deleted in the sync folder -> delete in the app
    DelIn,
    /// deleted in the app -> delete in the sync folder
    DelOut,
}

/// The article folder a file belongs to: the nearest folder (on either side) with an index.md.
fn article_of(rel: &str, roots: [&Path; 2]) -> Option<String> {
    let mut d = Path::new(rel).parent();
    while let Some(dir) = d {
        let s = dir.to_string_lossy().to_string();
        if s.is_empty() {
            return None;
        }
        if roots.iter().any(|r| r.join(&s).join("index.md").exists()) || rel == format!("{s}/index.md") {
            return Some(s);
        }
        d = dir.parent();
    }
    None
}

fn news_entry(cfg: &Config, root: &Path, dir: &str, action: &str) -> TxEntry {
    let (id, title) = fs::read_to_string(root.join(dir).join("index.md"))
        .map(|t| {
            let a = store::parse_article(&t, &format!("{}{dir}", cfg.root_prefix()), cfg);
            (a.id, a.title)
        })
        .unwrap_or_else(|_| (dir.replace('/', "-"), dir.rsplit('/').next().unwrap_or(dir).to_string()));
    TxEntry {
        time: chrono::Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
        id,
        action: action.into(),
        path: dir.into(),
        title,
        client: "Sync-Ordner".into(),
    }
}

fn run(cfg: &Config, full: bool) -> Result<SyncResult, String> {
    let (local, remote) = check(cfg)?;
    let mut log = migrate_layout(cfg);
    let names = nest_names(cfg);
    let old = if full { State::default() } else { load_state(cfg) };
    let here = scan(&local, &names);
    let there = scan(&remote, &names);

    // a whole side gone empty is a missing drive or a mistake, never "delete everything"
    if !old.files.is_empty() && (here.is_empty() || there.is_empty()) {
        let which = if here.is_empty() { local.display() } else { remote.display() };
        return Err(format!(
            "{which} ist leer, beim letzten Abgleich waren dort {} Dateien. Es wurde nichts gelöscht. Wenn das so gewollt ist: Vollsynchronisierung (löscht nie).",
            old.files.len()
        ));
    }

    let all: BTreeSet<&String> = here.keys().chain(there.keys()).chain(old.files.keys()).collect();
    let mut plan: Vec<(String, Op)> = Vec::new();
    let mut new_state = State { sync_dir: cfg.sync_dir.clone(), files: BTreeMap::new() };
    let mut conflicts = 0;
    for rel in all {
        let known = old.files.get(rel);
        let lh = here.get(rel).and_then(|s| hash_of(&local, rel, *s, known, true));
        let rh = there.get(rel).and_then(|s| hash_of(&remote, rel, *s, known, false));
        let was = known.map(|k| k.hash.as_str());
        let op = match (&lh, &rh) {
            (Some(l), Some(r)) if l == r => {
                new_state.files.insert(rel.clone(), Known { hash: l.clone(), local: here[rel], remote: there[rel] });
                None
            }
            (Some(_), Some(r)) if was == Some(r.as_str()) => Some(Op::Out), // only the app changed it
            (Some(l), Some(_)) if was == Some(l.as_str()) => Some(Op::In),  // only the sync folder changed it
            (Some(_), Some(_)) => {
                conflicts += 1;
                Some(if here[rel].1 >= there[rel].1 { Op::Out } else { Op::In })
            }
            (Some(l), None) if was == Some(l.as_str()) => Some(Op::DelIn),
            (Some(_), None) => Some(Op::Out),
            (None, Some(r)) if was == Some(r.as_str()) => Some(Op::DelOut),
            (None, Some(_)) => Some(Op::In),
            (None, None) => None,
        };
        if let Some(op) = op {
            plan.push((rel.clone(), op));
        }
    }

    let dels = plan.iter().filter(|(_, o)| matches!(o, Op::DelIn | Op::DelOut)).count();
    if dels > 20 && dels * 2 > old.files.len() {
        return Err(format!(
            "Der Abgleich würde {dels} von {} Dateien löschen – das sieht nach einem Versehen aus. Es wurde nichts geändert. Mit der Vollsynchronisierung wird nichts gelöscht.",
            old.files.len()
        ));
    }

    // what is new for the person: per article folder, from the sync folder's point of view
    let mut news: BTreeMap<String, &'static str> = BTreeMap::new();
    let mut out_dirs: BTreeSet<String> = BTreeSet::new();
    for (rel, op) in &plan {
        let is_index = rel == "index.md" || rel.ends_with("/index.md");
        let Some(dir) = article_of(rel, [&local, &remote]) else { continue };
        match op {
            Op::In | Op::DelIn => {
                let action = match (op, is_index) {
                    (Op::In, true) if !here.contains_key(rel) => "created",
                    (Op::DelIn, true) => "deleted",
                    _ => "updated",
                };
                let e = news.entry(dir).or_insert(action);
                if action != "updated" {
                    *e = action;
                }
            }
            Op::Out | Op::DelOut => {
                out_dirs.insert(dir);
            }
        }
    }

    let (mut n_in, mut n_out, mut n_del_in, mut n_del_out) = (0, 0, 0, 0);
    for (rel, op) in &plan {
        match op {
            Op::In => {
                copy_file(&remote, &local, rel)?;
                n_in += 1;
            }
            Op::Out => {
                copy_file(&local, &remote, rel)?;
                n_out += 1;
            }
            Op::DelIn => {
                delete_file(&local, rel)?;
                n_del_in += 1;
            }
            Op::DelOut => {
                delete_file(&remote, rel)?;
                n_del_out += 1;
            }
        }
        if matches!(op, Op::In | Op::Out) {
            if let (Some(l), Some(r)) = (stat_of(&local.join(rel)), stat_of(&remote.join(rel))) {
                let hash = fs::read(local.join(rel)).map(|b| fnv(&b)).unwrap_or_default();
                new_state.files.insert(rel.clone(), Known { hash, local: l, remote: r });
            }
        }
    }
    save_state(cfg, &new_state)?;

    let imported: Vec<TxEntry> = news
        .iter()
        .map(|(dir, action)| {
            let root = if *action == "deleted" { &remote } else { &local };
            news_entry(cfg, root, dir, action)
        })
        .collect();
    log.push(format!(
        "{} Dateien verglichen: {n_in} geholt, {n_out} geschrieben, {} gelöscht ({} Artikel neu/geändert aus dem Sync-Ordner, {} hinübergeschrieben).",
        here.len().max(there.len()),
        n_del_in + n_del_out,
        imported.len(),
        out_dirs.len()
    ));
    if conflicts > 0 {
        log.push(format!("{conflicts} Datei(en) auf beiden Seiten geändert – die neuere Fassung gewinnt."));
    }
    if full {
        log.push("Vollsynchronisierung: nichts gelöscht.".into());
    }
    store::save_pending(&cfg.meta_dir(), &[])?;
    merge_extras(cfg);
    Ok(SyncResult { log, imported })
}

// ---------------------------------------------------------------- tidying up older layouts

fn is_old_day_log(name: &str) -> bool {
    // `2026-11-22_mac.json` (one file per day in year/month folders, first version)
    let b = name.as_bytes();
    name.ends_with(".json")
        && b.len() > 16
        && b[4] == b'-'
        && b[7] == b'-'
        && b[10] == b'_'
        && name[..4].chars().all(|c| c.is_ascii_digit())
}

fn merge_pending_from(file: &Path, meta: &Path) {
    let extra: Vec<TxEntry> = fs::read_to_string(file)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if !extra.is_empty() {
        let mut p = store::load_pending(meta);
        for e in extra {
            if !p.iter().any(|x| x.dir() == e.dir()) {
                p.push(e);
            }
        }
        let _ = store::save_pending(meta, &p);
    }
    let _ = fs::remove_file(file);
}

/// Moves the transaction files of `old` (flat, from any sub folder) into `dest`, removes old
/// day logs and folders that became empty. Returns the number of moved files.
fn move_tx_folder(old: &Path, dest: &Path, local_meta: Option<&Path>) -> usize {
    let mut moved = 0;
    let mut files = Vec::new();
    fn collect(d: &Path, out: &mut Vec<PathBuf>) {
        if let Ok(rd) = fs::read_dir(d) {
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    collect(&p, out);
                } else {
                    out.push(p);
                }
            }
        }
    }
    collect(old, &mut files);
    for f in files {
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        if store::tx_stamp(&name).is_some() {
            let _ = fs::create_dir_all(dest);
            let mut target = dest.join(&name);
            if target.exists() {
                if fs::read(&target).ok() == fs::read(&f).ok() {
                    let _ = fs::remove_file(&f);
                    continue;
                }
                target = dest.join(name.replace(".json", "-alt.json"));
            }
            if fs::rename(&f, &target).is_ok() || (fs::copy(&f, &target).is_ok() && fs::remove_file(&f).is_ok()) {
                moved += 1;
            }
        } else if name == "pending.json" {
            match local_meta {
                Some(m) => merge_pending_from(&f, m),
                None => {
                    let _ = fs::remove_file(&f);
                }
            }
        } else if is_old_day_log(&name) || name == ".DS_Store" {
            let _ = fs::remove_file(&f);
        }
    }
    remove_empty_dirs(old);
    moved
}

/// Removes `d` and its sub folders if they hold no files (bottom-up).
fn remove_empty_dirs(d: &Path) {
    if let Ok(rd) = fs::read_dir(d) {
        for e in rd.flatten() {
            if e.path().is_dir() {
                remove_empty_dirs(&e.path());
            }
        }
    }
    let _ = fs::remove_file(d.join(".DS_Store"));
    let _ = fs::remove_dir(d);
}

/// Older versions kept `transactions/` (with year/month/day folders), `snippets.json` and
/// `tags.json` inside the content folder, where Hugo could mistake them for content.
/// This moves them next to the content folder; transaction files end up flat in `transactions/`.
pub fn migrate_layout(cfg: &Config) -> Vec<String> {
    let mut log = Vec::new();
    let local_meta = cfg.meta_dir();
    let mut sides: Vec<(PathBuf, PathBuf, bool)> = vec![(cfg.content_root(), local_meta.clone(), true)];
    if !cfg.sync_dir.as_os_str().is_empty()
        && cfg.sync_dir.is_dir()
        && canon(&cfg.sync_dir) != canon(&cfg.content_root())
    {
        sides.push((cfg.sync_dir.clone(), store::meta_of(&cfg.sync_dir), false));
    }
    // folders between a content folder and its meta level (e.g. site/content for content/post)
    // held these files in earlier versions too
    let mut expanded: Vec<(PathBuf, PathBuf, bool)> = Vec::new();
    for (content, meta, is_local) in &sides {
        expanded.push((content.clone(), meta.clone(), *is_local));
        let mut cur = content.parent().map(|p| p.to_path_buf());
        while let Some(d) = cur {
            if canon(&d) == canon(meta) || !canon(&d).starts_with(canon(meta)) {
                break;
            }
            expanded.push((d.clone(), meta.clone(), *is_local));
            cur = d.parent().map(|p| p.to_path_buf());
        }
    }
    for (content, meta, is_local) in &expanded {
        if !content.is_dir() || canon(content) == canon(meta) {
            continue;
        }
        // transactions/ inside the content folder (only if it is not a real Hugo section)
        let old = content.join(store::TX_DIR);
        if old.is_dir() && !old.join("index.md").exists() && !old.join("_index.md").exists() {
            let n = move_tx_folder(&old, &meta.join(store::TX_DIR), is_local.then_some(local_meta.as_path()));
            log.push(format!(
                "Transaktionen aus {} nach {} verschoben ({n} Datei(en)).",
                old.display(),
                meta.join(store::TX_DIR).display()
            ));
        }
        // snippets.json / tags.json inside the content folder
        let old_snips = store::snippets_path(content);
        if old_snips.is_file() {
            let mut all = store::load_snippets(meta);
            let seen: BTreeSet<(String, String)> = all.iter().map(|s| (s.created.clone(), s.text.clone())).collect();
            for s in store::load_snippets(content) {
                if !seen.contains(&(s.created.clone(), s.text.clone())) {
                    all.push(s);
                }
            }
            all.sort_by(|a, b| b.created.cmp(&a.created));
            if store::save_snippets(meta, &all).is_ok() {
                let _ = fs::remove_file(&old_snips);
                log.push(format!("snippets.json nach {} verschoben.", meta.display()));
            }
        }
        if content.join("tags.json").is_file() {
            let mut onto = Ontology::load(meta);
            for (c, p) in Ontology::load(content).parents {
                onto.parents.entry(c).or_insert(p);
            }
            if onto.save(meta).is_ok() {
                let _ = fs::remove_file(content.join("tags.json"));
                log.push(format!("tags.json nach {} verschoben.", meta.display()));
            }
        }
    }
    // the transactions folder next to content holds only flat transaction files:
    // pull up files from year/month folders, move the old local pending list, drop old day logs
    let mut metas = vec![local_meta.clone()];
    if sides.len() > 1 {
        metas.push(sides[1].1.clone());
    }
    for meta in metas {
        let tx = meta.join(store::TX_DIR);
        let Ok(rd) = fs::read_dir(&tx) else { continue };
        let mut tidy = false;
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() {
                let n = move_tx_folder(&e.path(), &tx, Some(local_meta.as_path()));
                if n > 0 {
                    log.push(format!("{n} Transaktionsdatei(en) aus Unterordnern nach {} geholt.", tx.display()));
                }
                tidy = true;
            } else if name == "pending.json" && meta == local_meta {
                merge_pending_from(&e.path(), &local_meta);
                tidy = true;
            } else if is_old_day_log(&name) {
                let _ = fs::remove_file(e.path());
                tidy = true;
            }
        }
        if tidy && log.is_empty() {
            log.push(format!("Alte Unterordner in {} aufgeräumt.", tx.display()));
        }
    }
    log
}

// ---------------------------------------------------------------- repairing nested copies

/// Roots to check: the app's content folder and (if different) the sync folder.
fn repair_roots(cfg: &Config) -> Vec<PathBuf> {
    let mut roots = vec![cfg.content_root()];
    if !cfg.sync_dir.as_os_str().is_empty() && cfg.sync_dir.is_dir() && canon(&cfg.sync_dir) != canon(&roots[0]) {
        roots.push(cfg.sync_dir.clone());
    }
    roots
}

/// Folder names that mark a nested copy (`content/…` inside the content folder).
fn nest_names(cfg: &Config) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    names.insert("content".into());
    if let Some(last) = cfg.content_subdir.trim_matches('/').rsplit('/').next() {
        if !last.is_empty() {
            names.insert(last.to_string());
        }
    }
    names
}

fn strip_nest<'a>(d: &'a str, names: &BTreeSet<String>) -> Option<&'a str> {
    names.iter().find_map(|n| d.strip_prefix(&format!("{n}/")))
}

/// Article folders that sit one level too deep, e.g. `content/aws/x` inside the content folder
/// (left behind by an earlier version that synced a folder into itself).
pub fn nested_copies(cfg: &Config) -> Vec<PathBuf> {
    let names = nest_names(cfg);
    let mut out = Vec::new();
    for root in repair_roots(cfg) {
        for d in store::article_dirs(&root) {
            if strip_nest(&d, &names).is_some() {
                out.push(root.join(d));
            }
        }
    }
    out.sort();
    out
}

pub struct Repair {
    pub removed: usize,
    pub restored: Vec<String>,
    pub conflicts: Vec<String>,
    /// full paths of the copies that differ from their original (the person decides)
    pub conflict_paths: Vec<PathBuf>,
}

/// Same article in both folders, even when an earlier version rewrote the front matter
/// (quotes, tag spelling, `id:`, list style, trailing newline): same title, date, tags,
/// abstract, body, draft flag and further front matter fields, and the same other files.
fn same_article(cfg: &Config, a: &Path, b: &Path) -> bool {
    let read = |d: &Path| fs::read_to_string(d.join("index.md")).ok().map(|t| store::parse_article(&t, "", cfg));
    let (Some(x), Some(y)) = (read(a), read(b)) else { return false };
    let mut fa = dir_files(a);
    let mut fb = dir_files(b);
    fa.remove("index.md");
    fb.remove("index.md");
    fa == fb
        && x.title.trim() == y.title.trim()
        && x.date == y.date
        && store::normalize_tags(&x.tags) == store::normalize_tags(&y.tags)
        && x.abstract_.trim() == y.abstract_.trim()
        && x.body.trim() == y.body.trim()
        && x.draft == y.draft
        && x.extra == y.extra
}

/// Removes empty folders below `dir` (and `dir` itself when it ends up empty).
fn remove_empty_tree(dir: &Path) -> bool {
    let Ok(rd) = fs::read_dir(dir) else { return false };
    let mut empty = true;
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() {
            if !remove_empty_tree(&p) {
                empty = false;
            }
        } else if e.file_name() == ".DS_Store" {
            let _ = fs::remove_file(&p);
        } else {
            empty = false;
        }
    }
    empty && fs::remove_dir(dir).is_ok()
}

/// Settles one differing copy found by `repair_nested`: `keep_copy` puts the copy in place of
/// the original (noted as a change for the next sync), otherwise the copy is deleted.
pub fn resolve_copy(cfg: &Config, copy: &Path, keep_copy: bool) -> Result<String, String> {
    let names = nest_names(cfg);
    for root in repair_roots(cfg) {
        let Ok(rel) = copy.strip_prefix(&root) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let Some(rest) = strip_nest(&rel, &names) else { continue };
        let dst = root.join(rest);
        if keep_copy {
            if dst.exists() {
                fs::remove_dir_all(&dst).map_err(|e| format!("{}: {e}", dst.display()))?;
            }
            if let Some(parent) = dst.parent() {
                fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            fs::rename(copy, &dst).map_err(|e| format!("{}: {e}", copy.display()))?;
            if canon(&root) == canon(&cfg.content_root()) {
                if let Ok(t) = fs::read_to_string(dst.join("index.md")) {
                    let rel_dir = format!("{}{rest}", cfg.root_prefix());
                    let a = store::parse_article(&t, &rel_dir, cfg);
                    store::log_tx(cfg, &a, "updated")?;
                }
            }
        } else {
            fs::remove_dir_all(copy).map_err(|e| format!("{}: {e}", copy.display()))?;
        }
        prune_empty(copy, &root);
        for n in &names {
            remove_empty_tree(&root.join(n));
        }
        let pending: Vec<_> = store::load_pending(&cfg.meta_dir())
            .into_iter()
            .filter(|e| strip_nest(&e.dir(), &names).is_none())
            .collect();
        store::save_pending(&cfg.meta_dir(), &pending)?;
        return Ok(rest.to_string());
    }
    Err(format!("{} ist keine Kopie im Content- oder Sync-Ordner.", copy.display()))
}

/// Repairs nested copies: identical copies are removed, copies whose original is missing are
/// moved back to the original place, differing ones are left alone and reported.
/// Noted local changes that only concern these copies are dropped.
pub fn repair_nested(cfg: &Config) -> Result<Repair, String> {
    let names = nest_names(cfg);
    let mut rep = Repair { removed: 0, restored: Vec::new(), conflicts: Vec::new(), conflict_paths: Vec::new() };
    for root in repair_roots(cfg) {
        for _round in 0..8 {
            let dirs = store::article_dirs(&root);
            let mut cands: Vec<&String> = dirs.iter().filter(|d| strip_nest(d, &names).is_some()).collect();
            // shallow copies first, so deeper copies can take their place afterwards
            cands.sort_by_key(|d| d.matches('/').count());
            let mut changed = false;
            for d in cands {
                let rest = strip_nest(d, &names).unwrap_or(d);
                let (src, dst) = (root.join(d), root.join(rest));
                if !src.is_dir() {
                    continue;
                }
                if dst.join("index.md").exists() {
                    if same_dir(&src, &dst) || same_article(cfg, &src, &dst) {
                        fs::remove_dir_all(&src).map_err(|e| format!("{}: {e}", src.display()))?;
                        prune_empty(&src, &root);
                        rep.removed += 1;
                        changed = true;
                    } else if !rep.conflicts.contains(d) {
                        rep.conflicts.push(d.clone());
                        rep.conflict_paths.push(src.clone());
                    }
                } else {
                    if let Some(parent) = dst.parent() {
                        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                    }
                    if dst.exists() {
                        fs::remove_dir_all(&dst).map_err(|e| e.to_string())?;
                    }
                    fs::rename(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
                    prune_empty(&src, &root);
                    if !rep.restored.iter().any(|r| r == rest) {
                        rep.restored.push(rest.to_string());
                    }
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        // folders the copies left behind without any article in them
        for n in &names {
            remove_empty_tree(&root.join(n));
        }
    }
    // intermediate moves (copy of a copy) are not worth reporting
    rep.restored.retain(|r| strip_nest(r, &names).is_none());
    // forget noted changes that were only about the copies
    let pending: Vec<_> = store::load_pending(&cfg.meta_dir())
        .into_iter()
        .filter(|e| {
            let p = e.dir();
            let about_copy = strip_nest(&p, &names).is_some();
            let restored_delete = e.action == "deleted" && rep.restored.iter().any(|r| *r == p);
            !about_copy && !restored_delete
        })
        .collect();
    store::save_pending(&cfg.meta_dir(), &pending)?;
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HMB_FIXTURE=<copy of the blog's data folder> cargo test` – never point it at the real blog.
    #[test]
    fn cleanup_and_full_sync_on_copy() {
        let Ok(dir) = std::env::var("HMB_FIXTURE") else { return };
        let base = PathBuf::from(&dir);
        let broken = Config {
            data_dir: base.clone(),
            content_subdir: "content".into(),
            layout: store::Layout::Sections,
            sync_dir: base.join("content"),
            ..Default::default()
        };
        assert!(folder_problem(&broken).is_some(), "same folder must be refused");
        assert!(sync(&broken).is_err());
        let before = store::article_dirs(&base.join("content")).len();
        let copies = nested_copies(&broken);
        println!("{before} Artikelordner, davon {} zu tief", copies.len());
        let rep = repair_nested(&broken).unwrap();
        let after = store::article_dirs(&base.join("content"));
        println!("{} entfernt, {} zurückgelegt {:?}, Konflikte {:?}, übrig: {}", rep.removed, rep.restored.len(), rep.restored, rep.conflicts, after.len());
        for d in &after { println!("  {d}"); }
        println!("vorgemerkt: {:?}", store::load_pending(&base).iter().map(|e| format!("{} {}", e.action, e.path)).collect::<Vec<_>>());
        assert!(after.iter().all(|d| !d.starts_with("content/")));
        assert!(nested_copies(&broken).is_empty());

        // proper setup: own data folder for the app, blog content as sync folder
        let own = base.join("_hmb_own");
        let good = Config { data_dir: own.clone(), sync_dir: base.join("content"), client: "testmac".into(), ..broken.clone() };
        assert!(folder_problem(&good).is_none(), "{:?}", folder_problem(&good));
        let r = full_sync(&good).unwrap();
        println!("{}", r.log.join("\n"));
        let in_app = store::article_dirs(&own.join("content"));
        assert_eq!(in_app, after, "all blog articles must be in the app");
        let arts = store::load_articles(&good);
        assert_eq!(arts.len(), after.len());

        // a new local article goes into the blog
        let mut a = store::new_article(&good, "Neu aus der App", "shorts");
        a.body = "Hallo".into();
        store::save_article(&good, &a).unwrap();
        let r2 = sync(&good).unwrap();
        println!("{}", r2.log.join("\n"));
        assert!(base.join("content/shorts/neu-aus-der-app/index.md").exists());
    }
}

#[cfg(test)]
mod file_sync_tests {
    use super::*;

    fn setup(name: &str) -> (PathBuf, PathBuf, PathBuf, Config) {
        let t = std::env::temp_dir().join(format!("hmb-fsync-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let (data, blog) = (t.join("app"), t.join("site/content/post"));
        fs::create_dir_all(data.join("post")).unwrap();
        fs::create_dir_all(&blog).unwrap();
        fs::write(t.join("site/hugo.toml"), "x").unwrap();
        let cfg = Config {
            data_dir: data.clone(),
            content_subdir: "post".into(),
            layout: store::Layout::Dated,
            sync_dir: blog.clone(),
            client: "t".into(),
            ..Default::default()
        };
        (t, data.join("post"), blog, cfg)
    }

    fn w(p: &Path, s: &str) {
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, s).unwrap();
    }

    #[test]
    fn hand_added_pdf_is_kept_and_deletions_only_when_known() {
        let (t, app, blog, cfg) = setup("pdf");
        let art = "2026/12/18/ai-usage";
        w(&app.join(art).join("index.md"), "---\ntitle: AI\n---\nText\n");
        let r = sync(&cfg).unwrap();
        println!("{}", r.log.join("\n"));
        assert!(blog.join(art).join("index.md").exists());

        // a PDF is put next to the article in the blog by hand, the app changes the text
        w(&blog.join(art).join("AWS_News.pdf"), "%PDF-1.4 x");
        std::thread::sleep(std::time::Duration::from_millis(20));
        w(&app.join(art).join("index.md"), "---\ntitle: AI\n---\nText geändert\n");
        let r = sync(&cfg).unwrap();
        println!("{}", r.log.join("\n"));
        assert!(blog.join(art).join("AWS_News.pdf").exists(), "hand-added PDF must survive");
        assert!(app.join(art).join("AWS_News.pdf").exists(), "and is fetched into the app");
        assert!(fs::read_to_string(blog.join(art).join("index.md")).unwrap().contains("geändert"));
        assert_eq!(r.imported.len(), 1, "the PDF counts as news for the article");
        assert!(!t.join("site/transactions").exists(), "no transaction files any more");

        // a change in the blog comes into the app
        w(&blog.join(art).join("index.md"), "---\ntitle: AI\n---\nim Blog bearbeitet\n");
        sync(&cfg).unwrap();
        assert!(fs::read_to_string(app.join(art).join("index.md")).unwrap().contains("im Blog"));

        // deleting the PDF in the app (it was synced before) deletes it in the blog too
        fs::remove_file(app.join(art).join("AWS_News.pdf")).unwrap();
        sync(&cfg).unwrap();
        assert!(!blog.join(art).join("AWS_News.pdf").exists());

        // deleting the article in the blog removes it from the app, folders tidied up
        fs::remove_dir_all(blog.join("2026")).unwrap();
        w(&blog.join("2026/12/19/other/index.md"), "---\ntitle: Other\n---\n");
        let r = sync(&cfg).unwrap();
        println!("{}", r.log.join("\n"));
        assert!(!app.join(art).exists());
        assert!(app.join("2026/12/19/other/index.md").exists());
        let _ = fs::remove_dir_all(&t);
    }

    #[test]
    fn empty_side_never_wipes_the_other() {
        let (t, app, blog, cfg) = setup("empty");
        w(&app.join("2026/12/18/a/index.md"), "---\ntitle: A\n---\n");
        sync(&cfg).unwrap();
        fs::remove_dir_all(blog.join("2026")).unwrap();
        assert!(sync(&cfg).is_err(), "an emptied sync folder must not delete the app's articles");
        assert!(app.join("2026/12/18/a/index.md").exists());
        // full sync never deletes: it writes the article back
        full_sync(&cfg).unwrap();
        assert!(blog.join("2026/12/18/a/index.md").exists());
        let _ = fs::remove_dir_all(&t);
    }
}

#[cfg(test)]
mod safety_tests {
    use super::*;

    #[test]
    fn pending_never_deletes_originals() {
        let t = std::env::temp_dir().join(format!("hmb-safety-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let (data, blog) = (t.join("app"), t.join("blog"));
        for base in [data.join("content"), blog.clone()] {
            fs::create_dir_all(base.join("build/gplan")).unwrap();
            fs::write(base.join("build/gplan/index.md"), "---\ntitle: GPlan\n---\nText\n").unwrap();
        }
        let cfg = Config {
            data_dir: data.clone(),
            content_subdir: "content".into(),
            layout: store::Layout::Sections,
            sync_dir: blog.clone(),
            client: "t".into(),
            ..Default::default()
        };
        // a deletion that was about the nested copy, and one for an article that exists here
        let e = |p: &str| TxEntry {
            time: "2026-11-23T00:00:00+01:00".into(),
            id: "x".into(),
            action: "deleted".into(),
            path: p.into(),
            title: String::new(),
            client: "t".into(),
        };
        store::save_pending(&data, &[e("content/build/gplan"), e("build/gplan")]).unwrap();
        let r = sync(&cfg).unwrap();
        println!("{}", r.log.join("\n"));
        assert!(blog.join("build/gplan/index.md").exists(), "original in the blog must survive");
        assert!(data.join("content/build/gplan/index.md").exists());
        let _ = fs::remove_dir_all(&t);
    }
}

#[cfg(test)]
mod repair_tests {
    use super::*;

    #[test]
    fn repair_removes_copies_and_restores_missing_originals() {
        let t = std::env::temp_dir().join(format!("hmb-repair-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let c = t.join("content");
        let put = |rel: &str, txt: &str| {
            fs::create_dir_all(c.join(rel)).unwrap();
            fs::write(c.join(rel).join("index.md"), txt).unwrap();
        };
        put("aws/x", "A");
        put("content/aws/x", "A"); // identical copy
        put("content/content/aws/x", "A"); // copy of the copy
        put("content/genai/y", "Y"); // original deleted by mistake
        put("build/z", "Z1");
        put("content/build/z", "Z2"); // differs: keep, report
        let cfg = Config { data_dir: t.clone(), content_subdir: "content".into(), ..Default::default() };
        assert_eq!(nested_copies(&cfg).len(), 4);
        let r = repair_nested(&cfg).unwrap();
        let dirs = store::article_dirs(&c);
        println!("{} entfernt, zurück {:?}, Konflikte {:?}, übrig {:?}", r.removed, r.restored, r.conflicts, dirs);
        assert!(dirs.contains("aws/x") && dirs.contains("genai/y") && dirs.contains("build/z"));
        assert!(!dirs.contains("content/aws/x") && !dirs.contains("content/genai/y"));
        assert_eq!(r.conflicts, vec!["content/build/z".to_string()]);
        let _ = fs::remove_dir_all(&t);
    }
}

#[cfg(test)]
mod migrate_tests {
    use super::*;

    /// `HMB_MIGRATE=<copy of the blog's data folder> cargo test migrate -- --nocapture`
    #[test]
    fn migrate_moves_everything_next_to_content() {
        let Ok(dir) = std::env::var("HMB_MIGRATE") else { return };
        let base = PathBuf::from(dir);
        let cfg = Config {
            data_dir: base.clone(),
            content_subdir: "content".into(),
            layout: store::Layout::Sections,
            sync_dir: base.join("content"),
            ..Default::default()
        };
        let before = store::article_dirs(&base.join("content"));
        for l in migrate_layout(&cfg) {
            println!("{l}");
        }
        assert!(!base.join("content/transactions").exists());
        assert!(!base.join("content/snippets.json").exists());
        assert!(!base.join("content/tags.json").exists());
        let tx = base.join("transactions");
        for e in fs::read_dir(&tx).unwrap().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            println!("  transactions/{n}");
            assert!(e.path().is_file() && store::tx_stamp(&n).is_some(), "only flat transaction files: {n}");
        }
        assert_eq!(store::article_dirs(&base.join("content")), before, "articles untouched");
        println!("vorgemerkt: {}", store::load_pending(&base).len());
        assert!(migrate_layout(&cfg).is_empty(), "second run has nothing to do");
    }
}

#[cfg(test)]
mod migrate_synthetic_tests {
    use super::*;

    #[test]
    fn old_nested_transactions_become_flat_files_next_to_content() {
        let t = std::env::temp_dir().join(format!("hmb-migrate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let (app, blog) = (t.join("app"), t.join("site/content"));
        let w = |p: PathBuf, s: &str| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, s).unwrap();
        };
        w(blog.join("aws/x/index.md"), "---\ntitle: X\n---\n");
        w(blog.join("transactions/2026/11/2026-11-22_mac.json"), "{}");
        w(blog.join("transactions/transaction-2026-11-23-00-05.json"), "{\"client\":\"mac\",\"entries\":[]}");
        w(blog.join("snippets.json"), "[]");
        w(app.join("content/b/y/index.md"), "---\ntitle: Y\n---\n");
        w(app.join("transactions/2026/11/2026-11-22_mac.json"), "{}");
        w(app.join("transactions/pending.json"), "[]");
        let cfg = Config {
            data_dir: app.clone(),
            content_subdir: "content".into(),
            sync_dir: blog.clone(),
            ..Default::default()
        };
        println!("{:?}", migrate_layout(&cfg));
        let site_tx: Vec<String> = fs::read_dir(t.join("site/transactions")).unwrap().flatten()
            .map(|e| e.file_name().to_string_lossy().to_string()).collect();
        assert_eq!(site_tx, vec!["transaction-2026-11-23-00-05.json".to_string()]);
        assert!(!blog.join("transactions").exists() && !blog.join("snippets.json").exists());
        assert!(t.join("site/snippets.json").exists());
        assert!(!app.join("transactions/2026").exists() && !app.join("transactions/pending.json").exists());
        assert!(blog.join("aws/x/index.md").exists());
        // a sync copies the files directly and writes no transaction file
        let a = store::load_articles(&cfg).into_iter().next().unwrap();
        store::log_tx(&cfg, &a, "updated").unwrap();
        let r = sync(&cfg).unwrap();
        println!("{}", r.log.join("\n"));
        assert!(blog.join("b/y/index.md").exists());
        assert_eq!(fs::read_dir(t.join("site/transactions")).unwrap().count(), 1, "old files kept, none added");
        let _ = fs::remove_dir_all(&t);
    }
}


#[cfg(test)]
mod nested_content_tests {
    use super::*;

    #[test]
    fn files_in_hugo_content_move_to_site_root_for_sub_folder_sync() {
        let t = std::env::temp_dir().join(format!("hmb-nested-{}", std::process::id()));
        let _ = fs::remove_dir_all(&t);
        let site = t.join("pearls");
        let w = |p: PathBuf, s: &str| {
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, s).unwrap();
        };
        w(site.join("hugo.yaml"), "title: x");
        w(site.join("content/post/a/index.md"), "---\ntitle: A\n---\n");
        w(site.join("content/transactions/transaction-2026-11-25-10-27.json"), "{\"entries\":[]}");
        w(site.join("transactions/transaction-2026-11-23-11-38.json"), "{\"entries\":[]}");
        w(site.join("content/snippets.json"), "[]");
        w(site.join("content/tags.json"), "{\"parents\":{}}");
        let cfg = Config {
            data_dir: t.join("app"),
            content_subdir: "post".into(),
            sync_dir: site.join("content/post"),
            ..Default::default()
        };
        fs::create_dir_all(t.join("app/post")).unwrap();
        println!("{:?}", migrate_layout(&cfg));
        assert!(!site.join("content/transactions").exists());
        assert!(!site.join("content/snippets.json").exists() && !site.join("content/tags.json").exists());
        assert!(site.join("transactions/transaction-2026-11-25-10-27.json").exists());
        assert!(site.join("transactions/transaction-2026-11-23-11-38.json").exists());
        assert!(site.join("content/post/a/index.md").exists());
        let _ = fs::remove_dir_all(&t);
    }
}

#[cfg(test)]
mod rewritten_copy_tests {
    use super::*;

    /// `HMB_REPAIR_FIXTURE=<copy of a data folder>` (content in `post/`, a nested `post/post/…`
    /// copy whose front matter was rewritten) – never point it at the real blog.
    #[test]
    fn rewritten_copy_counts_as_same() {
        let Ok(dir) = std::env::var("HMB_REPAIR_FIXTURE") else { return };
        let base = PathBuf::from(&dir);
        let cfg = Config {
            data_dir: base.join("data"),
            content_subdir: "post".into(),
            sync_dir: base.join("sync"),
            ..Default::default()
        };
        println!("vorher: {:?}", nested_copies(&cfg));
        let r = repair_nested(&cfg).unwrap();
        println!("entfernt {}, zurück {:?}, Konflikte {:?}", r.removed, r.restored, r.conflicts);
        assert!(nested_copies(&cfg).is_empty());
        assert!(r.conflicts.is_empty());
        assert!(!base.join("data/post/post").exists());
        assert!(!base.join("sync/post").exists());
        assert!(base.join("data/post/2024/split-ctr-s3-objects/index.md").exists());
    }
}
