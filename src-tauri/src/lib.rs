//! DSpace Upload: point it at a folder, and it uploads every file to a DSpace
//! collection, with title = file name and description = the file's
//! modification time. For a PDF, the Subject and Keywords the scanning team
//! typed into it (year and faculty) are kept: the year as date issued, the
//! keywords as subject, and both as written in the description (see pdfmeta).
//! Site administrators upload directly; other accounts go through the
//! submission form, and if it requires a date issued and a type we do not
//! know, they get PLACEHOLDER_DATE and PLACEHOLDER_TYPE.
//! A ledger in the folder (.dspace-upload-ledger.jsonl, the same format as
//! examples/dspace-upload.py) makes runs resumable. Each item's description also
//! says which file it was made from ("Source file: <path in the folder>"), so a file
//! already in the collection (uploaded from another computer, or before the ledger
//! was lost) is found by its path, not just its name, and is not uploaded twice.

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
use tauri::{Emitter, Manager, State};
use tokio::sync::Mutex;

const LEDGER: &str = ".dspace-upload-ledger.jsonl";
/// Placeholders for required form fields we do not know: an obviously impossible
/// year and the generic type, so they are easy to find and correct later.
const PLACEHOLDER_DATE: &str = "2211";
const PLACEHOLDER_TYPE: &str = "Other";

#[derive(Default)]
pub(crate) struct AppState {
    /// the DSpace session of uploads, and their Stop
    ds: Mutex<Option<DSpace>>,
    cancel: Arc<AtomicBool>,
    /// a second session (the same login) and Stop for Check and Register, so that a DOI
    /// run can go on while an upload runs, e.g. on a collection that is ready while another
    /// one is still being uploaded
    pub(crate) ds_doi: Mutex<Option<DSpace>>,
    pub(crate) cancel_doi: Arc<AtomicBool>,
    /// the last DOI report written (for "Save report")
    last_report: std::sync::Mutex<Option<PathBuf>>,
    /// Crossref refusals of the same login in a row: (a fingerprint of system, login and
    /// password, kept in memory only; how many runs it was refused in). See doi.rs.
    pub(crate) cr_refusals: std::sync::Mutex<(u64, u32)>,
    /// every item of the repository as last listed (server, when, items), so that the check
    /// before an upload and the upload itself read the repository only once
    repo_cache: std::sync::Mutex<Option<(String, std::time::Instant, Vec<dspace::Existing>)>>,
    /// Some((installation id, language)) while "Enable telemetry" is ticked
    pub(crate) tele: std::sync::Mutex<Option<(String, String)>>,
    /// what the command line asked for (see `Startup`)
    pub(crate) startup: Startup,
}

/// Command-line options: `--folder PATH` (or a folder alone, as when one is dropped on the
/// app's icon) opens the app with that folder chosen and locked; `--test` makes a test
/// session: Crossref's live system cannot be used and telemetry events carry `test: true`.
#[derive(Default, Clone, Serialize, Debug, PartialEq)]
pub(crate) struct Startup {
    folder: Option<String>,
    pub(crate) test: bool,
    /// an option that was not understood, shown in the window
    error: Option<String>,
}

const USAGE: &str = "usage: dspace-upload-app [--test] [--folder PATH | PATH]";

fn parse_args(args: &[String]) -> Startup {
    let mut st = Startup::default();
    let mut folder = None;
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--test" {
            st.test = true;
        } else if a == "--folder" {
            i += 1;
            match args.get(i) {
                Some(f) => folder = Some(f.clone()),
                None => st.error = Some(format!("--folder needs a folder ({USAGE})")),
            }
        } else if let Some(f) = a.strip_prefix("--folder=") {
            folder = Some(f.to_string());
        } else if a.starts_with("-psn_") {
            // macOS adds this when the app is started from Finder
        } else if a.starts_with('-') {
            st.error = Some(format!("unknown option {a} ({USAGE})"));
        } else {
            folder = Some(a.clone());
        }
        i += 1;
    }
    if let Some(f) = folder {
        let p = Path::new(&f);
        if p.is_dir() {
            st.folder = Some(std::fs::canonicalize(p).map(|c| c.to_string_lossy().to_string()).unwrap_or(f));
        } else {
            st.error = Some(format!("not a folder: {f}"));
        }
    }
    st
}

#[tauri::command]
fn startup_options(state: State<'_, AppState>) -> Startup {
    state.startup.clone()
}

impl AppState {
    /// Send a telemetry event if the person has telemetry on (see telemetry.rs).
    pub(crate) fn tsend(&self, event: &str, mut props: Value) {
        let Some((install, lang)) = self.tele.lock().ok().and_then(|t| t.clone()) else { return };
        props["lang"] = lang.into();
        if self.startup.test {
            props["test"] = true.into();
        }
        telemetry::send(event, &install, props);
    }
}

/// The front end reports the checkbox (and the installation id and language) at start and
/// whenever they change; `started` sends the app_started event.
#[tauri::command]
fn set_telemetry(state: State<'_, AppState>, enabled: bool, install: String, lang: String, started: bool) {
    // switched off: one last event, so that silence means "off" and not "failing"
    let was_on = state.tele.lock().map(|t| t.is_some()).unwrap_or(false);
    if was_on && !enabled {
        // what was waiting is not sent now that the person has said no; only this last event
        telemetry::forget_queue();
        state.tsend("telemetry_off", json!({}));
    }
    if let Ok(mut t) = state.tele.lock() {
        *t = enabled.then_some((install, lang));
    }
    if started {
        state.tsend("app_started", json!({}));
    }
}

#[derive(Serialize, Clone)]
struct FileEntry {
    /// the path within the folder, with / (for display, the ledger and the description)
    rel: String,
    size: u64,
    mtime: i64,
    /// the real path (a name that is not valid UTF-8 cannot be rebuilt from `rel`)
    #[serde(skip)]
    path: PathBuf,
}

/// A PDF by its name: the extension .pdf in any case (Thesis.PDF too).
fn is_pdf(name: &str) -> bool {
    Path::new(name).extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// Files that are not documents: made by Windows, macOS or Office, not by people.
fn is_system_file(name: &str) -> bool {
    let l = name.to_lowercase();
    ["thumbs.db", "ehthumbs.db", "ehthumbs_vista.db", "desktop.ini", "icon\r"].contains(&l.as_str())
        || l.starts_with("~$")
        || l.starts_with('.')
        || l.ends_with(".lnk")
        || l.ends_with(".tmp")
}

#[cfg(windows)]
fn hidden_or_system(md: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    md.file_attributes() & (0x2 | 0x4) != 0 // FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM
}

#[cfg(not(windows))]
fn hidden_or_system(_md: &std::fs::Metadata) -> bool {
    false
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
    status: String, // checking | uploading | retrying | submitted | repaired | exists | changed | error | second-pass | finished | cancelled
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
            if e["status"] != "submitted" && e["status"] != "exists" && e["status"] != "changed" {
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

/// The files to upload: every file under `folder` but hidden and system ones, or with
/// `pdf_only` only those named *.pdf.
fn list_files(folder: &Path, pdf_only: bool) -> Vec<FileEntry> {
    let mut out = vec![];
    let walker = walkdir::WalkDir::new(folder)
        .sort_by_file_name()
        .follow_links(true)
        .into_iter()
        .filter_entry(|e| e.depth() == 0 || !(e.file_name().to_string_lossy().starts_with('.') || e.metadata().is_ok_and(|m| hidden_or_system(&m))));
    for e in walker.flatten() {
        let name = e.file_name().to_string_lossy();
        if !e.file_type().is_file() || is_system_file(&name) || (pdf_only && !is_pdf(&name)) {
            continue;
        }
        let Ok(md) = e.metadata() else { continue };
        let mtime = md
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0);
        let relp = e.path().strip_prefix(folder).unwrap_or(e.path());
        let rel = relp.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/");
        out.push(FileEntry { rel, size: md.len(), mtime, path: e.path().to_path_buf() });
    }
    out
}

fn pending(folder: &Path, base: &str, collection: &str, pdf_only: bool) -> (usize, Vec<FileEntry>) {
    let files = list_files(folder, pdf_only);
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
    if state.ds.try_lock().is_err() || state.ds_doi.try_lock().is_err() {
        return Err("an upload or DOI run is still going: stop it first".into());
    }
    // never the password
    let res = async {
        let mut ds = DSpace::login(&base, &user, &password).await?;
        let acc = ds.account().await?;
        // the DOI runs' session; once more after a moment if the server did not answer
        let mut ds_doi = match DSpace::login(&base, &user, &password).await {
            Ok(d) => d,
            Err(_) => {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                DSpace::login(&base, &user, &password).await?
            }
        };
        ds_doi.set_cancel(state.cancel_doi.clone());
        Ok::<_, String>((ds, ds_doi, acc))
    }
    .await;
    let mut props = json!({"server": dspace::normalise_base(&base), "email": user, "ok": res.is_ok()});
    match res {
        Ok((ds, ds_doi, acc)) => {
            props["collections"] = acc.collections.len().into();
            state.tsend("login", props);
            *state.ds.lock().await = Some(ds);
            *state.ds_doi.lock().await = Some(ds_doi);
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
async fn scan(state: State<'_, AppState>, folder: String, collection: String, pdf_only: bool) -> Result<Scan, String> {
    let base = state.ds.lock().await.as_ref().map(|d| d.base.clone()).unwrap_or_default();
    let (total, todo) = pending(Path::new(&folder), &base, &collection, pdf_only);
    Ok(Scan { total, done: total - todo.len(), bytes_todo: todo.iter().map(|f| f.size).sum(), todo })
}

/// Stop: the upload, or with `run: "doi"` the Check or Register; the other run goes on.
#[tauri::command]
fn cancel(state: State<'_, AppState>, run: Option<String>) {
    let flag = if run.as_deref() == Some("doi") { &state.cancel_doi } else { &state.cancel };
    flag.store(true, Ordering::SeqCst);
}

/// Forget the DSpace session (with the password it keeps in memory).
#[tauri::command]
async fn logout(state: State<'_, AppState>) -> Result<(), String> {
    let busy = || "an upload or DOI run is still going: stop it first".to_string();
    let mut g = state.ds.try_lock().map_err(|_| busy())?;
    let mut g2 = state.ds_doi.try_lock().map_err(|_| busy())?;
    *g = None;
    *g2 = None;
    Ok(())
}

/// Waits before each retry of a temporary error (network, timeout, 5xx, 408, 429).
const RETRY_DELAYS: [u64; 3] = [15, 60, 180];

enum Outcome {
    Uploaded(dspace::Uploaded, bool), // bool: an existing item without its file was repaired
    Exists(Option<String>, bool),     // the item and this file are already there (handle; true: in another collection)
    Changed(Option<String>),          // the item is there with a different file: this one changed since
}

/// The items already there, looked up by the file they were made from, by title and by the
/// file's modification time: the target collection's, and (to skip files whose item has been
/// moved to another collection once described) the rest of the repository's.
#[derive(Default)]
struct Index {
    items: Vec<dspace::Existing>,
    by_source: HashMap<String, usize>,
    by_title: HashMap<String, Vec<usize>>,
    by_mtime: HashMap<i64, Vec<usize>>,
    /// items outside the target collection
    outside: HashSet<String>,
}

impl Index {
    fn new(items: Vec<dspace::Existing>) -> Index {
        let mut ix = Index::default();
        for e in items {
            ix.add(e);
        }
        ix
    }

    /// The target collection's items, then every other item of the repository.
    fn with_repo(target: Vec<dspace::Existing>, all: &[dspace::Existing]) -> Index {
        let inside: HashSet<String> = target.iter().map(|e| e.uuid.clone()).collect();
        let mut ix = Index::new(target);
        for e in all.iter().filter(|e| !inside.contains(&e.uuid)) {
            ix.outside.insert(e.uuid.clone());
            ix.add(e.clone());
        }
        ix
    }

    fn add(&mut self, e: dspace::Existing) {
        let i = self.items.len();
        for s in &e.sources {
            self.by_source.entry(s.clone()).or_insert(i);
        }
        self.by_title.entry(e.title.clone()).or_default().push(i);
        for t in &e.mtimes {
            self.by_mtime.entry(*t).or_default().push(i);
        }
        self.items.push(e);
    }

    fn elsewhere(&self, uuid: &str) -> bool {
        self.outside.contains(uuid)
    }

    /// Items of ours made from a file with this modification time (to be confirmed by size):
    /// they find an item whose title and source line were changed when it was described.
    fn same_time(&self, mtime: i64) -> Vec<&dspace::Existing> {
        self.by_mtime.get(&mtime).map(|v| v.iter().map(|&i| &self.items[i]).collect()).unwrap_or_default()
    }

    /// The item made from this file: by its path in the folder; else (items made before the
    /// "Source file" line, or by the older script) an item of ours with the same title and no
    /// source recorded, which must then also have a file of the same size, or no file at all.
    fn candidates(&self, rel: &str, file_name: &str, title: &str) -> (Option<&dspace::Existing>, Vec<&dspace::Existing>) {
        if let Some(&i) = self.by_source.get(rel) {
            return (Some(&self.items[i]), vec![]);
        }
        let mut older: Vec<&dspace::Existing> = vec![];
        if let Some(&i) = self.by_source.get(file_name) {
            older.push(&self.items[i]);
        }
        for &i in self.by_title.get(title).map(Vec::as_slice).unwrap_or_default() {
            let e = &self.items[i];
            if e.ours && !e.sources.iter().any(|s| s.contains('/') || s.contains('.')) && !older.iter().any(|o| o.uuid == e.uuid) {
                older.push(e);
            }
        }
        (None, older)
    }
}

/// One file, one attempt: skip it if it is already in the collection, repair the item if it
/// is there without its file, report it if the file has changed since, otherwise upload it.
async fn attempt(ds: &mut DSpace, ix: &Index, collection: &str, f: &FileEntry, title: &str,
                 fields: &dspace::Fields<'_>) -> Result<Outcome, String> {
    let file_name = f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let (mine, older) = ix.candidates(&f.rel, &file_name, title);
    if let Some(e) = mine {
        let (sizes, bundle, handle) = ds.item_files(&e.uuid).await?;
        return Ok(if sizes.contains(&f.size) {
            Outcome::Exists(handle, ix.elsewhere(&e.uuid))
        } else if sizes.is_empty() {
            Outcome::Uploaded(ds.attach_file(&e.uuid, bundle, &f.path).await?, true)
        } else {
            Outcome::Changed(handle)
        });
    }
    let mut empty: Option<(String, Option<String>)> = None;
    let mut looked: HashSet<&str> = HashSet::new();
    for e in older {
        looked.insert(e.uuid.as_str());
        let (sizes, bundle, handle) = ds.item_files(&e.uuid).await?;
        if sizes.contains(&f.size) {
            return Ok(Outcome::Exists(handle, ix.elsewhere(&e.uuid)));
        }
        if sizes.is_empty() && empty.is_none() {
            empty = Some((e.uuid.clone(), bundle));
        }
    }
    // an item described since (its title and source line changed): the same file time, and a
    // file of the same name and size (time and size alone are not enough: two scans made in
    // the same second can have the same size)
    for e in ix.same_time(f.mtime).into_iter().filter(|e| e.ours && !looked.contains(e.uuid.as_str())) {
        let (held, handle) = ds.holds_file(&e.uuid, &file_name, f.size).await?;
        if held {
            return Ok(Outcome::Exists(handle, ix.elsewhere(&e.uuid)));
        }
    }
    if let Some((uuid, bundle)) = empty {
        return Ok(Outcome::Uploaded(ds.attach_file(&uuid, bundle, &f.path).await?, true));
    }
    let placeholders = [("dc.date.issued", PLACEHOLDER_DATE), ("dc.type", PLACEHOLDER_TYPE)];
    Ok(Outcome::Uploaded(ds.upload(collection, &f.path, title, fields, &placeholders).await?, false))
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
    /// already in the repository, in another collection (skipped)
    exists_elsewhere: usize,
    changed: usize,
    errors: usize,
    bytes: u64,
    second_pass: bool,
    route: Option<String>,
    error_classes: HashMap<String, usize>,
    pdfs_with_year: usize,
    pdfs_with_keywords: usize,
    pdfs_unreadable: usize,
}

/// Every item of the repository: as listed in the last 15 minutes on this server (by the check
/// before the upload), or listed afresh.
async fn repo_items(state: &AppState, ds: &mut DSpace, fresh: bool) -> Result<Vec<dspace::Existing>, String> {
    if !fresh
        && let Ok(c) = state.repo_cache.lock()
        && let Some((b, at, items)) = c.as_ref()
        && *b == ds.base
        && at.elapsed() < std::time::Duration::from_secs(15 * 60)
    {
        return Ok(items.clone());
    }
    let items = ds.items_all().await?;
    if let Ok(mut c) = state.repo_cache.lock() {
        *c = Some((ds.base.clone(), std::time::Instant::now(), items.clone()));
    }
    Ok(items)
}

/// The index files are matched against: the target collection's items and, unless the person
/// chose to upload them anyway, every other item of the repository.
async fn build_index(state: &AppState, ds: &mut DSpace, collection: &str, skip_elsewhere: bool, fresh: bool) -> Result<Index, String> {
    let target = ds.items_in(collection).await?;
    if !skip_elsewhere {
        return Ok(Index::new(target));
    }
    let all = repo_items(state, ds, fresh).await?;
    Ok(Index::with_repo(target, &all))
}

/// What the check before an upload found: of the files to upload, how many seem to be in the
/// target collection already, and how many in another collection (a few examples).
#[derive(Serialize)]
struct UploadCheck {
    todo: usize,
    in_collection: usize,
    elsewhere: usize,
    examples: Vec<String>,
}

/// Before an upload: list the whole repository once and say how many of the folder's files
/// seem to be there already, so that the window can offer to skip those in other collections.
/// A match here is by name or file time; the upload confirms each one by the file's size.
#[tauri::command]
async fn upload_check(state: State<'_, AppState>, folder: String, collection: String, pdf_only: bool) -> Result<UploadCheck, String> {
    let mut guard = state.ds.try_lock().map_err(|_| "another upload is still going: wait for it to finish or press Stop".to_string())?;
    let ds = guard.as_mut().ok_or("not logged in")?;
    let base = ds.base.clone();
    let (_, todo) = pending(Path::new(&folder), &base, &collection, pdf_only);
    let ix = build_index(&state, ds, &collection, true, true).await?;
    let mut out = UploadCheck { todo: todo.len(), in_collection: 0, elsewhere: 0, examples: vec![] };
    for f in &todo {
        let file_name = f.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let title = f.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| f.rel.clone());
        let (mine, older) = ix.candidates(&f.rel, &file_name, &title);
        let hit = mine.or_else(|| older.first().copied()).or_else(|| ix.same_time(f.mtime).into_iter().find(|e| e.ours));
        if let Some(e) = hit {
            if ix.elsewhere(&e.uuid) {
                out.elsewhere += 1;
                if out.examples.len() < 5 {
                    out.examples.push(f.rel.clone());
                }
            } else {
                out.in_collection += 1;
            }
        }
    }
    Ok(out)
}

#[tauri::command]
async fn upload(app: tauri::AppHandle, state: State<'_, AppState>, folder: String, collection: String, pdf_only: bool,
                skip_elsewhere: Option<bool>) -> Result<(), String> {
    let skip_elsewhere = skip_elsewhere.unwrap_or(true);
    let t0 = std::time::Instant::now();
    let mut stats = RunStats::default();
    let res = run_upload(&app, &state, &folder, &collection, pdf_only, skip_elsewhere, &mut stats).await;
    let base = state.ds.lock().await.as_ref().map(|d| d.base.clone()).unwrap_or_default();
    let mut props = json!(stats);
    props["server"] = base.into();
    props["collection"] = collection.into();
    props["pdf_only"] = pdf_only.into();
    // the folder's name only: its full path often has the computer's user name in it
    props["folder"] = Path::new(&folder).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().into();
    props["seconds"] = t0.elapsed().as_secs().into();
    props["cancelled"] = state.cancel.load(Ordering::SeqCst).into();
    if let Err(e) = &res {
        props["error"] = e.chars().take(300).collect::<String>().into();
    }
    state.tsend("run_finished", props);
    res
}

#[allow(clippy::too_many_arguments)]
async fn run_upload(app: &tauri::AppHandle, state: &State<'_, AppState>, folder: &str, collection: &str,
                    pdf_only: bool, skip_elsewhere: bool, stats: &mut RunStats) -> Result<(), String> {
    let collection = collection.to_string();
    let mut guard = state.ds.try_lock().map_err(|_| "another upload is still going: wait for it to finish or press Stop".to_string())?;
    state.cancel.store(false, Ordering::SeqCst);
    let cancel = state.cancel.clone();
    let folder = PathBuf::from(folder);
    let ds = guard.as_mut().ok_or("not logged in")?;
    ds.set_cancel(cancel.clone());
    let base = ds.base.clone();
    // without the ledger, a stopped run could not continue where it left off
    let ledger_path = folder.join(LEDGER);
    let mut ledger = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&ledger_path)
        .map_err(|e| format!("cannot write the list of uploaded files ({}): {e}. Copy the folder somewhere you can write to.", ledger_path.display()))?;
    let (_, todo) = pending(&folder, &base, &collection, pdf_only);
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
    let mut ix = build_index(state, ds, &collection, skip_elsewhere, false).await?;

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
            // what the failed attempts may have left in the collection
            if let Ok(fresh) = build_index(state, ds, &collection, skip_elsewhere, false).await {
                ix = fresh;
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

            let path = f.path.clone();
            let title = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| f.rel.clone());
            let mtime: DateTime<Local> = DateTime::from_timestamp(f.mtime, 0).unwrap_or_default().into();
            // the app's version as a short tag ("DSU0.4.5"); the fuller note goes into the provenance
            let mut description = format!("File last modified: {}\n{}{}\n{}", mtime.to_rfc3339_opts(chrono::SecondsFormat::Secs, false),
                                          dspace::SOURCE_LINE, f.rel, dspace::VERSION_TAG);

            // metadata typed into the PDF (not needed when the item is already there)
            let embedded = if ix.by_source.contains_key(&f.rel) {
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
                let r = attempt(ds, &ix, &collection, f, &title, &fields).await;
                match &r {
                    // Stop while the file was being sent
                    Err(e) if e == "cancelled" => {
                        p.status = "cancelled".into();
                        let _ = app.emit("progress", &p);
                        return Ok(());
                    }
                    Err(e) if dspace::is_transient(e) && tries <= RETRY_DELAYS.len() => {
                        // the item may have been made although the reply was lost: look again
                        // before trying, so the retry repairs it instead of making a second one
                        if dspace::may_have_created(e)
                            && let Ok(fresh) = build_index(state, ds, &collection, skip_elsewhere, false).await
                        {
                            ix = fresh;
                        }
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
                    if !repaired {
                        // a file with the same name later in this run is a different file
                        ix.add(dspace::Existing { uuid: u.item.clone(), title: title.clone(), sources: vec![f.rel.clone()], ours: true, mtimes: vec![f.mtime] });
                    }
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
                Ok(Outcome::Exists(handle, elsewhere)) => {
                    bytes_done += f.size;
                    stats.exists += 1;
                    // already in the repository, in another collection (e.g. described and moved)
                    if elsewhere {
                        stats.exists_elsewhere += 1;
                        entry["elsewhere"] = true.into();
                    }
                    p.status = if elsewhere { "exists_elsewhere".into() } else { "exists".into() };
                    p.handle = handle.clone();
                    entry["status"] = "exists".into();
                    entry["handle"] = handle.into();
                }
                Ok(Outcome::Changed(handle)) => {
                    // not uploaded again: replacing a file in a repository is a person's decision
                    bytes_done += f.size;
                    stats.changed += 1;
                    p.status = "changed".into();
                    p.handle = handle.clone();
                    entry["status"] = "changed".into();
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
            if let Err(e) = writeln!(ledger, "{}", entry) {
                return Err(format!("stopped: could not add to the list of uploaded files ({}): {e}", ledger_path.display()));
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{USAGE}\n  --folder PATH  open with this folder chosen; it cannot be changed in the window\n  --test         test session: Crossref's live system is off, telemetry events say test");
        return;
    }
    let startup = parse_args(&args);
    let test = startup.test;
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState { startup, ..Default::default() })
        .setup(move |app| {
            if let (true, Some(w)) = (test, app.get_webview_window("main")) {
                let _ = w.set_title("DSpace Upload — TEST");
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![login, logout, scan, upload, upload_check, cancel, set_telemetry, startup_options,
            doi::get_prefs, doi::set_prefs, doi::doi_check, doi::doi_register, doi::doi_update, doi::doi_save_report])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex(uuid: &str, title: &str, sources: &[&str], ours: bool) -> dspace::Existing {
        dspace::Existing { uuid: uuid.into(), title: title.into(), sources: sources.iter().map(|s| s.to_string()).collect(), ours, mtimes: vec![] }
    }

    #[test]
    fn index_finds_items_moved_to_another_collection() {
        // in the target collection: one item; elsewhere: a described item that kept its source
        // line, and one whose title and source line were changed (only its file time is left)
        let target = vec![ex("t1", "A", &["FacA/A.pdf"], true)];
        let mut described = ex("m2", "B", &[], true);
        described.mtimes = vec![1_700_000_000];
        let all = vec![ex("t1", "A", &["FacA/A.pdf"], true), ex("m1", "Une vraie thèse", &["FacA/B.pdf"], true), described];
        let ix = Index::with_repo(target, &all);
        let (mine, _) = ix.candidates("FacA/A.pdf", "A.pdf", "A");
        assert!(mine.is_some_and(|e| !ix.elsewhere(&e.uuid)));
        let (mine, _) = ix.candidates("FacA/B.pdf", "B.pdf", "B");
        assert!(mine.is_some_and(|e| e.uuid == "m1" && ix.elsewhere(&e.uuid)));
        let timed = ix.same_time(1_700_000_000);
        assert_eq!(timed.len(), 1);
        assert!(ix.elsewhere(&timed[0].uuid));
        // without the rest of the repository, a moved item is not found
        let only = Index::new(vec![ex("t1", "A", &["FacA/A.pdf"], true)]);
        assert!(only.candidates("FacA/B.pdf", "B.pdf", "B").0.is_none());
    }

    #[test]
    fn matching_by_path_not_name() {
        let ix = Index::new(vec![
            ex("a", "001", &["FacA/001.pdf"], true),
            ex("legacy", "thesis", &[], true),
            ex("manual", "report", &[], false),
        ]);
        // the same path: this item
        assert_eq!(ix.candidates("FacA/001.pdf", "001.pdf", "001").0.map(|e| e.uuid.as_str()), Some("a"));
        // the same name in another folder: a different file, nothing to match
        let (m, o) = ix.candidates("FacB/001.pdf", "001.pdf", "001");
        assert!(m.is_none() && o.is_empty());
        // older items without a source: candidates, to be checked by size
        assert_eq!(ix.candidates("x/thesis.pdf", "thesis.pdf", "thesis").1.len(), 1);
        // records not made by this app are never used
        assert!(ix.candidates("report.pdf", "report.pdf", "report").1.is_empty());
    }

    #[test]
    fn command_line() {
        let a = |v: &[&str]| parse_args(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>());
        assert_eq!(a(&[]), Startup::default());
        let here = std::fs::canonicalize(".").unwrap().to_string_lossy().to_string();
        let st = a(&["--test", "--folder", "."]);
        assert!(st.test && st.error.is_none());
        assert_eq!(st.folder.as_deref(), Some(here.as_str()));
        assert_eq!(a(&["--folder=."]).folder.as_deref(), Some(here.as_str()));
        assert_eq!(a(&["."]).folder.as_deref(), Some(here.as_str()));
        assert!(a(&["--folder"]).error.is_some());
        assert!(a(&["--live"]).error.is_some());
        let missing = a(&["--folder", "no/such/folder"]);
        assert!(missing.folder.is_none() && missing.error.is_some());
        assert_eq!(a(&["-psn_0_12345"]), Startup::default());
    }

    #[test]
    fn pdf_by_extension() {
        for n in ["a.pdf", "Thesis.PDF", "x.Pdf", "two.dots.pdf"] {
            assert!(is_pdf(n), "{n}");
        }
        for n in ["a.pdf.txt", "pdf", "a.docx", "a.pdfx", ".pdf"] {
            assert!(!is_pdf(n), "{n}");
        }
    }

    #[test]
    fn system_files() {
        for n in ["Thumbs.db", "desktop.ini", "~$draft.docx", ".DS_Store", "Shortcut.lnk"] {
            assert!(is_system_file(n), "{n}");
        }
        for n in ["001.pdf", "Mémoire.docx", "thesis.tmp.pdf"] {
            assert!(!is_system_file(n), "{n}");
        }
    }
}
