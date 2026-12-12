//! Minimal DSpace 7+ REST client: password login (with XSRF handling and
//! automatic re-login), listing the collections the account can submit to,
//! and upload. Two routes:
//! - direct (POST /core/items, bundle, bitstream): sets the given fields, no
//!   form; needs site-administrator rights;
//! - submission (draft -> metadata -> file -> licence -> submit): works with
//!   submit or collection-admin rights; sets the given fields that the
//!   collection's form has (the others are reported in `Uploaded::dropped`),
//!   and fills required ones we do not know (date issued, type) with placeholders.
//!
//! `upload` tries the direct route first and, if the very first attempt gets a 403,
//! uses the submission route for the rest of the session.
//!
//! On bad networks: no overall time limit on a request (a large file may take hours), but
//! one that sends or receives nothing for 5 minutes is given up; Stop interrupts a file
//! being sent; an item left without its file (or a draft left behind) because the
//! connection broke is repaired (or deleted) on the next attempt instead of piling up.

use reqwest::{multipart, Client, Method, RequestBuilder, Response, StatusCode};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const UA: &str = concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION"));

pub struct DSpace {
    pub base: String,
    user: String,
    password: String,
    client: Client,
    xsrf: Option<String>,
    bearer: Option<String>,
    forms_cache: HashMap<String, FormInfo>,
    /// None = not tried yet; Some(false) = the server refused the direct route (403)
    direct_ok: Option<bool>,
    /// Stop, as pressed in the window: interrupts a file being sent
    cancel: Arc<AtomicBool>,
    /// an item the direct route created but could not delete after its file failed:
    /// (file, item uuid); the next attempt for that file puts the file into it
    orphan: Option<(PathBuf, String)>,
    /// drafts that could not be deleted after a failed submission; deleted later
    stale_drafts: Vec<i64>,
}

/// What a collection's submission form has: for each metadata field its section and whether
/// it is required; and the ids of the upload and licence sections.
#[derive(Clone, Default)]
struct FormInfo {
    fields: HashMap<String, (String, bool)>,
    upload: Option<String>,
    license: Option<String>,
}

/// An item already in a collection: what matching a file against it needs.
#[derive(Clone, Debug, Default)]
pub struct Existing {
    pub uuid: String,
    pub title: String,
    /// the files it was made from: the "Source file:" line this app writes into the
    /// description, and dc.identifier.other (used by the older upload script)
    pub sources: Vec<String>,
    /// made by this app or its script: its description has "File last modified:"
    pub ours: bool,
    /// the modification times of the files it was made from, from its "File last modified:"
    /// lines (seconds since 1970): with the file's size, they find an item whose title and
    /// source line have been changed since
    pub mtimes: Vec<i64>,
}

#[derive(Serialize, Clone)]
pub struct Collection {
    pub uuid: String,
    pub name: String,
}

#[derive(Serialize, Clone)]
pub struct Account {
    pub name: String,
    pub email: String,
    pub base: String,
    pub collections: Vec<Collection>,
}

#[derive(Serialize, Clone, Default)]
pub struct Uploaded {
    pub item: String,
    pub handle: Option<String>,
    pub archived: bool,
    pub bitstream: String,
    pub checksum: Option<String>,
    /// Fields that were not set because the collection's submission form has no place for them
    pub dropped: Vec<String>,
}

/// Metadata for a new item: (field, value), one value per field.
pub type Fields<'a> = [(&'a str, String)];

/// Is this error worth retrying? Network problems, timeouts, server errors (5xx),
/// 408 and 429. Not: 4xx such as 400, 403, 404, 413 (too large), 422, whatever the server's
/// message says.
pub fn is_transient(e: &str) -> bool {
    if let Some(i) = e.find("HTTP ")
        && let Ok(code) = e[i + 5..].chars().take(3).collect::<String>().parse::<u16>()
    {
        return code >= 500 || code == 408 || code == 429;
    }
    e.starts_with("network:") || e.contains("timed out")
}

/// Tries for reading a page of items (and other reads worth repeating).
pub const PAGE_TRIES: u32 = 6;

/// Wait before try n+1 of a read that failed for a passing reason: 5, 10, 20, 40, 80 s.
pub fn retry_wait(n: u32) -> u64 {
    5u64 << n.saturating_sub(1).min(4)
}

/// The answer to a request that may have been carried out although its reply was lost
/// (creating an item): worth looking for what it made before trying again.
pub fn may_have_created(e: &str) -> bool {
    e.starts_with("network:") && e.contains("/core/items?owningCollection=")
}

/// The password must not go out unencrypted: https only (http only on this computer).
pub fn check_secure(base: &str) -> Result<(), String> {
    let b = base.trim().to_lowercase();
    let local = ["http://localhost", "http://127.0.0.1", "http://[::1]"].iter().any(|l| b.starts_with(l));
    if b.starts_with("https://") || local {
        Ok(())
    } else {
        Err("the repository address must start with https:// (otherwise the password would be sent unencrypted)".into())
    }
}

/// Accept "https://host", "https://host/server" or "https://host/server/api".
pub fn normalise_base(url: &str) -> String {
    let u = url.trim().trim_end_matches('/');
    if u.ends_with("/server/api") {
        u.to_string()
    } else if u.ends_with("/server") {
        format!("{u}/api")
    } else {
        format!("{u}/server/api")
    }
}

fn err<E: std::fmt::Display>(what: &str) -> impl FnOnce(E) -> String + '_ {
    move |e| format!("{what}: {e}")
}

impl DSpace {
    pub async fn login(base: &str, user: &str, password: &str) -> Result<Self, String> {
        check_secure(base)?;
        let client = Client::builder()
            .user_agent(UA)
            .cookie_store(true)
            // no overall limit (a large file on a slow line can take hours), but give up on a
            // connection that has sent or received nothing for 5 minutes
            .read_timeout(std::time::Duration::from_secs(300))
            .connect_timeout(std::time::Duration::from_secs(60))
            // a redirect would turn the login POST into a GET
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(err("http client"))?;
        let mut ds = DSpace {
            base: normalise_base(base),
            user: user.to_string(),
            password: password.to_string(),
            client,
            xsrf: None,
            bearer: None,
            forms_cache: HashMap::new(),
            direct_ok: None,
            cancel: Arc::new(AtomicBool::new(false)),
            orphan: None,
            stale_drafts: vec![],
        };
        ds.relogin().await?;
        Ok(ds)
    }

    /// Let Stop (this flag) interrupt a file being sent.
    pub fn set_cancel(&mut self, cancel: Arc<AtomicBool>) {
        self.cancel = cancel;
    }

    fn track(&mut self, r: &Response) {
        if let Some(t) = r.headers().get("DSPACE-XSRF-TOKEN").and_then(|v| v.to_str().ok()) {
            self.xsrf = Some(t.to_string());
        }
    }

    async fn relogin(&mut self) -> Result<(), String> {
        self.bearer = None;
        let r = self
            .client
            .get(format!("{}/authn/status", self.base))
            .send()
            .await
            .map_err(|e| format!("network: connect: {e}"))?;
        self.track(&r);
        if r.status().is_redirection() {
            let to = r.headers().get("location").and_then(|v| v.to_str().ok()).unwrap_or("?");
            return Err(format!("the server redirects to {to}: use that address"));
        }
        let xsrf = self.xsrf.clone().ok_or("server sent no DSPACE-XSRF-TOKEN (is this a DSpace 7+ REST API?)")?;
        let r = self
            .client
            .post(format!("{}/authn/login", self.base))
            .header("X-XSRF-TOKEN", xsrf)
            .form(&[("user", self.user.as_str()), ("password", self.password.as_str())])
            .send()
            .await
            .map_err(|e| format!("network: login: {e}"))?;
        self.track(&r);
        let st = r.status();
        if st.is_server_error() {
            return Err(format!("login: HTTP {} (a problem on the server, not with the password)", st.as_u16()));
        }
        if st != StatusCode::OK {
            return Err(format!("login failed (HTTP {}): check the email address and password", st.as_u16()));
        }
        let auth = r
            .headers()
            .get("Authorization")
            .and_then(|v| v.to_str().ok())
            .ok_or("login gave no token")?
            .to_string();
        self.bearer = Some(auth);
        Ok(())
    }

    fn url(&self, path: &str) -> String {
        if path.starts_with("http") { path.to_string() } else { format!("{}{}", self.base, path) }
    }

    fn build(&self, method: Method, path: &str) -> RequestBuilder {
        let mut rb = self.client.request(method, self.url(path));
        if let Some(b) = &self.bearer {
            rb = rb.header("Authorization", b);
        }
        if let Some(x) = &self.xsrf {
            rb = rb.header("X-XSRF-TOKEN", x);
        }
        rb
    }

    /// Send a request; on 401 (expired token) log in again and retry once.
    /// `make` builds the request body each time (a file body cannot be reused).
    async fn send<F, Fut>(&mut self, method: Method, path: &str, make: F) -> Result<Response, String>
    where
        F: Fn(RequestBuilder) -> Fut,
        Fut: std::future::Future<Output = Result<RequestBuilder, String>>,
    {
        self.send_inner(method, path, make, false).await
    }

    /// The same, for sending a file: Stop interrupts it ("cancelled").
    async fn send_file<F, Fut>(&mut self, method: Method, path: &str, make: F) -> Result<Response, String>
    where
        F: Fn(RequestBuilder) -> Fut,
        Fut: std::future::Future<Output = Result<RequestBuilder, String>>,
    {
        self.send_inner(method, path, make, true).await
    }

    async fn send_inner<F, Fut>(&mut self, method: Method, path: &str, make: F, stoppable: bool) -> Result<Response, String>
    where
        F: Fn(RequestBuilder) -> Fut,
        Fut: std::future::Future<Output = Result<RequestBuilder, String>>,
    {
        for attempt in 0..2 {
            let rb = make(self.build(method.clone(), path)).await?;
            let r = if stoppable {
                let cancel = self.cancel.clone();
                tokio::select! {
                    r = rb.send() => r,
                    _ = async move { while !cancel.load(Ordering::SeqCst) { tokio::time::sleep(std::time::Duration::from_millis(300)).await } } => {
                        return Err("cancelled".into());
                    }
                }
            } else {
                rb.send().await
            }
            .map_err(|e| format!("network: {path}: {e}"))?;
            self.track(&r);
            if r.status() == StatusCode::UNAUTHORIZED && attempt == 0 {
                self.relogin().await?;
                continue;
            }
            return Ok(r);
        }
        unreachable!()
    }

    async fn get_json(&mut self, path: &str) -> Result<Value, String> {
        let r = self.send(Method::GET, path, |rb| async { Ok(rb) }).await?;
        let st = r.status();
        if !st.is_success() {
            return Err(format!("GET {path}: HTTP {}", st.as_u16()));
        }
        r.json().await.map_err(err(path))
    }

    async fn expect_json(r: Response, what: &str) -> Result<Value, String> {
        let st = r.status();
        if st.is_success() {
            return r.json().await.map_err(err(what));
        }
        let body = r.text().await.unwrap_or_default();
        Err(format!("{what}: HTTP {} {}", st.as_u16(), body.chars().take(300).collect::<String>()))
    }

    pub async fn account(&mut self) -> Result<Account, String> {
        let st = self.get_json("/authn/status?embed=eperson").await?;
        let ep = &st["_embedded"]["eperson"];
        let mut collections = vec![];
        let mut page = 0;
        loop {
            let d = self
                .get_json(&format!("/core/collections/search/findSubmitAuthorized?size=100&page={page}"))
                .await?;
            if let Some(arr) = d["_embedded"]["collections"].as_array() {
                for c in arr {
                    collections.push(Collection {
                        uuid: c["uuid"].as_str().unwrap_or_default().to_string(),
                        name: c["name"].as_str().unwrap_or_default().to_string(),
                    });
                }
            }
            let total = d["page"]["totalPages"].as_i64().unwrap_or(1);
            page += 1;
            if page >= total {
                break;
            }
        }
        Ok(Account {
            name: ep["name"].as_str().unwrap_or_default().to_string(),
            email: ep["email"].as_str().unwrap_or_default().to_string(),
            base: self.base.clone(),
            collections,
        })
    }

    async fn json_patch(&mut self, path: &str, ops: Value, what: &str) -> Result<Value, String> {
        let body = ops.to_string();
        let r = self
            .send(Method::PATCH, path, |rb| {
                let b = body.clone();
                async move { Ok(rb.header("Content-Type", "application/json-patch+json").body(b)) }
            })
            .await?;
        Self::expect_json(r, what).await
    }

    /// What this submission definition's forms hold (see FormInfo).
    async fn form_info(&mut self, definition_href: &str) -> Result<FormInfo, String> {
        if let Some(m) = self.forms_cache.get(definition_href) {
            return Ok(m.clone());
        }
        let def = self.get_json(&format!("{definition_href}?embed=sections")).await?;
        let mut info = FormInfo::default();
        let secs = def["_embedded"]["sections"]["_embedded"]["sections"].as_array().cloned().unwrap_or_default();
        for sec in secs {
            let id = sec["id"].as_str().unwrap_or_default().to_string();
            match sec["sectionType"].as_str() {
                Some("upload") => info.upload = info.upload.or(Some(id)),
                Some("license") => info.license = info.license.or(Some(id)),
                Some("submission-form") => {
                    let form = self.get_json(&format!("/config/submissionforms/{id}")).await?;
                    for row in form["rows"].as_array().cloned().unwrap_or_default() {
                        for f in row["fields"].as_array().cloned().unwrap_or_default() {
                            let required = f["mandatory"].as_bool().unwrap_or(false);
                            for m in f["selectableMetadata"].as_array().cloned().unwrap_or_default() {
                                if let Some(md) = m["metadata"].as_str() {
                                    info.fields.entry(md.to_string()).or_insert_with(|| (id.clone(), required));
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        self.forms_cache.insert(definition_href.to_string(), info.clone());
        Ok(info)
    }

    /// GET a Discovery search, sorted by accession date so that paging is stable while items
    /// are added; without the sort if the server does not offer it.
    async fn search_page(&mut self, query: &str) -> Result<Value, String> {
        match self.get_json(&format!("{query}&sort=dc.date.accessioned,ASC")).await {
            Err(e) if e.contains("HTTP 400") || e.contains("HTTP 422") => self.get_json(query).await,
            r => r,
        }
    }

    /// Items already in a collection, as this account sees them (private ones included).
    pub async fn items_in(&mut self, collection: &str) -> Result<Vec<Existing>, String> {
        self.items_list(Some(collection)).await
    }

    /// Every item this account can see, in all collections: so that a file whose item has been
    /// moved to another collection (once described) is not uploaded again.
    pub async fn items_all(&mut self) -> Result<Vec<Existing>, String> {
        self.items_list(None).await
    }

    /// The items of a collection (or all of them), page by page; a page that fails for a
    /// passing reason is tried again (items_page).
    async fn items_list(&mut self, scope: Option<&str>) -> Result<Vec<Existing>, String> {
        let mut out = vec![];
        let mut page = 0;
        loop {
            let (items, pages, _) = self.items_page(scope, page).await?;
            out.extend(items.iter().map(existing_of));
            page += 1;
            if page >= pages {
                break;
            }
        }
        Ok(out)
    }

    /// One page (100) of the items in a collection, or in the whole repository if `scope` is
    /// None, as this account sees them. Returns the items and the number of pages.
    pub async fn items_page(&mut self, scope: Option<&str>, page: usize) -> Result<(Vec<Value>, usize, usize), String> {
        let sc = scope.map(|s| format!("&scope={s}")).unwrap_or_default();
        let path = format!("/discover/search/objects?dsoType=ITEM&size=100&page={page}{sc}");
        // a long Check or Register reads many pages: a dropped connection or a busy server is
        // tried again (5, 10, 20, 40, 80 s) before the run is given up
        let mut tries = 0;
        let d = loop {
            tries += 1;
            match self.search_page(&path).await {
                Ok(d) => break d,
                Err(e) if is_transient(&e) && tries < PAGE_TRIES => {
                    tokio::time::sleep(std::time::Duration::from_secs(retry_wait(tries))).await;
                }
                Err(e) if tries > 1 => return Err(format!("{e} (after {tries} tries)")),
                Err(e) => return Err(e),
            }
        };
        let sr = &d["_embedded"]["searchResult"];
        let items = sr["_embedded"]["objects"]
            .as_array()
            .map(|a| a.iter().map(|o| o["_embedded"]["indexableObject"].clone()).collect())
            .unwrap_or_default();
        let pages = sr["page"]["totalPages"].as_u64().unwrap_or(1) as usize;
        let total = sr["page"]["totalElements"].as_u64().unwrap_or(0) as usize;
        Ok((items, pages, total))
    }

    /// Add one value to a metadata field of an item (needs the right to edit the item).
    pub async fn add_metadata(&mut self, item: &str, field: &str, value: &str) -> Result<(), String> {
        let ops = json!([{"op": "add", "path": format!("/metadata/{field}/-"), "value": {"value": value}}]);
        self.json_patch(&format!("/core/items/{item}"), ops, "add metadata").await.map(|_| ())
    }

    /// Replace one value of a field (found by its text, as the item stands now: places can shift).
    pub async fn replace_metadata(&mut self, item: &str, field: &str, old: &str, value: &str) -> Result<(), String> {
        let it = self.get_json(&format!("/core/items/{item}")).await?;
        let place = it["metadata"][field]
            .as_array()
            .and_then(|a| a.iter().position(|v| v["value"].as_str().map(str::trim) == Some(old.trim())))
            .ok_or_else(|| format!("{field} no longer has the value {old:?}"))?;
        let ops = json!([{"op": "replace", "path": format!("/metadata/{field}/{place}"), "value": {"value": value}}]);
        self.json_patch(&format!("/core/items/{item}"), ops, "replace metadata").await.map(|_| ())
    }

    /// The sizes of the non-empty files in the item's ORIGINAL bundle, that bundle's uuid, and
    /// the item's handle.
    pub async fn item_files(&mut self, item: &str) -> Result<(Vec<u64>, Option<String>, Option<String>), String> {
        let it = self.get_json(&format!("/core/items/{item}?embed=bundles/bitstreams")).await?;
        for b in it["_embedded"]["bundles"]["_embedded"]["bundles"].as_array().cloned().unwrap_or_default() {
            if b["name"] == "ORIGINAL" {
                let sizes = b["_embedded"]["bitstreams"]["_embedded"]["bitstreams"]
                    .as_array()
                    .map(|a| a.iter().filter_map(|x| x["sizeBytes"].as_u64()).filter(|n| *n > 0).collect())
                    .unwrap_or_default();
                return Ok((sizes, b["uuid"].as_str().map(String::from), it["handle"].as_str().map(String::from)));
            }
        }
        Ok((vec![], None, it["handle"].as_str().map(String::from)))
    }

    /// Does the item hold, in its ORIGINAL bundle, a file of this name and size? (A match by
    /// file time alone needs both: two scans can share a time and a size.) Also its handle.
    pub async fn holds_file(&mut self, item: &str, name: &str, size: u64) -> Result<(bool, Option<String>), String> {
        let it = self.get_json(&format!("/core/items/{item}?embed=bundles/bitstreams")).await?;
        let handle = it["handle"].as_str().map(String::from);
        for b in it["_embedded"]["bundles"]["_embedded"]["bundles"].as_array().cloned().unwrap_or_default() {
            if b["name"] == "ORIGINAL" {
                let found = b["_embedded"]["bitstreams"]["_embedded"]["bitstreams"].as_array().is_some_and(|a| {
                    a.iter().any(|x| x["sizeBytes"].as_u64() == Some(size) && x["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(name)))
                });
                return Ok((found, handle));
            }
        }
        Ok((false, handle))
    }

    async fn post_file(&mut self, bundle_id: &str, path: &Path) -> Result<Value, String> {
        let fname = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let p = format!("/core/bundles/{bundle_id}/bitstreams");
        let r = self
            .send_file(Method::POST, &p, |rb| {
                let path = path.to_path_buf();
                let fname = fname.clone();
                async move {
                    let f = tokio::fs::File::open(&path).await.map_err(err("open file"))?;
                    let len = f.metadata().await.map_err(err("file size"))?.len();
                    let stream = tokio_util::codec::FramedRead::new(f, tokio_util::codec::BytesCodec::new());
                    let part = multipart::Part::stream_with_length(reqwest::Body::wrap_stream(stream), len).file_name(fname);
                    Ok(rb.multipart(multipart::Form::new().part("file", part)))
                }
            })
            .await?;
        Self::expect_json(r, "upload file").await
    }

    /// Repair an item that exists without its file (an earlier upload broke off after creating
    /// it): put the file into its ORIGINAL bundle, creating the bundle if needed. Keeps the handle.
    pub async fn attach_file(&mut self, item: &str, bundle: Option<String>, path: &Path) -> Result<Uploaded, String> {
        let bundle_id = match bundle {
            Some(b) => b,
            None => {
                let p = format!("/core/items/{item}/bundles");
                let r = self.send(Method::POST, &p, |rb| async { Ok(rb.json(&json!({"name": "ORIGINAL", "metadata": {}}))) }).await?;
                Self::expect_json(r, "create bundle").await?["uuid"].as_str().ok_or("no bundle uuid")?.to_string()
            }
        };
        let bs = self.post_file(&bundle_id, path).await?;
        let it = self.get_json(&format!("/core/items/{item}")).await.unwrap_or(Value::Null);
        Ok(Uploaded {
            item: item.to_string(),
            handle: it["handle"].as_str().map(String::from),
            archived: it["inArchive"].as_bool().unwrap_or(true),
            bitstream: bs["uuid"].as_str().unwrap_or_default().to_string(),
            checksum: bs["checkSum"]["value"].as_str().map(String::from),
            dropped: vec![],
        })
    }

    /// Upload one file: the direct route if the account may use it, else the submission route.
    /// The upload route in use: "direct", "submission", or None before the first upload.
    pub fn route(&self) -> Option<&'static str> {
        self.direct_ok.map(|d| if d { "direct" } else { "submission" })
    }

    /// `fields` are set on both routes; `form_only` (placeholders for required fields) only
    /// through the submission form, and only for fields not already in `fields`.
    pub async fn upload(&mut self, collection: &str, path: &Path, title: &str, fields: &Fields<'_>,
                        form_only: &[(&str, &str)]) -> Result<Uploaded, String> {
        // an item an earlier attempt for this file left without its file: put the file into it
        if let Some((p, item)) = self.orphan.take() {
            if p == path {
                let (sizes, bundle, _) = self.item_files(&item).await?;
                if sizes.is_empty() {
                    return self.attach_file(&item, bundle, path).await;
                }
            } else {
                self.orphan = Some((p, item));
            }
        }
        if self.direct_ok != Some(false) {
            match self.upload_direct(collection, path, title, fields).await {
                Ok(u) => {
                    self.direct_ok = Some(true);
                    return Ok(u);
                }
                // only a refusal of the very first try decides the route: a stray 403 later
                // (a proxy, an expired token) must not switch a site administrator to the form
                Err(e) if e.starts_with("create item: HTTP 403") && self.direct_ok.is_none() => self.direct_ok = Some(false),
                Err(e) => return Err(e),
            }
        }
        self.upload_submission(collection, path, fields, form_only).await
    }

    /// Direct route: needs site-administrator rights; bypasses the submission form.
    async fn upload_direct(&mut self, collection: &str, path: &Path, title: &str, fields: &Fields<'_>) -> Result<Uploaded, String> {
        let mut metadata = serde_json::Map::new();
        for (field, value) in fields {
            metadata.insert(field.to_string(), json!([{"value": value}]));
        }
        let body = json!({
            "name": title, "inArchive": true, "discoverable": true, "withdrawn": false, "type": "item",
            "metadata": metadata
        });
        let p = format!("/core/items?owningCollection={collection}");
        let r = self.send(Method::POST, &p, |rb| { let b = body.clone(); async move { Ok(rb.json(&b)) } }).await?;
        let item = Self::expect_json(r, "create item").await?;
        let item_id = item["uuid"].as_str().ok_or("no item uuid")?.to_string();
        match self.attach_file(&item_id, None, path).await {
            Ok(u) => Ok(u),
            Err(e) => {
                // leave no empty item behind; if it cannot be deleted (the connection is down),
                // the next attempt for this file puts the file into it
                let p = format!("/core/items/{item_id}");
                let gone = matches!(self.send(Method::DELETE, &p, |rb| async { Ok(rb) }).await, Ok(r) if r.status().is_success() || r.status() == StatusCode::NOT_FOUND);
                if !gone {
                    self.orphan = Some((path.to_path_buf(), item_id));
                }
                Err(e)
            }
        }
    }

    /// Submission route.
    async fn upload_submission(&mut self, collection: &str, path: &Path, fields: &Fields<'_>,
                               form_only: &[(&str, &str)]) -> Result<Uploaded, String> {
        // drafts an earlier failure could not delete
        for wid in std::mem::take(&mut self.stale_drafts) {
            self.delete_draft(wid).await;
        }
        let p = format!("/submission/workspaceitems?owningCollection={collection}");
        let r = self.send(Method::POST, &p, |rb| async { Ok(rb.json(&json!({}))) }).await?;
        let wsi = Self::expect_json(r, "create draft").await?;
        let wid = wsi["id"].as_i64().ok_or("draft has no id")?;
        let res = self.fill_and_submit(&wsi, wid, path, fields, form_only).await;
        if res.is_err() {
            // leave nothing half-made behind
            self.delete_draft(wid).await;
        }
        res
    }

    /// Delete a draft; if that fails, remember it and try again before the next submission.
    async fn delete_draft(&mut self, wid: i64) {
        let p = format!("/submission/workspaceitems/{wid}");
        let gone = matches!(self.send(Method::DELETE, &p, |rb| async { Ok(rb) }).await, Ok(r) if r.status().is_success() || r.status() == StatusCode::NOT_FOUND);
        if !gone {
            self.stale_drafts.push(wid);
        }
    }

    async fn fill_and_submit(&mut self, wsi: &Value, wid: i64, path: &Path, fields: &Fields<'_>,
                             form_only: &[(&str, &str)]) -> Result<Uploaded, String> {
        let item_href = wsi["_links"]["item"]["href"].as_str().ok_or("draft has no item link")?.to_string();
        let item_id = self.get_json(&item_href).await?["uuid"].as_str().ok_or("no item uuid")?.to_string();
        let def_href = wsi["_links"]["submissionDefinition"]["href"].as_str().ok_or("no submission definition")?.to_string();
        let form = self.form_info(&def_href).await?;
        let license = form.license.clone().ok_or("the collection's submission has no licence step")?;

        let mut ops = vec![];
        let mut dropped = vec![];
        // placeholders only where the form requires a value we do not have
        let placeholders = form_only
            .iter()
            .filter(|(f, _)| !fields.iter().any(|(g, _)| g == f))
            .filter(|(f, _)| form.fields.get(*f).is_some_and(|(_, required)| *required));
        let all = fields.iter().map(|(f, v)| (*f, v.as_str(), true)).chain(placeholders.map(|(f, v)| (*f, *v, false)));
        for (field, value, given) in all {
            if let Some((sec, _)) = form.fields.get(field) {
                ops.push(json!({"op": "add", "path": format!("/sections/{sec}/{field}"), "value": [{"value": value}]}));
            } else if given {
                dropped.push(field.to_string());
            }
        }
        let p = format!("/submission/workspaceitems/{wid}");
        self.json_patch(&p, Value::Array(ops), "set metadata").await?;

        let fname = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let r = self
            .send_file(Method::POST, &p, |rb| {
                let path = path.to_path_buf();
                let fname = fname.clone();
                async move {
                    let f = tokio::fs::File::open(&path).await.map_err(err("open file"))?;
                    let len = f.metadata().await.map_err(err("file size"))?.len();
                    let stream = tokio_util::codec::FramedRead::new(f, tokio_util::codec::BytesCodec::new());
                    let part = multipart::Part::stream_with_length(reqwest::Body::wrap_stream(stream), len).file_name(fname);
                    Ok(rb.multipart(multipart::Form::new().part("file", part)))
                }
            })
            .await?;
        let up = Self::expect_json(r, "upload file").await?;
        let upsec = form.upload.as_deref().unwrap_or("upload");
        let checksum = up["sections"][upsec]["files"][0]["checkSum"]["value"].as_str().map(String::from);
        let bitstream = up["sections"][upsec]["files"][0]["uuid"].as_str().unwrap_or_default().to_string();

        let after = self
            .json_patch(&p, json!([{"op": "add", "path": format!("/sections/{license}/granted"), "value": "true"}]), "accept licence")
            .await?;
        if let Some(errs) = after["errors"].as_array().filter(|e| !e.is_empty()) {
            let what: Vec<String> = errs
                .iter()
                .map(|e| format!("{} {}", e["message"].as_str().unwrap_or(""), e["paths"]))
                .collect();
            return Err(format!("the collection's form needs more: {}", what.join("; ")));
        }

        let uri = format!("{}/submission/workspaceitems/{wid}", self.base);
        let sent = self
            .send(Method::POST, "/workflow/workflowitems", |rb| {
                let u = uri.clone();
                async move { Ok(rb.header("Content-Type", "text/uri-list").body(u)) }
            })
            .await;
        match sent {
            Ok(r) if r.status().is_success() => {}
            Ok(r) => {
                let st = r.status();
                let body = r.text().await.unwrap_or_default();
                return Err(format!("submit: HTTP {} {}", st.as_u16(), body.chars().take(300).collect::<String>()));
            }
            // the reply was lost: if the draft is gone, the submission went through
            Err(e) => {
                let r = self.send(Method::GET, &p, |rb| async { Ok(rb) }).await?;
                if r.status() != StatusCode::NOT_FOUND {
                    return Err(e);
                }
            }
        }

        let item = self.get_json(&format!("/core/items/{item_id}")).await.unwrap_or(Value::Null);
        Ok(Uploaded {
            item: item_id,
            handle: item["handle"].as_str().map(String::from),
            archived: item["inArchive"].as_bool().unwrap_or(false),
            bitstream,
            checksum,
            dropped,
        })
    }
}

/// What matching needs from an item found in a collection.
pub fn existing_of(it: &Value) -> Existing {
    let vals = |f: &str| -> Vec<String> {
        it["metadata"][f].as_array().map(|a| a.iter().filter_map(|v| v["value"].as_str()).map(String::from).collect()).unwrap_or_default()
    };
    let descriptions = vals("dc.description");
    let mut sources: Vec<String> = descriptions
        .iter()
        .flat_map(|d| d.lines().filter_map(|l| l.strip_prefix(SOURCE_LINE)).map(|s| s.trim().to_string()).collect::<Vec<_>>())
        .collect();
    sources.extend(vals("dc.identifier.other"));
    let mtimes = descriptions
        .iter()
        .flat_map(|d| d.lines().filter_map(|l| l.strip_prefix("File last modified:")).collect::<Vec<_>>())
        .filter_map(|t| chrono::DateTime::parse_from_rfc3339(t.trim()).ok().map(|d| d.timestamp()))
        .collect();
    Existing {
        uuid: it["uuid"].as_str().unwrap_or_default().to_string(),
        title: vals("dc.title").into_iter().next().unwrap_or_default(),
        sources,
        ours: descriptions.iter().any(|d| d.contains("File last modified:")),
        mtimes,
    }
}

/// The line this app writes into an item's description to say which file it was made from.
pub const SOURCE_LINE: &str = "Source file: ";

/// A short, cryptic note of the app's version for the public description ("DSU0.4.5").
/// (A fuller note in dc.description.provenance, which DSpace hides from the public, is not
/// possible: DSpace ignores that field when it comes through the REST API, at creation and
/// in a later edit alike; tried on DSpace 9/10, 7 December 2026. The ledger keeps the version.)
pub const VERSION_TAG: &str = concat!("DSU", env!("CARGO_PKG_VERSION"));

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_errors() {
        for e in ["network: /core/bundles/x/bitstreams: error sending request", "upload file: HTTP 502 Bad Gateway",
                  "upload file: HTTP 504 ", "create item: HTTP 429 Too Many Requests", "upload file: HTTP 408 ",
                  "operation timed out"] {
            assert!(is_transient(e), "{e}");
        }
        for e in ["create item: HTTP 403 {}", "upload file: HTTP 413 Request Entity Too Large", "set metadata: HTTP 422 x",
                  "GET /core/items/x: HTTP 404", "the collection's form needs more: x",
                  "set metadata: HTTP 422 {\"message\": \"connection to the authority failed\"}"] {
            assert!(!is_transient(e), "{e}");
        }
        assert!(is_transient("network: login: error sending request"));
        assert_eq!((retry_wait(1), retry_wait(2), retry_wait(5), retry_wait(9)), (5, 10, 80, 80));
        assert!(may_have_created("network: /core/items?owningCollection=abc: error decoding response body"));
        assert!(!may_have_created("network: /core/bundles/x/bitstreams: broken pipe"));
        assert!(check_secure("https://repository.ub.edu.bi").is_ok() && check_secure("http://localhost:8080").is_ok());
        assert!(check_secure("http://repository.ub.edu.bi").is_err());
        let it = json!({"uuid": "u", "metadata": {"dc.title": [{"value": "001"}],
            "dc.description": [{"value": "File last modified: 2026-01-01T00:00:00+00:00\nSource file: FacA/001.pdf\nDSU0.4.6"}],
            "dc.identifier.other": [{"value": "old-001.pdf"}]}});
        let e = existing_of(&it);
        assert_eq!(e.sources, vec!["FacA/001.pdf", "old-001.pdf"]);
        assert!(e.ours && e.title == "001");
        assert_eq!(e.mtimes, vec![1767225600]); // 2026-01-01T00:00:00+00:00
    }
}
