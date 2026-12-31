//! The DOI part of the app: go through the items of a collection (or the whole repository),
//! and for each item without a DOI either report what is known about it (Check) or
//! register a DOI for it (Register; theses whose metadata is complete).
//!
//! On Crossref's test system nothing is published and DSpace is not changed. On the live
//! system a DOI is added to the item (dc.identifier.doi) only after Crossref has accepted it.
//! Every run writes a CSV report; registrations also go into a ledger, and each batch sent to
//! Crossref is kept as XML, in the app's data folder.

use crate::crossref::{self, Candidate, Found, Kind};
use crate::prefs::{self, Prefs};
use crate::AppState;
use chrono::Local;
use serde::Serialize;
use serde_json::json;
use std::collections::BTreeMap;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use tauri::{Emitter, State};

/// One line of progress, sent to the window as a "doi" event.
#[derive(Serialize, Clone, Default)]
pub struct Row {
    pub index: usize,
    pub total: usize,
    pub handle: String,
    pub title: String,
    pub kind: String,
    /// per item: has_doi | doi_not_registered | doi_conflict | match | possible | none | not_searched | ready | not_ready |
    /// unsupported | uncatalogued | unknown_type | lookup_failed | registered | test_ok | failed | pending | not_sent;
    /// or a phase: scanning | depositing | waiting | finished | cancelled
    pub status: String,
    pub doi: Option<String>,
    pub detail: Option<String>,
    pub found: Option<Found>,
}

#[derive(Serialize, Clone, Default)]
pub struct Summary {
    pub counts: BTreeMap<String, usize>,
    pub report: String,
}

#[tauri::command]
pub fn get_prefs(app: tauri::AppHandle) -> Prefs {
    prefs::load(&app)
}

#[tauri::command]
pub fn set_prefs(app: tauri::AppHandle, prefs: Prefs) -> Result<(), String> {
    prefs::save(&app, &prefs)
}

/// Copy the last run's report to where the person chose to save it.
#[tauri::command]
pub fn doi_save_report(state: State<'_, AppState>, dest: String) -> Result<(), String> {
    let src = state.last_report.lock().ok().and_then(|r| r.clone()).ok_or("no report yet")?;
    std::fs::copy(&src, &dest).map_err(|e| format!("{dest}: {e}"))?;
    Ok(())
}

fn kind_name(k: &Kind) -> &'static str {
    match k {
        Kind::Dissertation => "thesis",
        Kind::Article => "article",
        Kind::Other => "other",
        Kind::Unknown => "unknown",
    }
}

fn csv(fields: &[String]) -> String {
    fields
        .iter()
        .map(|f| {
            // a cell starting with = + - @ would be run as a formula by spreadsheet programs
            let f = if f.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{f}") } else { f.clone() };
            if f.contains([',', '"', '\n', '\r']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f }
        })
        .collect::<Vec<_>>()
        .join(",")
}

const HEADER: [&str; 24] = [
    "handle", "uri", "kind", "dc_type", "title", "authors", "year", "publisher", "existing_doi", "status", "detail", "doi",
    "crossref_doi", "crossref_similarity", "crossref_title", "crossref_type", "crossref_container", "crossref_issn",
    "crossref_volume", "crossref_issue", "crossref_page", "crossref_year", "crossref_publisher", "crossref_authors",
];

struct Report {
    path: PathBuf,
    file: std::fs::File,
    /// telemetry as the run goes (None: telemetry off): a doi_item event per row worth knowing
    rt: Option<Realtime>,
}

/// Where and how a run's rows go to telemetry as they happen (not only in the summary at the end).
struct Realtime {
    install: String,
    lang: String,
    test: bool,
    run: &'static str,
    live: bool,
    server: String,
}

/// Rows sent at once: for Register and Update every outcome, for Check only what went wrong (a Check of
/// the whole repository would otherwise send thousands of events).
const REGISTER_ITEM_STATUSES: [&str; 10] = ["registered", "updated", "outdated", "test_ok", "failed", "pending", "not_sent", "doi_conflict", "match", "possible"];

fn realtime(state: &AppState, run: &'static str, live: bool, server: &str) -> Option<Realtime> {
    let (install, lang) = state.tele.lock().ok().and_then(|t| t.clone())?;
    Some(Realtime { install, lang, test: state.startup.test, run, live, server: server.to_string() })
}

/// For telemetry: the rows of the current Check or Register that went wrong (handle, DOI,
/// status, message), up to FAILURES_MAX, and how many of each kind. One DOI run at a time
/// (the ds_doi lock), so one list will do.
static FAILURES: std::sync::Mutex<Vec<serde_json::Value>> = std::sync::Mutex::new(Vec::new());
const FAILURES_MAX: usize = 50;
const FAILURE_STATUSES: [&str; 5] = ["failed", "lookup_failed", "doi_conflict", "pending", "not_sent"];

fn failures_reset() {
    if let Ok(mut f) = FAILURES.lock() {
        f.clear();
    }
}

/// The failures for the telemetry event: the first FAILURES_MAX rows, and the classes of all.
fn failures_props(props: &mut serde_json::Value) {
    let Ok(f) = FAILURES.lock() else { return };
    if f.is_empty() {
        return;
    }
    let mut classes: BTreeMap<String, usize> = BTreeMap::new();
    for r in f.iter() {
        *classes.entry(r["class"].as_str().unwrap_or("other").to_string()).or_default() += 1;
    }
    props["failures"] = serde_json::Value::Array(f.iter().take(FAILURES_MAX).cloned().collect());
    props["failure_classes"] = json!(classes);
}

/// The Crossref settings, for telemetry: everything but the password, so that a problem
/// with the login, prefix or depositor can be seen from here.
fn settings_props(cfg: &prefs::CrossrefPrefs) -> serde_json::Value {
    json!({
        "live": cfg.live, "prefix": cfg.prefix.trim(), "stem": cfg.stem.trim(), "user": cfg.user.trim(),
        "login_id": crossref::login_id(cfg), "depositor_name": cfg.depositor_name.trim(), "email": cfg.email.trim(),
        "institution": cfg.institution.trim(), "password_set": !cfg.password.is_empty(),
    })
}

impl Report {
    fn new(app: &tauri::AppHandle, what: &str) -> Result<Report, String> {
        let path = prefs::data_dir(app, "doi-reports")?.join(format!("{what}-{}.csv", Local::now().format("%Y%m%d-%H%M%S")));
        let mut file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        // a BOM so that spreadsheet programs read the accents correctly
        let _ = writeln!(file, "\u{feff}{}", HEADER.join(","));
        Ok(Report { path, file, rt: None })
    }

    fn add(&mut self, c: &Candidate, row: &Row) {
        if let Some(rt) = &self.rt {
            let send = if rt.run != "check" {
                REGISTER_ITEM_STATUSES.contains(&row.status.as_str())
            } else {
                FAILURE_STATUSES.contains(&row.status.as_str()) || row.status == "outdated"
            };
            if send {
                let mut props = json!({
                    "run": rt.run, "live": rt.live, "server": rt.server, "handle": c.handle,
                    "title": c.title.chars().take(120).collect::<String>(), "kind": kind_name(&c.kind), "doi": row.doi,
                    "status": row.status, "detail": row.detail.clone().unwrap_or_default().chars().take(300).collect::<String>(),
                    "lang": rt.lang,
                });
                if rt.test {
                    props["test"] = true.into();
                }
                crate::telemetry::send("doi_item", &rt.install, props);
            }
        }
        if FAILURE_STATUSES.contains(&row.status.as_str())
            && let Ok(mut f) = FAILURES.lock()
        {
            let detail: String = row.detail.clone().unwrap_or_default().chars().take(300).collect();
            f.push(json!({"handle": c.handle, "doi": row.doi, "status": row.status,
                          "class": crate::telemetry::error_class(&detail), "detail": detail}));
        }
        let f = row.found.clone().unwrap_or_default();
        let line = csv(&[
            c.handle.clone(), c.uri.clone(), kind_name(&c.kind).into(), c.dc_type.clone().unwrap_or_default(), c.title.clone(),
            c.authors.join("; "), c.year.clone().unwrap_or_default(), c.publisher.clone().unwrap_or_default(),
            c.doi.clone().unwrap_or_default(), row.status.clone(), row.detail.clone().unwrap_or_default(),
            row.doi.clone().unwrap_or_default(), f.doi, if row.found.is_some() { f.similarity.to_string() } else { String::new() },
            f.title, f.ctype, f.container, f.issn, f.volume, f.issue, f.page, f.year, f.publisher, f.authors,
        ]);
        if let Err(e) = writeln!(self.file, "{line}") {
            eprintln!("report {}: {e}", self.path.display());
        }
    }
}

fn wanted(kinds: &str, k: &Kind) -> bool {
    match kinds {
        "articles" => *k == Kind::Article,
        "theses" => *k == Kind::Dissertation,
        _ => true,
    }
}

/// Why a thesis cannot be registered yet: missing or wrong metadata, no dc.type (a guessed
/// thesis is never registered), or not public. Empty when it can be.
fn blockers(c: &Candidate) -> Vec<String> {
    let mut out = crossref::missing(c);
    if c.kind_guessed {
        out.push("dc.type (none: set it to Thesis to register this item)".into());
    }
    if let Some(why) = c.not_public {
        out.push(format!("not public ({why})"));
    }
    out
}

/// Put a registered DOI on the item: in place of the value its own DOI was written in (one that
/// was never registered, or a dc.identifier.doi with no DOI in it), else as a new dc.identifier.doi.
async fn set_doi(ds: &mut crate::dspace::DSpace, c: &Candidate, doi: &str) -> Result<(), String> {
    let v = format!("https://doi.org/{doi}");
    match &c.doi_value {
        Some((field, old)) => ds.replace_metadata(&c.uuid, field, old, &v).await,
        None => ds.add_metadata(&c.uuid, "dc.identifier.doi", &v).await,
    }
}

/// One Check or Register at a time (an upload has its own session and Stop, and can run alongside).
fn busy() -> String {
    "another DOI run is still going: wait for it to finish or press Stop".into()
}

/// Look for the item's title in Crossref, if the person asked for it (`on`). Off by default:
/// whether a thesis is a duplicate, or has a DOI elsewhere, is decided before it is published,
/// and a similar title alone must not hold it back. The checks of exact DOIs at doi.org
/// (never overwrite another item's DOI) do not depend on this.
async fn title_search(client: &reqwest::Client, c: &Candidate, mailto: &str, on: bool) -> Result<Option<Found>, String> {
    if on { crossref::lookup(client, c, Some(mailto)).await } else { Ok(None) }
}

/// Check: for each item without a DOI, what does Crossref know (with `search_titles`)? And is a DOI under our own
/// prefix really registered, for this item? Read-only: changes nothing.
#[tauri::command]
pub async fn doi_check(app: tauri::AppHandle, state: State<'_, AppState>, scope: Option<String>, kinds: String,
                       search_titles: bool) -> Result<Summary, String> {
    let mut guard = state.ds_doi.try_lock().map_err(|_| busy())?;
    state.cancel_doi.store(false, Ordering::SeqCst);
    let ds = guard.as_mut().ok_or("not logged in")?;
    let client = crossref::client();
    let cfg = prefs::load(&app).crossref;
    failures_reset();
    let mut report = Report::new(&app, "check")?;
    // telemetry as it goes: the start now, rows that went wrong as they come, a summary at the end
    report.rt = realtime(&state, "check", cfg.live, &ds.base);
    state.tsend("doi_started", json!({"run": "check", "kinds": kinds, "scope": scope, "server": ds.base, "search_titles": search_titles,
                                      "crossref": settings_props(&cfg)}));
    *state.last_report.lock().map_err(|e| e.to_string())? = Some(report.path.clone());
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let (mut page, mut index) = (0, 0);
    let mut cancelled = false;
    let res: Result<(), String> = async {
        'pages: loop {
            let (items, pages, total) = ds.items_page(scope.as_deref(), page).await?;
            for it in items {
                index += 1;
                if state.cancel_doi.load(Ordering::SeqCst) {
                    cancelled = true;
                    break 'pages;
                }
                let c = crossref::candidate(&it);
                if !wanted(&kinds, &c.kind) {
                    continue;
                }
                let kind = if c.kind_guessed { "thesis?" } else { kind_name(&c.kind) };
                let mut row = Row { index, total, handle: c.handle.clone(), title: c.title.clone(), kind: kind.into(), ..Default::default() };
                if let Some(d) = &c.doi {
                    row.status = "has_doi".into();
                    row.doi = Some(d.clone());
                    // a DOI under our own prefix: is it really registered, and for this item? And
                    // any DOI written as the item's own: is it registered at all (or only an idea)?
                    let ours = crossref::has_prefix(&cfg, d);
                    if ours || c.doi_value.is_some() {
                        match crossref::doi_target(&client, d).await {
                            Ok(Some(url)) if !ours => row.detail = Some(format!("registered (checked at doi.org), for {url}")),
                            Ok(Some(url)) if crossref::same_page(&url, &c.uri) => {
                                row.detail = Some("registered (checked at doi.org)".into());
                                if ours {
                                    match compare_record(&client, &c, d, &cfg.email).await {
                                        Some(Ok(why)) if !why.is_empty() => {
                                            row.status = "outdated".into();
                                            row.detail = Some(format!("Crossref record out of date ({}): Update Crossref records sends it again on the live system", why.join("; ")));
                                        }
                                        Some(Ok(_)) => row.detail = Some("registered (checked at doi.org); Crossref record matches DSpace".into()),
                                        Some(Err(e)) => row.detail = Some(format!("registered (checked at doi.org); Crossref record not compared: {e}")),
                                        None => {}
                                    }
                                }
                            }
                            Ok(Some(url)) => {
                                row.status = "doi_conflict".into();
                                row.detail = Some(format!("registered for another page: {url}"));
                            }
                            Ok(None) => {
                                row.status = "doi_not_registered".into();
                                let b = blockers(&c);
                                row.detail = Some(match c.kind {
                                    Kind::Dissertation if b.is_empty() => "Register gives this thesis a new DOI, which replaces this one in DSpace".into(),
                                    Kind::Dissertation => format!("a new DOI can be registered once it has: {}", b.join(", ")),
                                    _ => "not a DOI that resolves".into(),
                                });
                            }
                            Err(e) => row.detail = Some(format!("could not check at doi.org: {e}")),
                        }
                    }
                } else if c.uncatalogued {
                    // the title is a file name: nothing for Crossref to find, and nothing to register yet
                    row.status = "uncatalogued".into();
                } else {
                    let _ = app.emit("doi", &Row { status: "scanning".into(), ..row.clone() });
                    match title_search(&client, &c, &cfg.email, search_titles).await {
                        Ok(Some(f)) => {
                            row.status = f.verdict.clone();
                            row.doi = Some(f.doi.clone());
                            row.found = Some(f);
                        }
                        Ok(None) => {
                            let b = blockers(&c);
                            row.status = match c.kind {
                                Kind::Dissertation if b.is_empty() => "ready",
                                Kind::Dissertation => "not_ready",
                                Kind::Article if search_titles => "none",
                                Kind::Article => "not_searched",
                                Kind::Other => "unsupported",
                                Kind::Unknown => "unknown_type",
                            }
                            .into();
                            if c.kind == Kind::Other {
                                row.detail = c.dc_type.clone();
                            }
                            if c.kind == Kind::Dissertation && !b.is_empty() {
                                row.detail = Some(b.join(", "));
                            }
                        }
                        Err(e) => {
                            row.status = "lookup_failed".into();
                            row.detail = Some(e);
                        }
                    }
                }
                *counts.entry(row.status.clone()).or_default() += 1;
                report.add(&c, &row);
                let _ = app.emit("doi", &row);
            }
            page += 1;
            if page >= pages {
                break;
            }
        }
        Ok(())
    }
    .await;
    let _ = app.emit("doi", &Row { status: if cancelled { "cancelled" } else { "finished" }.into(), ..Default::default() });
    let mut props = json!({"kinds": kinds, "cancelled": cancelled, "counts": counts, "search_titles": search_titles, "crossref": settings_props(&cfg)});
    props["server"] = ds.base.clone().into();
    failures_props(&mut props);
    if let Err(e) = &res {
        props["error"] = e.chars().take(300).collect::<String>().into();
    }
    state.tsend("doi_check", props);
    res.map(|_| Summary { counts, report: report.path.display().to_string() })
}

/// After this many runs in a row in which Crossref refused the same login, Register does not
/// start again until the user or password is changed: a wrong login tried again and again
/// gets nowhere, and may get the account locked.
const MAX_REFUSALS: u32 = 3;

/// Which login a refusal was for: the system, login and password, hashed (in memory only).
fn login_fingerprint(cfg: &prefs::CrossrefPrefs) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    (cfg.live, crossref::login_id(cfg), &cfg.password).hash(&mut h);
    h.finish()
}

fn note_refusal(state: &AppState, cfg: &prefs::CrossrefPrefs) {
    if let Ok(mut r) = state.cr_refusals.lock() {
        let fp = login_fingerprint(cfg);
        *r = if r.0 == fp { (fp, r.1 + 1) } else { (fp, 1) };
    }
}

fn note_login_ok(state: &AppState) {
    if let Ok(mut r) = state.cr_refusals.lock() {
        *r = (0, 0);
    }
}

/// "Check existing records and update them if needed": for a thesis whose DOI (under our
/// prefix) is registered for its page, compare the record Crossref holds with DSpace, which
/// counts as right. Some(reasons) when it differs, Some(empty) when it matches, None when the
/// item does not qualify (not a typed thesis, or its metadata is not complete).
async fn compare_record(client: &reqwest::Client, c: &Candidate, doi: &str, mailto: &str) -> Option<Result<Vec<String>, String>> {
    if c.kind != Kind::Dissertation || c.kind_guessed || !blockers(c).is_empty() {
        return None;
    }
    Some(match crossref::record(client, doi, Some(mailto)).await {
        Ok(Some(w)) => Ok(crossref::outdated(c, &w)),
        Ok(None) => Err("Crossref has no record for it".into()),
        Err(e) => Err(e),
    })
}

/// Crossref takes batches; 20 records keep each one small enough to resend if needed.
const BATCH: usize = 20;
/// Wait for a batch's result: every 15 s, for up to 30 minutes.
const POLL_SECS: u64 = 15;
const POLL_TIMES: usize = 120;
/// After the connection broke while sending a batch: look for its result for 2 minutes.
const POLL_TIMES_UNSURE: usize = 8;

fn ledger(app: &tauri::AppHandle, entry: serde_json::Value) -> Result<(), String> {
    let d = prefs::data_dir(app, "doi")?;
    let path = d.join("ledger.jsonl");
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    writeln!(f, "{entry}").map_err(|e| format!("{}: {e}", path.display()))
}

/// Register: DOIs for theses without one whose metadata is complete (and, with `search_titles`,
/// that Crossref does not already seem to know); at most `limit` per run.
#[tauri::command]
pub async fn doi_register(app: tauri::AppHandle, state: State<'_, AppState>, scope: Option<String>, limit: usize,
                          live: bool, search_titles: bool) -> Result<Summary, String> {
    register_or_update(&app, &state, Job::Register { search_titles }, scope, limit, live).await
}

/// Update: records at Crossref that no longer match DSpace are sent again with the same DOI;
/// at most `limit` per run. Only theses whose DOI is in DSpace, under our prefix and registered
/// for the item's page. It never makes a DOI and never changes DSpace.
#[tauri::command]
pub async fn doi_update(app: tauri::AppHandle, state: State<'_, AppState>, scope: Option<String>, limit: usize,
                        live: bool) -> Result<Summary, String> {
    register_or_update(&app, &state, Job::Update, scope, limit, live).await
}

/// The two runs that send records to Crossref.
#[derive(Clone, Copy, PartialEq)]
enum Job {
    /// new DOIs only
    Register { search_titles: bool },
    /// existing DOIs only
    Update,
}

impl Job {
    fn name(self) -> &'static str {
        match self {
            Job::Register { .. } => "register",
            Job::Update => "update",
        }
    }
    fn search_titles(self) -> bool {
        self == Job::Register { search_titles: true }
    }
}

async fn register_or_update(app: &tauri::AppHandle, state: &State<'_, AppState>, job: Job, scope: Option<String>, limit: usize,
                            live: bool) -> Result<Summary, String> {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut server = String::new();
    failures_reset();
    let res = run_job(app, state, job, scope, limit, live, &mut counts, &mut server).await;
    // a telemetry event for every run, also when it was stopped or failed: the counts, the
    // Crossref settings (not the password) and the theses that failed, with Crossref's message
    let cfg = prefs::load(app).crossref;
    let mut props = json!({"live": live, "limit": limit, "counts": counts, "cancelled": state.cancel_doi.load(Ordering::SeqCst),
                           "search_titles": job.search_titles(), "crossref": settings_props(&cfg)});
    props["server"] = server.into();
    failures_props(&mut props);
    if let Err(e) = &res {
        props["error"] = e.chars().take(300).collect::<String>().into();
    }
    state.tsend(if job == Job::Update { "doi_update" } else { "doi_register" }, props);
    res
}

#[allow(clippy::too_many_arguments)]
async fn run_job(app: &tauri::AppHandle, state: &State<'_, AppState>, job: Job, scope: Option<String>, limit: usize, live: bool,
                 counts: &mut BTreeMap<String, usize>, server: &mut String) -> Result<Summary, String> {
    let mut guard = state.ds_doi.try_lock().map_err(|_| busy())?;
    state.cancel_doi.store(false, Ordering::SeqCst);
    let cfg = prefs::load(app).crossref;
    if cfg.live && state.startup.test {
        return Err("this is a test session (--test): Crossref's live system is not used".into());
    }
    // the window says which system it means; the saved settings must say the same
    if cfg.live != live {
        return Err("the Crossref system chosen in the window is not the one in the saved settings: save the settings and try again".into());
    }
    let host = crossref::host(cfg.live);
    let miss = crossref::settings_missing(&cfg);
    if !miss.is_empty() {
        return Err(format!("crossref settings missing: {}", miss.join(", ")));
    }
    if let Ok(r) = state.cr_refusals.lock()
        && r.0 == login_fingerprint(&cfg)
        && r.1 >= MAX_REFUSALS
    {
        let system = if cfg.live { "live" } else { "test" };
        return Err(format!("Crossref ({system} system) has refused this login {} times in a row: check the user and password in the \
                            Crossref settings and save them, then try again. The app does not try a refused login more often, so that \
                            the account is not locked.", r.1));
    }
    let ds = guard.as_mut().ok_or("not logged in")?;
    *server = ds.base.clone();
    let client = crossref::client();
    let mut report = Report::new(app, &format!("{}-{}", job.name(), if cfg.live { "live" } else { "test" }))?;
    // telemetry as it goes: the start now, each thesis's outcome as it comes, a summary at the end
    report.rt = realtime(state, job.name(), cfg.live, &ds.base);
    state.tsend("doi_started", json!({"run": job.name(), "live": cfg.live, "limit": limit, "scope": scope, "server": ds.base,
                                      "search_titles": job.search_titles(), "crossref": settings_props(&cfg)}));
    *state.last_report.lock().map_err(|e| e.to_string())? = Some(report.path.clone());
    let summary = |counts: &BTreeMap<String, usize>, report: &Report| Summary { counts: counts.clone(), report: report.path.display().to_string() };
    let base = ds.base.clone();
    let log = |row: &mut Row, c: &Candidate, doi: &str, batch: Option<&str>| {
        if let Err(e) = ledger(app, json!({
            "at": Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false), "live": cfg.live, "crossref": host, "batch": batch,
            "doi": doi, "handle": c.handle, "item": c.uuid, "title": c.title, "status": row.status, "detail": row.detail,
            "server": base, "app": concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION")),
        })) {
            let d = row.detail.take().map(|d| format!("{d}; ")).unwrap_or_default();
            row.detail = Some(format!("{d}not recorded in the ledger: {e}"));
        }
    };

    // 1. choose the items; every thesis looked at is listed, also the ones left alone
    let mut chosen: Vec<(Candidate, String)> = vec![];
    // DOIs chosen to update an outdated Crossref record (same DOI, sent again), and why
    let mut updates: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let (mut page, mut index) = (0, 0);
    'pages: loop {
        let (items, pages, total) = ds.items_page(scope.as_deref(), page).await?;
        for it in items {
            index += 1;
            if state.cancel_doi.load(Ordering::SeqCst) {
                let _ = app.emit("doi", &Row { status: "cancelled".into(), ..Default::default() });
                return Ok(summary(counts, &report));
            }
            let c = crossref::candidate(&it);
            if c.kind != Kind::Dissertation {
                continue;
            }
            // Update is only about DOIs under our prefix that are in DSpace already
            if job == Job::Update && !c.doi.as_deref().is_some_and(|d| crossref::has_prefix(&cfg, d)) {
                continue;
            }
            let kind = if c.kind_guessed { "thesis?" } else { "thesis" };
            let mut row = Row { index, total, handle: c.handle.clone(), title: c.title.clone(), kind: kind.into(), ..Default::default() };
            let b = blockers(&c);
            let mut pick: Option<String> = None;
            // a DOI written as the item's own that was never registered (an idea, not a DOI):
            // the item is treated as having none, and the new DOI replaces it in DSpace
            let mut stale: Option<String> = None;
            let mut decided = false;
            if let Some(d) = c.doi.clone() {
                row.doi = Some(d.clone());
                row.status = "has_doi".into();
                decided = true;
                // a DOI from elsewhere is left alone; one under our prefix must really be
                // registered, for this item; one written as the item's own must be registered at all
                let ours = crossref::has_prefix(&cfg, &d);
                if ours || c.doi_value.is_some() {
                    let _ = app.emit("doi", &Row { status: "scanning".into(), ..row.clone() });
                    match crossref::doi_target(&client, &d).await {
                        Ok(Some(_)) if !ours => {}
                        Ok(Some(url)) if crossref::same_page(&url, &c.uri) => {
                            row.detail = Some("registered (checked at doi.org)".into());
                            // DSpace counts as right: an outdated Crossref record is sent again
                            if job == Job::Update {
                                match compare_record(&client, &c, &d, &cfg.email).await {
                                    Some(Ok(why)) if !why.is_empty() && cfg.live => {
                                        row.detail = Some(format!("update: {}", why.join("; ")));
                                        updates.insert(d.clone(), why);
                                        pick = Some(d.clone());
                                    }
                                    Some(Ok(why)) if !why.is_empty() => {
                                        row.status = "outdated".into();
                                        row.detail = Some(format!("Crossref record out of date ({}): sent again by an Update on the live system", why.join("; ")));
                                    }
                                    Some(Ok(_)) => row.detail = Some("registered (checked at doi.org); Crossref record matches DSpace".into()),
                                    Some(Err(e)) => row.detail = Some(format!("registered (checked at doi.org); Crossref record not compared: {e}")),
                                    None => row.detail = Some(format!("registered (checked at doi.org); Crossref record not compared: {}", b.join(", "))),
                                }
                            }
                        }
                        Ok(Some(url)) => {
                            row.status = "doi_conflict".into();
                            row.detail = Some(format!("registered for another page: {url}"));
                        }
                        // Update never makes a DOI
                        Ok(None) if job == Job::Update => {
                            row.status = "doi_not_registered".into();
                            row.detail = Some("no record at Crossref to update".into());
                        }
                        Ok(None) if c.doi_value.is_some() => {
                            stale = Some(d);
                            row.doi = None;
                            decided = false;
                        }
                        Ok(None) => {
                            row.status = "doi_not_registered".into();
                            row.detail = Some("in a citation, not the item's own identifier: left alone".into());
                        }
                        Err(e) => {
                            row.status = "lookup_failed".into();
                            row.detail = Some(format!("could not check at doi.org: {e}"));
                        }
                    }
                }
            }
            let note = |row: &mut Row| {
                if let Some(old) = &stale {
                    let d = row.detail.take().map(|d| format!("; {d}")).unwrap_or_default();
                    row.detail = Some(format!("its DOI {old} was never registered: a new DOI replaces it{d}"));
                }
            };
            if decided {
                // the row says it all: registered, a conflict, a DOI from elsewhere, or a failed lookup
            } else if !b.is_empty() {
                row.status = "not_ready".into();
                row.detail = Some(b.join(", "));
                note(&mut row);
            } else if let Some(ours) = crossref::doi_for(&cfg, &c.handle) {
                let _ = app.emit("doi", &Row { status: "scanning".into(), ..row.clone() });
                // live: is our DOI for this item registered already? Either an earlier run was
                // stopped or cut off while waiting for Crossref (it points here: only DSpace
                // lacks it), or another item has the same DOI (it points elsewhere: never overwrite)
                let earlier = if cfg.live { crossref::doi_target(&client, &ours).await } else { Ok(None) };
                match earlier {
                    Ok(Some(url)) if crossref::same_page(&url, &c.uri) => {
                        row.doi = Some(ours.clone());
                        match set_doi(ds, &c, &ours).await {
                            Ok(()) => {
                                row.status = "registered".into();
                                row.detail = Some("registered with Crossref in an earlier run; now added to DSpace".into());
                            }
                            Err(e) => {
                                row.status = "failed".into();
                                row.detail = Some(format!("registered with Crossref in an earlier run, but not added to DSpace: {e}"));
                            }
                        }
                        log(&mut row, &c, &ours, None);
                    }
                    Ok(Some(url)) => {
                        row.status = "doi_conflict".into();
                        row.doi = Some(ours.clone());
                        row.detail = Some(format!("the DOI this item would get is already registered for another page ({url}): not sent"));
                    }
                    Err(e) => {
                        row.status = "lookup_failed".into();
                        row.detail = Some(format!("could not check at doi.org: {e}"));
                    }
                    Ok(None) => match title_search(&client, &c, &cfg.email, job.search_titles()).await {
                        Ok(Some(f)) => {
                            row.status = f.verdict.clone();
                            row.doi = Some(f.doi.clone());
                            row.found = Some(f);
                        }
                        Ok(None) => {
                            pick = Some(ours);
                            note(&mut row);
                        }
                        Err(e) => {
                            row.status = "lookup_failed".into();
                            row.detail = Some(e);
                        }
                    },
                }
            } else {
                row.status = "not_ready".into();
                row.detail = Some("handle".into());
            }
            if let Some(doi) = pick {
                row.status = "ready".into();
                row.doi = Some(doi.clone());
                let _ = app.emit("doi", &row);
                chosen.push((c, doi));
                if chosen.len() >= limit {
                    break 'pages;
                }
                continue;
            }
            *counts.entry(row.status.clone()).or_default() += 1;
            report.add(&c, &row);
            let _ = app.emit("doi", &row);
        }
        page += 1;
        if page >= pages {
            break;
        }
    }

    // 2. send them to Crossref in batches, and wait for each batch's result (never more than the limit)
    chosen.truncate(limit.max(1));
    let batches_dir = prefs::data_dir(app, "doi-batches")?;
    let total = chosen.len();
    for (n, batch) in chosen.chunks(BATCH).enumerate() {
        let first = n * BATCH + 1;
        // Stop: nothing more is sent (what was sent cannot be called back)
        if state.cancel_doi.load(Ordering::SeqCst) {
            for (c, doi) in &chosen[n * BATCH..] {
                let mut row = Row { index: first, total, handle: c.handle.clone(), title: c.title.clone(), kind: "thesis".into(),
                                    doi: Some(doi.clone()), status: "not_sent".into(), detail: Some("stopped before sending".into()), ..Default::default() };
                *counts.entry(row.status.clone()).or_default() += 1;
                log(&mut row, c, doi, None);
                report.add(c, &row);
                let _ = app.emit("doi", &row);
            }
            let _ = app.emit("doi", &Row { status: "cancelled".into(), ..Default::default() });
            return Ok(summary(counts, &report));
        }
        let batch_id = format!("{}-{}-{}-{}", if cfg.live { "live" } else { "test" }, cfg.stem.trim(), Local::now().format("%Y%m%d%H%M%S"), n + 1);
        let pairs: Vec<(&Candidate, String)> = batch.iter().map(|(c, d)| (c, d.clone())).collect();
        let xml = crossref::batch_xml(&cfg, &pairs, &batch_id, &Local::now().format("%Y%m%d%H%M%S%3f").to_string());
        let mut notes: Vec<String> = vec![];
        if let Err(e) = std::fs::write(batches_dir.join(format!("{batch_id}.xml")), &xml) {
            notes.push(format!("batch XML not saved: {e}"));
        }
        let _ = app.emit("doi", &Row { index: first, total, status: "depositing".into(), detail: Some(format!("{host} {batch_id}")), ..Default::default() });

        let mut outcome: Option<Vec<crossref::RecordResult>> = None;
        let mut error: Option<String> = None;
        // Ok(true): sent; Ok(false): perhaps sent (the connection broke); Err: not sent
        let sent: Result<bool, String> = match crossref::deposit(&client, &cfg, &batch_id, xml).await {
            Ok(()) => {
                note_login_ok(state);
                Ok(true)
            }
            Err(e) if e.starts_with("network:") => {
                error = Some(e);
                Ok(false)
            }
            Err(e) => Err(e),
        };
        if let Ok(sure) = sent {
            for _ in 0..if sure { POLL_TIMES } else { POLL_TIMES_UNSURE } {
                let _ = app.emit("doi", &Row { index: first, total, status: "waiting".into(), detail: Some(batch_id.clone()), ..Default::default() });
                if !crate::wait(&state.cancel_doi, POLL_SECS).await {
                    break;
                }
                match crossref::result(&client, &cfg, &batch_id).await {
                    Ok(Some((r, raw))) => {
                        if let Err(e) = std::fs::write(batches_dir.join(format!("{batch_id}.result.xml")), raw) {
                            notes.push(format!("Crossref's result not saved: {e}"));
                        }
                        outcome = Some(r);
                        break;
                    }
                    Ok(None) => {}
                    // a refused login is not tried again and again while waiting
                    Err(e) if crossref::is_login_refused(&e) => {
                        note_refusal(state, &cfg);
                        error = Some(e);
                        break;
                    }
                    Err(e) => error = Some(e),
                }
            }
        }
        let refused = matches!(&sent, Err(e) if crossref::is_login_refused(e));
        if refused {
            note_refusal(state, &cfg);
        }
        let whole_batch = outcome.as_deref().and_then(crossref::batch_message);

        for (c, doi) in batch {
            let mut row = Row { index: first, total, handle: c.handle.clone(), title: c.title.clone(), kind: "thesis".into(),
                                doi: Some(doi.clone()), ..Default::default() };
            match outcome.as_ref().map(|rs| rs.iter().find(|r| r.doi.eq_ignore_ascii_case(doi))) {
                Some(Some(r)) if r.ok => {
                    // a "Warning" is registered too, with a remark worth reading
                    if !r.msg.is_empty() && !r.msg.to_lowercase().starts_with("successfully") {
                        row.detail = Some(r.msg.clone());
                    }
                    // DSpace is changed only on the live system, and only if it lacks the DOI: it
                    // is added, or replaces one that was never registered
                    if let Some(why) = updates.get(doi) {
                        // an existing record sent again: DSpace already has the DOI
                        row.status = "updated".into();
                        let remark = row.detail.take().map(|d| format!("; {d}")).unwrap_or_default();
                        row.detail = Some(format!("Crossref record updated: {}{remark}", why.join("; ")));
                    } else if cfg.live && c.doi.as_deref().is_some_and(|d| d.eq_ignore_ascii_case(doi)) {
                        row.status = "registered".into();
                    } else if cfg.live {
                        match set_doi(ds, c, doi).await {
                            Ok(()) => row.status = "registered".into(),
                            Err(e) => {
                                row.status = "failed".into();
                                row.detail = Some(format!("registered with Crossref, but not added to DSpace: {e} (the next Register adds it)"));
                            }
                        }
                    } else {
                        row.status = "test_ok".into();
                    }
                }
                Some(Some(r)) => {
                    row.status = "failed".into();
                    row.detail = Some(r.msg.clone());
                }
                Some(None) => {
                    row.status = "failed".into();
                    row.detail = Some(match &whole_batch {
                        Some(m) => format!("Crossref refused the whole batch {batch_id}: {m}"),
                        None => "not in Crossref's result".into(),
                    });
                }
                None => match &sent {
                    Err(e) => {
                        row.status = "failed".into();
                        row.detail = Some(e.clone());
                    }
                    Ok(true) => {
                        row.status = "pending".into();
                        let last = error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default();
                        row.detail = Some(format!("batch {batch_id}: Crossref has not finished; running it again later is safe{last}"));
                    }
                    Ok(false) => {
                        row.status = "pending".into();
                        let last = error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default();
                        row.detail = Some(format!("batch {batch_id}: the connection broke while sending, Crossref may have it; running it again later is safe{last}"));
                    }
                },
            }
            if !notes.is_empty() {
                let d = row.detail.take().map(|d| format!("{d}; ")).unwrap_or_default();
                row.detail = Some(format!("{d}{}", notes.join("; ")));
            }
            *counts.entry(row.status.clone()).or_default() += 1;
            log(&mut row, c, doi, Some(&batch_id));
            report.add(c, &row);
            let _ = app.emit("doi", &row);
        }
        // Crossref refused the login: send nothing more with it (the theses left are listed)
        if refused {
            for (c, doi) in &chosen[((n + 1) * BATCH).min(chosen.len())..] {
                let mut row = Row { index: first, total, handle: c.handle.clone(), title: c.title.clone(), kind: "thesis".into(),
                                    doi: Some(doi.clone()), status: "not_sent".into(),
                                    detail: Some("not sent: Crossref refused the login (see above)".into()), ..Default::default() };
                *counts.entry(row.status.clone()).or_default() += 1;
                log(&mut row, c, doi, None);
                report.add(c, &row);
                let _ = app.emit("doi", &row);
            }
            let _ = app.emit("doi", &Row { status: "finished".into(), ..Default::default() });
            return Ok(summary(counts, &report));
        }
        if state.cancel_doi.load(Ordering::SeqCst) {
            // the batches not sent yet are listed at the top of the next round
            continue;
        }
    }
    let cancelled = state.cancel_doi.load(Ordering::SeqCst);
    let _ = app.emit("doi", &Row { status: if cancelled { "cancelled" } else { "finished" }.into(), ..Default::default() });
    Ok(summary(counts, &report))
}

#[cfg(test)]
mod telemetry_tests {
    use super::*;

    #[test]
    fn login_fingerprint_changes_with_login_or_password() {
        let a = prefs::CrossrefPrefs { user: "me@x.org/r".into(), password: "one".into(), ..Default::default() };
        let b = prefs::CrossrefPrefs { password: "two".into(), ..a.clone() };
        let c = prefs::CrossrefPrefs { live: true, ..a.clone() };
        assert_eq!(login_fingerprint(&a), login_fingerprint(&a.clone()));
        assert_ne!(login_fingerprint(&a), login_fingerprint(&b));
        assert_ne!(login_fingerprint(&a), login_fingerprint(&c));
        assert!(crossref::is_login_refused("Crossref (test system) refused the login me@x.org/r (HTTP 401): check …"));
        assert!(!crossref::is_login_refused("Crossref deposit: HTTP 500 oops"));
    }

    #[test]
    fn settings_without_password_and_failures_collected() {
        let cfg = prefs::CrossrefPrefs { live: false, prefix: " 10.71105".into(), stem: "dub".into(), user: "me@ub.edu.bi:ubrole".into(),
                                         password: "secret-123".into(), depositor_name: "Bibliothèque".into(), email: "lib@ub.edu.bi".into(),
                                         institution: "Université du Burundi".into() };
        let s = settings_props(&cfg);
        let text = s.to_string();
        assert!(!text.contains("secret-123"), "the password must never be sent: {text}");
        assert_eq!(s["prefix"], "10.71105");
        assert_eq!(s["login_id"], "me@ub.edu.bi/ubrole");
        assert_eq!(s["password_set"], true);

        failures_reset();
        if let Ok(mut f) = FAILURES.lock() {
            f.push(json!({"handle": "h/1", "class": "HTTP 401", "detail": "Crossref deposit: HTTP 401 login refused"}));
            f.push(json!({"handle": "h/2", "class": "HTTP 401", "detail": "Crossref deposit: HTTP 401 login refused"}));
        }
        let mut props = json!({});
        failures_props(&mut props);
        assert_eq!(props["failures"].as_array().unwrap().len(), 2);
        assert_eq!(props["failure_classes"]["HTTP 401"], 2);
        failures_reset();
        let mut empty = json!({});
        failures_props(&mut empty);
        assert!(empty.get("failures").is_none());
    }
}
