//! Minimal DSpace 7+ REST client: password login (with XSRF handling and
//! automatic re-login), listing the collections the account administers, and
//! the "admin route" upload: create an archived item with only dc.title and
//! dc.description, add an ORIGINAL bundle, upload the file into it.

use reqwest::{multipart, Client, Method, RequestBuilder, Response, StatusCode};
use serde::Serialize;
use serde_json::{json, Value};
use std::path::Path;

const UA: &str = concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION"));

pub struct DSpace {
    pub base: String,
    user: String,
    password: String,
    client: Client,
    xsrf: Option<String>,
    bearer: Option<String>,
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
    pub bitstream: String,
    pub checksum: Option<String>,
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
            let r = rb.send().await.map_err(err(path))?;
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
                .get_json(&format!("/core/collections/search/findAdminAuthorized?size=100&page={page}"))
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

    /// Admin route: needs collection-admin rights; bypasses the submission form.
    pub async fn upload(&mut self, collection: &str, path: &Path, title: &str, description: &str) -> Result<Uploaded, String> {
        let body = json!({
            "name": title, "inArchive": true, "discoverable": true, "withdrawn": false, "type": "item",
            "metadata": {
                "dc.title": [{"value": title}],
                "dc.description": [{"value": description}]
            }
        });
        let p = format!("/core/items?owningCollection={collection}");
        let r = self.send(Method::POST, &p, |rb| { let b = body.clone(); async move { Ok(rb.json(&b)) } }).await?;
        let item = Self::expect_json(r, "create item").await?;
        let item_id = item["uuid"].as_str().ok_or("no item uuid")?.to_string();

        let p = format!("/core/items/{item_id}/bundles");
        let r = self
            .send(Method::POST, &p, |rb| async { Ok(rb.json(&json!({"name": "ORIGINAL", "metadata": {}}))) })
            .await?;
        let bundle = Self::expect_json(r, "create bundle").await?;
        let bundle_id = bundle["uuid"].as_str().ok_or("no bundle uuid")?.to_string();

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
                    let part = multipart::Part::stream_with_length(reqwest::Body::wrap_stream(stream), len)
                        .file_name(fname);
                    Ok(rb.multipart(multipart::Form::new().part("file", part)))
                }
            })
            .await?;
        let bs = Self::expect_json(r, "upload file").await?;

        let item = self.get_json(&format!("/core/items/{item_id}")).await.unwrap_or(item);
        Ok(Uploaded {
            item: item_id,
            handle: item["handle"].as_str().map(String::from),
            bitstream: bs["uuid"].as_str().unwrap_or_default().to_string(),
            checksum: bs["checkSum"]["value"].as_str().map(String::from),
        })
    }
}
