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
//! `upload` tries the direct route first and, after a 403, uses the
//! submission route for the rest of the session.

use reqwest::{multipart, Client, Method, RequestBuilder, Response, StatusCode};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::Path;

const UA: &str = concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION"));

pub struct DSpace {
    pub base: String,
    user: String,
    password: String,
    client: Client,
    xsrf: Option<String>,
    bearer: Option<String>,
    sections_cache: HashMap<String, HashMap<String, String>>,
    /// None = not tried yet; Some(false) = the server refused the direct route (403)
    direct_ok: Option<bool>,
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
/// 408 and 429. Not: 4xx such as 400, 403, 404, 413 (too large), 422.
pub fn is_transient(e: &str) -> bool {
    if e.starts_with("network:") || e.contains("timed out") || e.contains("connection") {
        return true;
    }
    if let Some(i) = e.find("HTTP ") {
        if let Ok(code) = e[i + 5..].chars().take(3).collect::<String>().parse::<u16>() {
            return code >= 500 || code == 408 || code == 429;
        }
    }
    false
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
        let client = Client::builder()
            .user_agent(UA)
            .cookie_store(true)
            .timeout(std::time::Duration::from_secs(1800))
            .connect_timeout(std::time::Duration::from_secs(60))
            .build()
            .map_err(err("http client"))?;
        let mut ds = DSpace {
            base: normalise_base(base),
            user: user.to_string(),
            password: password.to_string(),
            client,
            xsrf: None,
            bearer: None,
            sections_cache: HashMap::new(),
            direct_ok: None,
        };
        ds.relogin().await?;
        Ok(ds)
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
            .map_err(err("connect"))?;
        self.track(&r);
        let xsrf = self.xsrf.clone().ok_or("server sent no DSPACE-XSRF-TOKEN (is this a DSpace 7+ REST API?)")?;
        let r = self
            .client
            .post(format!("{}/authn/login", self.base))
            .header("X-XSRF-TOKEN", xsrf)
            .form(&[("user", self.user.as_str()), ("password", self.password.as_str())])
            .send()
            .await
            .map_err(err("login"))?;
        self.track(&r);
        if r.status() != StatusCode::OK {
            return Err(format!("login failed (HTTP {}): check the email address and password", r.status().as_u16()));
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
        for attempt in 0..2 {
            let rb = make(self.build(method.clone(), path)).await?;
            let r = rb.send().await.map_err(|e| format!("network: {path}: {e}"))?;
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

    /// For each metadata field, the form section of this submission definition that holds it.
    async fn field_sections(&mut self, definition_href: &str) -> Result<HashMap<String, String>, String> {
        if let Some(m) = self.sections_cache.get(definition_href) {
            return Ok(m.clone());
        }
        let def = self.get_json(&format!("{definition_href}?embed=sections")).await?;
        let mut map = HashMap::new();
        let secs = def["_embedded"]["sections"]["_embedded"]["sections"].as_array().cloned().unwrap_or_default();
        for sec in secs {
            if sec["sectionType"] != "submission-form" {
                continue;
            }
            let id = sec["id"].as_str().unwrap_or_default().to_string();
            let form = self.get_json(&format!("/config/submissionforms/{id}")).await?;
            for row in form["rows"].as_array().cloned().unwrap_or_default() {
                for f in row["fields"].as_array().cloned().unwrap_or_default() {
                    for m in f["selectableMetadata"].as_array().cloned().unwrap_or_default() {
                        if let Some(md) = m["metadata"].as_str() {
                            map.entry(md.to_string()).or_insert_with(|| id.clone());
                        }
                    }
                }
            }
        }
        self.sections_cache.insert(definition_href.to_string(), map.clone());
        Ok(map)
    }

    /// Items already in a collection, by title and by dc.identifier.other (as this account sees
    /// them, private ones included): name -> item uuid.
    pub async fn titles_in(&mut self, collection: &str) -> Result<HashMap<String, String>, String> {
        let mut out = HashMap::new();
        let mut page = 0;
        loop {
            let d = self
                .get_json(&format!("/discover/search/objects?scope={collection}&dsoType=ITEM&size=100&page={page}"))
                .await?;
            let sr = &d["_embedded"]["searchResult"];
            for o in sr["_embedded"]["objects"].as_array().cloned().unwrap_or_default() {
                let it = &o["_embedded"]["indexableObject"];
                let uuid = it["uuid"].as_str().unwrap_or_default().to_string();
                for field in ["dc.title", "dc.identifier.other"] {
                    for t in it["metadata"][field].as_array().cloned().unwrap_or_default() {
                        if let Some(v) = t["value"].as_str() {
                            out.entry(v.to_string()).or_insert_with(|| uuid.clone());
                        }
                    }
                }
            }
            let total = sr["page"]["totalPages"].as_i64().unwrap_or(1);
            page += 1;
            if page >= total {
                break;
            }
        }
        Ok(out)
    }

    /// One page (100) of the items in a collection, or in the whole repository if `scope` is
    /// None, as this account sees them. Returns the items and the number of pages.
    pub async fn items_page(&mut self, scope: Option<&str>, page: usize) -> Result<(Vec<Value>, usize, usize), String> {
        let sc = scope.map(|s| format!("&scope={s}")).unwrap_or_default();
        let d = self
            .get_json(&format!("/discover/search/objects?dsoType=ITEM&size=100&page={page}{sc}"))
            .await?;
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

    /// Does the item have a non-empty file in its ORIGINAL bundle? Also returns that bundle's uuid.
    pub async fn item_file(&mut self, item: &str) -> Result<(bool, Option<String>, Option<String>), String> {
        let it = self.get_json(&format!("/core/items/{item}?embed=bundles/bitstreams")).await?;
        for b in it["_embedded"]["bundles"]["_embedded"]["bundles"].as_array().cloned().unwrap_or_default() {
            if b["name"] == "ORIGINAL" {
                let has = b["_embedded"]["bitstreams"]["_embedded"]["bitstreams"]
                    .as_array()
                    .is_some_and(|a| a.iter().any(|x| x["sizeBytes"].as_u64().unwrap_or(0) > 0));
                return Ok((has, b["uuid"].as_str().map(String::from), it["handle"].as_str().map(String::from)));
            }
        }
        Ok((false, None, it["handle"].as_str().map(String::from)))
    }

    async fn post_file(&mut self, bundle_id: &str, path: &Path) -> Result<Value, String> {
        let fname = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let p = format!("/core/bundles/{bundle_id}/bitstreams");
        let r = self
            .send(Method::POST, &p, |rb| {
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
        if self.direct_ok != Some(false) {
            match self.upload_direct(collection, path, title, fields).await {
                Ok(u) => {
                    self.direct_ok = Some(true);
                    return Ok(u);
                }
                Err(e) if e.starts_with("create item: HTTP 403") => self.direct_ok = Some(false),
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
                // leave no empty item behind; the retry creates a fresh one
                let p = format!("/core/items/{item_id}");
                let _ = self.send(Method::DELETE, &p, |rb| async { Ok(rb) }).await;
                Err(e)
            }
        }
    }

    /// Submission route.
    async fn upload_submission(&mut self, collection: &str, path: &Path, fields: &Fields<'_>,
                               form_only: &[(&str, &str)]) -> Result<Uploaded, String> {
        let p = format!("/submission/workspaceitems?owningCollection={collection}");
        let r = self.send(Method::POST, &p, |rb| async { Ok(rb.json(&json!({}))) }).await?;
        let wsi = Self::expect_json(r, "create draft").await?;
        let wid = wsi["id"].as_i64().ok_or("draft has no id")?;
        let res = self.fill_and_submit(&wsi, wid, path, fields, form_only).await;
        if res.is_err() {
            // leave nothing half-made behind
            let p = format!("/submission/workspaceitems/{wid}");
            let _ = self.send(Method::DELETE, &p, |rb| async { Ok(rb) }).await;
        }
        res
    }

    async fn fill_and_submit(&mut self, wsi: &Value, wid: i64, path: &Path, fields: &Fields<'_>,
                             form_only: &[(&str, &str)]) -> Result<Uploaded, String> {
        let item_href = wsi["_links"]["item"]["href"].as_str().ok_or("draft has no item link")?.to_string();
        let item_id = self.get_json(&item_href).await?["uuid"].as_str().ok_or("no item uuid")?.to_string();
        let def_href = wsi["_links"]["submissionDefinition"]["href"].as_str().ok_or("no submission definition")?.to_string();
        let sections = self.field_sections(&def_href).await?;

        let mut ops = vec![];
        let mut dropped = vec![];
        let placeholders = form_only.iter().filter(|(f, _)| !fields.iter().any(|(g, _)| g == f));
        let all = fields.iter().map(|(f, v)| (*f, v.as_str(), true)).chain(placeholders.map(|(f, v)| (*f, *v, false)));
        for (field, value, given) in all {
            if let Some(sec) = sections.get(field) {
                ops.push(json!({"op": "add", "path": format!("/sections/{sec}/{field}"), "value": [{"value": value}]}));
            } else if given {
                dropped.push(field.to_string());
            }
        }
        let p = format!("/submission/workspaceitems/{wid}");
        self.json_patch(&p, Value::Array(ops), "set metadata").await?;

        let fname = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let r = self
            .send(Method::POST, &p, |rb| {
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
        let checksum = up["sections"]["upload"]["files"][0]["checkSum"]["value"].as_str().map(String::from);
        let bitstream = up["sections"]["upload"]["files"][0]["uuid"].as_str().unwrap_or_default().to_string();

        let after = self
            .json_patch(&p, json!([{"op": "add", "path": "/sections/license/granted", "value": "true"}]), "accept licence")
            .await?;
        if let Some(errs) = after["errors"].as_array().filter(|e| !e.is_empty()) {
            let what: Vec<String> = errs
                .iter()
                .map(|e| format!("{} {}", e["message"].as_str().unwrap_or(""), e["paths"]))
                .collect();
            return Err(format!("the collection's form needs more: {}", what.join("; ")));
        }

        let uri = format!("{}/submission/workspaceitems/{wid}", self.base);
        let r = self
            .send(Method::POST, "/workflow/workflowitems", |rb| {
                let u = uri.clone();
                async move { Ok(rb.header("Content-Type", "text/uri-list").body(u)) }
            })
            .await?;
        let st = r.status();
        if !st.is_success() {
            let body = r.text().await.unwrap_or_default();
            return Err(format!("submit: HTTP {} {}", st.as_u16(), body.chars().take(300).collect::<String>()));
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

#[cfg(test)]
mod tests {
    use super::is_transient;

    #[test]
    fn classifies_errors() {
        for e in ["network: /core/bundles/x/bitstreams: error sending request", "upload file: HTTP 502 Bad Gateway",
                  "upload file: HTTP 504 ", "create item: HTTP 429 Too Many Requests", "upload file: HTTP 408 ",
                  "operation timed out"] {
            assert!(is_transient(e), "{e}");
        }
        for e in ["create item: HTTP 403 {}", "upload file: HTTP 413 Request Entity Too Large", "set metadata: HTTP 422 x",
                  "GET /core/items/x: HTTP 404", "the collection's form needs more: x"] {
            assert!(!is_transient(e), "{e}");
        }
    }
}
