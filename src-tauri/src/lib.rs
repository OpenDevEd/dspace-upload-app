//! DSpace Upload: point it at a folder, and it uploads every file to a DSpace
//! collection, with title = file name and description = the file's
//! modification time. For a PDF, the Subject and Keywords the scanning team
//! typed into it (year and faculty) are kept: the year as date issued, the
//! keywords as subject, and both as written in the description (see pdfmeta).
//! Site administrators upload directly; other accounts go through the
//! submission form, and if it requires a date issued and a type we do not
//! know, they get PLACEHOLDER_DATE and PLACEHOLDER_TYPE.
//! A ledger in the folder (.dspace-upload-ledger.jsonl, the same format as
//! examples/dspace-upload.py) makes runs resumable, and files whose title is
//! already in the collection are skipped.

pub mod crossref;
mod doi;
pub mod dspace;
pub mod prefs;
pub mod pdfmeta;
pub mod telemetry;

use chrono::{DateTime, Local};
use dspace::{Account, DSpace};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, State};
use tokio::sync::Mutex;

const LEDGER: &str = ".dspace-upload-ledger.jsonl";
/// Placeholders for required form fields we do not know: an obviously impossible
/// year and the generic type, so they are easy to find and correct later.
const PLACEHOLDER_DATE: &str = "2211";
const PLACEHOLDER_TYPE: &str = "Other";

#[derive(Default)]
pub(crate) struct AppState {
    ds: Mutex<Option<DSpace>>,
    cancel: Arc<AtomicBool>,
    /// the last DOI report written (for "Save report")
    last_report: std::sync::Mutex<Option<PathBuf>>,
    /// Some((installation id, language)) while "Enable telemetry" is ticked
    tele: std::sync::Mutex<Option<(String, String)>>,
}

impl AppState {
    /// Send a telemetry event if the person has telemetry on (see telemetry.rs).
    pub(crate) fn tsend(&self, event: &str, mut props: Value) {
        let Some((install, lang)) = self.tele.lock().ok().and_then(|t| t.clone()) else { return };
        props["lang"] = lang.into();
        telemetry::send(event, &install, props);
    }
}

/// The front end reports the checkbox (and the installation id and language) at start and
/// whenever they change; `started` sends the app_started event.
#[tauri::command]
fn set_telemetry(state: State<'_, AppState>, enabled: bool, install: String, lang: String, started: bool) {
    if let Ok(mut t) = state.tele.lock() {
        *t = enabled.then_some((install, lang));
    }
    if started {
        state.tsend("app_started", json!({}));
    }
}

#[derive(Serialize, Clone)]
struct FileEntry {
    rel: String,
    size: u64,
    mtime: i64,
}

#[derive(Serialize, Clone)]
struct Scan {
    total: usize,
    done: usize,
    todo: Vec<FileEntry>,
    bytes_todo: u64,
}

#[derive(Serialize, Clone)]
struct Progress {
    index: usize,
    total: usize,
    file: String,
    status: String, // checking | uploading | retrying | submitted | repaired | exists | error | second-pass | finished | cancelled
    handle: Option<String>,
    archived: bool,
    error: Option<String>,
    seconds: f64,
    bytes_done: u64,
    bytes_total: u64,
}

fn ledger_done(folder: &Path, base: &str, collection: &str) -> HashSet<(String, u64, i64)> {
    let mut done = HashSet::new();
    if let Ok(s) = std::fs::read_to_string(folder.join(LEDGER)) {
        for line in s.lines() {
            let Ok(e) = serde_json::from_str::<Value>(line) else { continue };
            if e["status"] != "submitted" && e["status"] != "exists" {
                continue;
            }
            // only count uploads to this server and collection
            if e["base"].as_str().is_some_and(|b| b != base) || e["collection"].as_str().is_some_and(|c| c != collection) {
                continue;
            }
            done.insert((
                e["file"].as_str().unwrap_or_default().to_string(),
                e["size"].as_u64().unwrap_or(0),
                e["mtime"].as_i64().unwrap_or(0),
            ));
        }
    }
    done
}

fn list_files(folder: &Path) -> Vec<FileEntry> {
    let mut out = vec![];
    let walker = walkdir::WalkDir::new(folder)
        .sort_by_file_name()
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !e.file_name().to_string_lossy().starts_with('.'));
    for e in walker.flatten() {
        if !e.file_type().is_file() {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let rel = e.path().strip_prefix(folder).unwrap_or(e.path()).to_string_lossy().replace('\\', "/");
        out.push(FileEntry { rel, size: md.len(), mtime });
    }
    out
}

fn pending(folder: &Path, base: &str, collection: &str) -> (usize, Vec<FileEntry>) {
    let files = list_files(folder);
    let done = ledger_done(folder, base, collection);
    let total = files.len();
    let todo = files
        .into_iter()
        .filter(|f| !done.contains(&(f.rel.clone(), f.size, f.mtime)))
        .collect();
    (total, todo)
}

#[tauri::command]
async fn login(state: State<'_, AppState>, base: String, user: String, password: String) -> Result<Account, String> {
    // never the password
    let res = async {
        let mut ds = DSpace::login(&base, &user, &password).await?;
        let acc = ds.account().await?;
        Ok::<_, String>((ds, acc))
    }
    .await;
    let mut props = json!({"server": dspace::normalise_base(&base), "email": user, "ok": res.is_ok()});
    match res {
        Ok((ds, acc)) => {
            props["collections"] = acc.collections.len().into();
            state.tsend("login", props);
            *state.ds.lock().await = Some(ds);
            Ok(acc)
        }
        Err(e) => {
            props["error_class"] = telemetry::error_class(&e).into();
            props["error"] = e.chars().take(300).collect::<String>().into();
            state.tsend("login", props);
            Err(e)
        }
    }
}

#[tauri::command]
async fn scan(state: State<'_, AppState>, folder: String, collection: String) -> Result<Scan, String> {
    let base = state.ds.lock().await.as_ref().map(|d| d.base.clone()).unwrap_or_default();
    let (total, todo) = pending(Path::new(&folder), &base, &collection);
    Ok(Scan { total, done: total - todo.len(), bytes_todo: todo.iter().map(|f| f.size).sum(), todo })
}

#[tauri::command]
fn cancel(state: State<'_, AppState>) {
    state.cancel.store(true, Ordering::SeqCst);
}

/// Waits before each retry of a temporary error (network, timeout, 5xx, 408, 429).
const RETRY_DELAYS: [u64; 3] = [15, 60, 180];

enum Outcome {
    Uploaded(dspace::Uploaded, bool), // bool: an existing item without its file was repaired
    Exists(Option<String>),           // the item and its file are already there (handle)
}

/// One file, one attempt: skip it if it is already in the collection with its file, repair the
/// item if it is there without its file, otherwise upload it.
async fn attempt(ds: &mut DSpace, existing: &HashMap<String, String>, collection: &str, path: &Path,
                 title: &str, fields: &dspace::Fields<'_>) -> Result<Outcome, String> {
    if let Some(item) = existing.get(title) {
        let (has_file, bundle, handle) = ds.item_file(item).await?;
        if has_file {
            return Ok(Outcome::Exists(handle));
        }
        return Ok(Outcome::Uploaded(ds.attach_file(item, bundle, path).await?, true));
    }
    let placeholders = [("dc.date.issued", PLACEHOLDER_DATE), ("dc.type", PLACEHOLDER_TYPE)];
    Ok(Outcome::Uploaded(ds.upload(collection, path, title, fields, &placeholders).await?, false))
}

/// Sleep for `secs`, but give up early (false) if the person presses Stop.
pub(crate) async fn wait(cancel: &AtomicBool, secs: u64) -> bool {
    for _ in 0..secs {
        if cancel.load(Ordering::SeqCst) {
            return false;
        }
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
    }
    true
}

/// Counts for the run_finished telemetry event.
#[derive(Default, Serialize)]
struct RunStats {
    files: usize,
    submitted: usize,
    repaired: usize,
    exists: usize,
    errors: usize,
    bytes: u64,
    second_pass: bool,
    route: Option<String>,
    error_classes: HashMap<String, usize>,
    pdfs_with_year: usize,
    pdfs_with_keywords: usize,
    pdfs_unreadable: usize,
}

#[tauri::command]
async fn upload(app: tauri::AppHandle, state: State<'_, AppState>, folder: String, collection: String) -> Result<(), String> {
    let t0 = std::time::Instant::now();
    let mut stats = RunStats::default();
    let res = run_upload(&app, &state, &folder, &collection, &mut stats).await;
    let base = state.ds.lock().await.as_ref().map(|d| d.base.clone()).unwrap_or_default();
    let mut props = json!(stats);
    props["server"] = base.into();
    props["collection"] = collection.into();
    props["folder"] = folder.into();
    props["seconds"] = t0.elapsed().as_secs().into();
    props["cancelled"] = state.cancel.load(Ordering::SeqCst).into();
    if let Err(e) = &res {
        props["error"] = e.chars().take(300).collect::<String>().into();
    }
    state.tsend("run_finished", props);
    res
}

async fn run_upload(app: &tauri::AppHandle, state: &State<'_, AppState>, folder: &str, collection: &str,
                    stats: &mut RunStats) -> Result<(), String> {
    let collection = collection.to_string();
    state.cancel.store(false, Ordering::SeqCst);
    let cancel = state.cancel.clone();
    let folder = PathBuf::from(folder);
    let mut guard = state.ds.lock().await;
    let ds = guard.as_mut().ok_or("not logged in")?;
    let base = ds.base.clone();
    let (_, todo) = pending(&folder, &base, &collection);
    let total = todo.len();
    stats.files = total;
    let bytes_total: u64 = todo.iter().map(|f| f.size).sum();
    let mut bytes_done = 0u64;
    let blank = |index: usize, status: &str, bytes_done: u64| Progress {
        index, total, file: String::new(), status: status.into(), handle: None, archived: false,
        error: None, seconds: 0.0, bytes_done, bytes_total,
    };

    // items already in the collection (e.g. uploaded from another folder or computer)
    let _ = app.emit("progress", &blank(0, "checking", 0));
    let existing = ds.titles_in(&collection).await?;

    // first pass over all files; a second pass over the ones that still failed
    let mut queue: Vec<usize> = (0..todo.len()).collect();
    for pass in 1..=2 {
        let mut failed = vec![];
        if pass == 2 {
            if queue.is_empty() {
                break;
            }
            stats.second_pass = true;
            let _ = app.emit("progress", &blank(0, "second-pass", bytes_done));
            if !wait(&cancel, 60).await {
                let _ = app.emit("progress", &blank(0, "cancelled", bytes_done));
                return Ok(());
            }
        }
        for &i in &queue {
            let f = &todo[i];
            let mut p = Progress {
                index: i + 1, total, file: f.rel.clone(), status: "uploading".into(),
                handle: None, archived: false, error: None, seconds: 0.0, bytes_done, bytes_total,
            };
            if cancel.load(Ordering::SeqCst) {
                p.status = "cancelled".into();
                let _ = app.emit("progress", &p);
                return Ok(());
            }
            let _ = app.emit("progress", &p);

            let path = folder.join(&f.rel);
            let title = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| f.rel.clone());
            let mtime: DateTime<Local> = DateTime::from_timestamp(f.mtime, 0).unwrap_or_default().into();
            let mut description = format!("File last modified: {}", mtime.to_rfc3339_opts(chrono::SecondsFormat::Secs, false));

            // metadata typed into the PDF (not needed when the item is already there)
            let embedded = if existing.contains_key(&title) {
                pdfmeta::Embedded::default()
            } else {
                let pp = path.clone();
                tauri::async_runtime::spawn_blocking(move || pdfmeta::read(&pp)).await.unwrap_or_default()
            };
            if let Some(note) = embedded.note() {
                description = format!("{description}\n{note}");
            }
            let mut fields = vec![("dc.title", title.clone()), ("dc.description", description)];
            if let Some(y) = &embedded.year {
                fields.push(("dc.date.issued", y.clone()));
            }
            if let Some(k) = &embedded.keywords {
                fields.push(("dc.subject", k.clone()));
            }

            let t0 = std::time::Instant::now();
            let mut tries = 0;
            let res = loop {
                tries += 1;
                let r = attempt(ds, &existing, &collection, &path, &title, &fields).await;
                match &r {
                    Err(e) if dspace::is_transient(e) && tries <= RETRY_DELAYS.len() => {
                        let delay = RETRY_DELAYS[tries - 1];
                        p.status = "retrying".into();
                        p.error = Some(format!("{e} (retry {tries} of {} in {delay} s)", RETRY_DELAYS.len()));
                        let _ = app.emit("progress", &p);
                        if !wait(&cancel, delay).await {
                            p.status = "cancelled".into();
                            let _ = app.emit("progress", &p);
                            return Ok(());
                        }
                    }
                    _ => break r,
                }
            };
            p.seconds = (t0.elapsed().as_secs_f64() * 10.0).round() / 10.0;
            p.error = None;

            let mut entry = json!({
                "file": f.rel, "size": f.size, "mtime": f.mtime, "collection": collection, "base": base,
                "title": title, "at": Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
                "seconds": p.seconds, "attempts": tries, "pass": pass,
                "app": concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION")),
            });
            if !embedded.is_empty() {
                entry["embedded"] = json!(embedded);
            }
            stats.pdfs_with_year += embedded.year.is_some() as usize;
            stats.pdfs_with_keywords += embedded.keywords.is_some() as usize;
            stats.pdfs_unreadable += embedded.error.is_some() as usize;
            match res {
                Ok(Outcome::Uploaded(u, repaired)) => {
                    bytes_done += f.size;
                    if repaired { stats.repaired += 1 } else { stats.submitted += 1 }
                    stats.route = ds.route().map(String::from);
                    p.status = if repaired { "repaired".into() } else { "submitted".into() };
                    p.handle = u.handle.clone();
                    p.archived = u.archived;
                    entry["status"] = "submitted".into();
                    entry["repaired"] = repaired.into();
                    entry["archived"] = u.archived.into();
                    entry["item"] = u.item.into();
                    entry["handle"] = u.handle.into();
                    entry["bitstream"] = u.bitstream.into();
                    entry["checksum"] = u.checksum.into();
                    if !u.dropped.is_empty() {
                        // fields the collection's submission form has no place for
                        entry["not_set"] = u.dropped.into();
                    }
                }
                Ok(Outcome::Exists(handle)) => {
                    bytes_done += f.size;
                    stats.exists += 1;
                    p.status = "exists".into();
                    p.handle = handle.clone();
                    entry["status"] = "exists".into();
                    entry["handle"] = handle.into();
                }
                Err(e) => {
                    *stats.error_classes.entry(telemetry::error_class(&e)).or_default() += 1;
                    p.status = "error".into();
                    p.error = Some(e.clone());
                    entry["status"] = "error".into();
                    entry["error"] = e.into();
                    failed.push(i);
                }
            }
            p.bytes_done = bytes_done;
            if let Ok(mut lf) = std::fs::OpenOptions::new().create(true).append(true).open(folder.join(LEDGER)) {
                let _ = writeln!(lf, "{}", entry);
            }
            // the ledger entry (file name, title, embedded metadata, outcome; not the file itself)
            state.tsend("file", entry.clone());
            let _ = app.emit("progress", &p);
        }
        queue = failed;
    }
    stats.errors = queue.len();
    stats.bytes = bytes_done;
    let _ = app.emit("progress", &blank(total, "finished", bytes_done));
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![login, scan, upload, cancel, set_telemetry,
            doi::get_prefs, doi::set_prefs, doi::doi_check, doi::doi_register, doi::doi_save_report])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
