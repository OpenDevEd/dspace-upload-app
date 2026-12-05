//! The DOI part of the app: go through the items of a collection (or the whole repository),
//! and for each item without a DOI either report what Crossref already knows (Check) or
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
    /// per item: has_doi | match | possible | none | ready | not_ready | unsupported | lookup_failed |
    /// registered | test_ok | failed | pending; or a phase: scanning | depositing | waiting | finished | cancelled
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
        .map(|f| if f.contains([',', '"', '\n', '\r']) { format!("\"{}\"", f.replace('"', "\"\"")) } else { f.clone() })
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
}

impl Report {
    fn new(app: &tauri::AppHandle, what: &str) -> Result<Report, String> {
        let path = prefs::data_dir(app, "doi-reports")?.join(format!("{what}-{}.csv", Local::now().format("%Y%m%d-%H%M%S")));
        let mut file = std::fs::File::create(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        // a BOM so that spreadsheet programs read the accents correctly
        let _ = writeln!(file, "\u{feff}{}", HEADER.join(","));
        Ok(Report { path, file })
    }

    fn add(&mut self, c: &Candidate, row: &Row) {
        let f = row.found.clone().unwrap_or_default();
        let line = csv(&[
            c.handle.clone(), c.uri.clone(), kind_name(&c.kind).into(), c.dc_type.clone().unwrap_or_default(), c.title.clone(),
            c.authors.join("; "), c.year.clone().unwrap_or_default(), c.publisher.clone().unwrap_or_default(),
            c.doi.clone().unwrap_or_default(), row.status.clone(), row.detail.clone().unwrap_or_default(),
            row.doi.clone().unwrap_or_default(), f.doi, if row.found.is_some() { f.similarity.to_string() } else { String::new() },
            f.title, f.ctype, f.container, f.issn, f.volume, f.issue, f.page, f.year, f.publisher, f.authors,
        ]);
        let _ = writeln!(self.file, "{line}");
    }
}

fn wanted(kinds: &str, k: &Kind) -> bool {
    match kinds {
        "articles" => *k == Kind::Article,
        "theses" => *k == Kind::Dissertation,
        _ => true,
    }
}

/// Check: for each item without a DOI, what does Crossref know? Read-only: changes nothing.
#[tauri::command]
pub async fn doi_check(app: tauri::AppHandle, state: State<'_, AppState>, scope: Option<String>, kinds: String) -> Result<Summary, String> {
    state.cancel.store(false, Ordering::SeqCst);
    let mut guard = state.ds.lock().await;
    let ds = guard.as_mut().ok_or("not logged in")?;
    let client = crossref::client();
    let cfg = prefs::load(&app).crossref;
    let mut report = Report::new(&app, "check")?;
    *state.last_report.lock().map_err(|e| e.to_string())? = Some(report.path.clone());
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let (mut page, mut index) = (0, 0);
    let mut cancelled = false;
    'pages: loop {
        let (items, pages, total) = ds.items_page(scope.as_deref(), page).await?;
        for it in items {
            index += 1;
            if state.cancel.load(Ordering::SeqCst) {
                cancelled = true;
                break 'pages;
            }
            let c = crossref::candidate(&it);
            if !wanted(&kinds, &c.kind) {
                continue;
            }
            let mut row = Row { index, total, handle: c.handle.clone(), title: c.title.clone(), kind: kind_name(&c.kind).into(), ..Default::default() };
            if let Some(d) = &c.doi {
                row.status = "has_doi".into();
                row.doi = Some(d.clone());
                // a DOI under our own prefix: is it really registered?
                if crossref::has_prefix(&cfg, d) {
                    match crossref::doi_registered(&client, d).await {
                        Ok(true) => row.detail = Some("registered (checked at doi.org)".into()),
                        Ok(false) => row.status = "doi_not_registered".into(),
                        Err(e) => row.detail = Some(format!("could not check at doi.org: {e}")),
                    }
                }
            } else if c.uncatalogued {
                // the title is a file name: nothing for Crossref to find, and nothing to register yet
                row.status = "uncatalogued".into();
            } else {
                let _ = app.emit("doi", &Row { status: "scanning".into(), ..row.clone() });
                match crossref::lookup(&client, &c).await {
                    Ok(Some(f)) => {
                        row.status = f.verdict.clone();
                        row.doi = Some(f.doi.clone());
                        row.found = Some(f);
                    }
                    Ok(None) => {
                        let miss = crossref::missing(&c);
                        row.status = match c.kind {
                            Kind::Dissertation if miss.is_empty() => "ready",
                            Kind::Dissertation => "not_ready",
                            Kind::Article => "none",
                            Kind::Other => "unsupported",
                            Kind::Unknown => "unknown_type",
                        }
                        .into();
                        if c.kind == Kind::Other {
                            row.detail = c.dc_type.clone();
                        }
                        if c.kind == Kind::Dissertation && !miss.is_empty() {
                            row.detail = Some(miss.join(", "));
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
    let _ = app.emit("doi", &Row { status: if cancelled { "cancelled" } else { "finished" }.into(), ..Default::default() });
    let mut props = json!({"kinds": kinds, "cancelled": cancelled, "counts": counts});
    props["server"] = ds.base.clone().into();
    state.tsend("doi_check", props);
    Ok(Summary { counts, report: report.path.display().to_string() })
}

/// Crossref takes batches; 20 records keep each one small enough to resend if needed.
const BATCH: usize = 20;
/// Wait for a batch's result: every 15 s, for up to 30 minutes.
const POLL_SECS: u64 = 15;
const POLL_TIMES: usize = 120;

fn ledger(app: &tauri::AppHandle, entry: serde_json::Value) {
    if let Ok(d) = prefs::data_dir(app, "doi")
        && let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(d.join("ledger.jsonl"))
    {
        let _ = writeln!(f, "{entry}");
    }
}

/// Register: DOIs for theses without one whose metadata is complete and that Crossref does
/// not already seem to know; at most `limit` per run.
#[tauri::command]
pub async fn doi_register(app: tauri::AppHandle, state: State<'_, AppState>, scope: Option<String>, limit: usize,
                          live: bool) -> Result<Summary, String> {
    state.cancel.store(false, Ordering::SeqCst);
    let cfg = prefs::load(&app).crossref;
    // the window says which system it means; the saved settings must say the same
    if cfg.live != live {
        return Err("the Crossref system chosen in the window is not the one in the saved settings: save the settings and try again".into());
    }
    let host = crossref::host(cfg.live);
    let miss = crossref::settings_missing(&cfg);
    if !miss.is_empty() {
        return Err(format!("crossref settings missing: {}", miss.join(", ")));
    }
    let mut guard = state.ds.lock().await;
    let ds = guard.as_mut().ok_or("not logged in")?;
    let client = crossref::client();
    let mut report = Report::new(&app, if cfg.live { "register-live" } else { "register-test" })?;
    *state.last_report.lock().map_err(|e| e.to_string())? = Some(report.path.clone());
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();

    // 1. choose the items
    let mut chosen: Vec<(Candidate, String)> = vec![];
    let (mut page, mut index) = (0, 0);
    'pages: loop {
        let (items, pages, total) = ds.items_page(scope.as_deref(), page).await?;
        for it in items {
            index += 1;
            if state.cancel.load(Ordering::SeqCst) {
                let _ = app.emit("doi", &Row { status: "cancelled".into(), ..Default::default() });
                return Ok(Summary { counts, report: report.path.display().to_string() });
            }
            let c = crossref::candidate(&it);
            if c.kind != Kind::Dissertation {
                continue;
            }
            let mut row = Row { index, total, handle: c.handle.clone(), title: c.title.clone(), kind: "thesis".into(), ..Default::default() };
            let miss = crossref::missing(&c);
            if let Some(d) = c.doi.clone() {
                // a DOI from elsewhere is left alone; one under our prefix must really be registered
                if !crossref::has_prefix(&cfg, &d) {
                    continue;
                }
                let _ = app.emit("doi", &Row { status: "scanning".into(), ..row.clone() });
                row.doi = Some(d.clone());
                match crossref::doi_registered(&client, &d).await {
                    Ok(true) => continue,
                    Ok(false) if miss.is_empty() => {
                        // register it with the DOI it already has; DSpace already shows it
                        row.status = "ready".into();
                        row.detail = Some("has this DOI in DSpace, but it is not registered: registering it".into());
                        let _ = app.emit("doi", &row);
                        chosen.push((c, d));
                        if chosen.len() >= limit {
                            break 'pages;
                        }
                        continue;
                    }
                    Ok(false) => {
                        row.status = "doi_not_registered".into();
                        row.detail = Some(format!("cannot register it yet, missing: {}", miss.join(", ")));
                    }
                    Err(e) => {
                        row.status = "lookup_failed".into();
                        row.detail = Some(format!("could not check at doi.org: {e}"));
                    }
                }
            } else if !miss.is_empty() {
                row.status = "not_ready".into();
                row.detail = Some(miss.join(", "));
            } else {
                let _ = app.emit("doi", &Row { status: "scanning".into(), ..row.clone() });
                // live: our own DOI for this item may be registered already (an earlier run was
                // stopped, closed or cut off while waiting for Crossref): then only DSpace lacks it
                let ours = crossref::doi_for(&cfg, &c.handle);
                let earlier = match (&ours, cfg.live) {
                    (Some(d), true) => crossref::doi_registered(&client, d).await,
                    _ => Ok(false),
                };
                if let (Ok(true), Some(doi)) = (&earlier, &ours) {
                    row.doi = Some(doi.clone());
                    match ds.add_metadata(&c.uuid, "dc.identifier.doi", &format!("https://doi.org/{doi}")).await {
                        Ok(()) => {
                            row.status = "registered".into();
                            row.detail = Some("registered with Crossref in an earlier run; now added to DSpace".into());
                        }
                        Err(e) => {
                            row.status = "failed".into();
                            row.detail = Some(format!("registered with Crossref in an earlier run, but not added to DSpace: {e}"));
                        }
                    }
                    ledger(&app, json!({
                        "at": Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false), "live": cfg.live, "crossref": host, "batch": null,
                        "doi": doi, "handle": c.handle, "item": c.uuid, "title": c.title, "status": row.status, "detail": row.detail,
                        "server": ds.base, "app": concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION")),
                    }));
                } else if let Err(e) = earlier {
                    // without knowing, sending it again is safe (Crossref updates the record), but
                    // skipping it is safer still: say so and let the next run try
                    row.status = "lookup_failed".into();
                    row.detail = Some(e);
                } else {
                    match crossref::lookup(&client, &c).await {
                        Ok(Some(f)) => {
                            row.status = f.verdict.clone();
                            row.doi = Some(f.doi.clone());
                            row.found = Some(f);
                        }
                        Ok(None) => match ours.clone() {
                            Some(doi) => {
                                row.status = "ready".into();
                                row.doi = Some(doi.clone());
                                let _ = app.emit("doi", &row);
                                chosen.push((c, doi));
                                if chosen.len() >= limit {
                                    break 'pages;
                                }
                                continue;
                            }
                            None => {
                                row.status = "not_ready".into();
                                row.detail = Some("handle".into());
                            }
                        },
                        Err(e) => {
                            row.status = "lookup_failed".into();
                            row.detail = Some(e);
                        }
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

    // 2. send them to Crossref in batches, and wait for each batch's result (never more than the limit)
    chosen.truncate(limit.max(1));
    let batches_dir = prefs::data_dir(&app, "doi-batches")?;
    let total = chosen.len();
    for (n, batch) in chosen.chunks(BATCH).enumerate() {
        let batch_id = format!("{}-{}-{}-{}", if cfg.live { "live" } else { "test" }, cfg.stem.trim(), Local::now().format("%Y%m%d%H%M%S"), n + 1);
        let pairs: Vec<(&Candidate, String)> = batch.iter().map(|(c, d)| (c, d.clone())).collect();
        let xml = crossref::batch_xml(&cfg, &pairs, &batch_id, &Local::now().format("%Y%m%d%H%M%S%3f").to_string());
        let _ = std::fs::write(batches_dir.join(format!("{batch_id}.xml")), &xml);
        let first = n * BATCH + 1;
        let _ = app.emit("doi", &Row { index: first, total, status: "depositing".into(), detail: Some(format!("{host} {batch_id}")), ..Default::default() });

        let mut outcome: Option<Vec<crossref::RecordResult>> = None;
        let mut error: Option<String> = None;
        let deposited = match crossref::deposit(&client, &cfg, &batch_id, xml).await {
            Err(e) => {
                error = Some(e);
                false
            }
            Ok(()) => {
                for _ in 0..POLL_TIMES {
                    let _ = app.emit("doi", &Row { index: first, total, status: "waiting".into(), detail: Some(batch_id.clone()), ..Default::default() });
                    if !crate::wait(&state.cancel, POLL_SECS).await {
                        break;
                    }
                    match crossref::result(&client, &cfg, &batch_id).await {
                        Ok(Some((r, raw))) => {
                            let _ = std::fs::write(batches_dir.join(format!("{batch_id}.result.xml")), raw);
                            outcome = Some(r);
                            break;
                        }
                        Ok(None) => {}
                        Err(e) => error = Some(e),
                    }
                }
                true
            }
        };

        for (c, doi) in batch {
            let mut row = Row { index: first, total, handle: c.handle.clone(), title: c.title.clone(), kind: "thesis".into(),
                                doi: Some(doi.clone()), ..Default::default() };
            match outcome.as_ref().map(|rs| rs.iter().find(|r| r.doi.eq_ignore_ascii_case(doi))) {
                Some(Some(r)) if r.ok => {
                    // DSpace is changed only on the live system, and only if it lacks the DOI
                    if cfg.live && c.doi.is_some() {
                        row.status = "registered".into();
                    } else if cfg.live {
                        match ds.add_metadata(&c.uuid, "dc.identifier.doi", &format!("https://doi.org/{doi}")).await {
                            Ok(()) => row.status = "registered".into(),
                            Err(e) => {
                                row.status = "failed".into();
                                row.detail = Some(format!("registered with Crossref, but not added to DSpace: {e}"));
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
                    row.detail = Some("not in Crossref's result".into());
                }
                None if !deposited => {
                    row.status = "failed".into();
                    row.detail = error.clone();
                }
                None => {
                    row.status = "pending".into();
                    let last = error.as_deref().map(|e| format!(" ({e})")).unwrap_or_default();
                    row.detail = Some(format!("batch {batch_id}: Crossref has not finished; registering again later is safe{last}"));
                }
            }
            *counts.entry(row.status.clone()).or_default() += 1;
            report.add(c, &row);
            ledger(&app, json!({
                "at": Local::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, false), "live": cfg.live, "crossref": host, "batch": batch_id,
                "doi": doi, "handle": c.handle, "item": c.uuid, "title": c.title, "status": row.status, "detail": row.detail,
                "server": ds.base, "app": concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION")),
            }));
            let _ = app.emit("doi", &row);
        }
        if state.cancel.load(Ordering::SeqCst) {
            let _ = app.emit("doi", &Row { status: "cancelled".into(), ..Default::default() });
            return Ok(Summary { counts, report: report.path.display().to_string() });
        }
    }
    let _ = app.emit("doi", &Row { status: "finished".into(), ..Default::default() });
    let mut props = json!({"live": cfg.live, "limit": limit, "counts": counts});
    props["server"] = ds.base.clone().into();
    state.tsend("doi_register", props);
    Ok(Summary { counts, report: report.path.display().to_string() })
}
