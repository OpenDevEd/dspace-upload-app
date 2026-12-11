//! Crossref: look items up (is there a DOI already, and what metadata does Crossref have?),
//! build deposit XML for dissertations (schema 5.3.1), send a batch to Crossref's test or
//! live system, and read the batch's result.
//!
//! DOIs are 10.<prefix>/<stem>.<handle number>, e.g. 10.12345/dub.1095 for handle
//! 123456789/1095, so registering an item again updates its record instead of making a
//! second DOI.

use crate::prefs::CrossrefPrefs;
use serde::Serialize;
use serde_json::Value;

const UA: &str = concat!("dspace-upload-app/", env!("CARGO_PKG_VERSION"), " (https://github.com/OpenDevEd/dspace-upload-app)");

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Dissertation,
    Article,
    Other,
    Unknown,
}

/// What we need from a DSpace item.
#[derive(Serialize, Clone, Debug)]
pub struct Candidate {
    pub uuid: String,
    pub handle: String,
    pub uri: String,
    pub title: String,
    pub authors: Vec<String>,
    pub year: Option<String>,
    /// month and day of dc.date.issued, when it has them
    pub month_day: Option<(String, Option<String>)>,
    pub publisher: Option<String>,
    pub language: Option<String>,
    pub abstract_: Option<String>,
    pub dc_type: Option<String>,
    pub kind: Kind,
    /// a DOI the item already has in DSpace
    pub doi: Option<String>,
    /// where the item's own DOI is written (an identifier field, not a citation): the field and
    /// the value as it stands. Also a dc.identifier.doi value with no DOI in it (say "10"). A DOI
    /// registered for the item replaces this value: one that was never registered (an idea, not
    /// a DOI) gives way to a new one.
    pub doi_value: Option<(String, String)>,
    /// no dc.type: the kind was guessed from the title and description (Check only; Register
    /// needs a dc.type that says thesis)
    pub kind_guessed: bool,
    /// why the item is not public (private, withdrawn, not archived yet), if it is not
    pub not_public: Option<&'static str>,
    /// uploaded by this app and not catalogued yet: the description it sets, and no author
    pub uncatalogued: bool,
}

fn values(m: &Value, field: &str) -> Vec<String> {
    m[field]
        .as_array()
        .map(|a| a.iter().filter_map(|v| v["value"].as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect())
        .unwrap_or_default()
}

fn first(m: &Value, field: &str) -> Option<String> {
    values(m, field).into_iter().next()
}

/// A DOI in a value such as "10.1234/x", "doi:10.1234/x" or "https://doi.org/10.1234/x": "10."
/// and 4 to 9 digits, a slash and a suffix, at the start, after "doi:" or after "doi.org/".
pub fn doi_in(v: &str) -> Option<String> {
    let l = v.trim();
    let mut from = 0;
    while let Some(j) = l[from..].find("10.") {
        let i = from + j;
        from = i + 3;
        let before = l[..i].to_lowercase();
        let ok = before.is_empty() || before.ends_with("doi:") || before.ends_with("doi.org/") || before.ends_with("doi: ");
        let rest = l[i..].split_whitespace().next().unwrap_or("");
        let digits = rest[3..].chars().take_while(|c| c.is_ascii_digit()).count();
        let suffix_ok = rest[3 + digits..].starts_with('/') && rest.len() > 4 + digits;
        if ok && (4..=9).contains(&digits) && suffix_ok {
            return Some(rest.trim_end_matches(['.', ',', ';', ')']).to_string());
        }
    }
    None
}

/// Words of a dc.type that make the item a thesis (accents folded).
const THESIS_TYPES: [&str; 4] = ["thesis", "these", "memoire", "dissertation"];
/// Words and starts of phrases that suggest a thesis when there is no dc.type (a guess:
/// good enough for Check, not for registering). Not "these" (folded "thèse": the English
/// word is in every other abstract) and "master" only in the title ("master regulator").
const THESIS_WORDS: [&str; 4] = ["memoire", "thesis", "dissertation", "doctorat"];
const THESIS_PHRASES: [&str; 5] = ["projet de fin d", "travail de fin d", "en vue de l obtention", "grade de licen", "diplome de"];

fn has_word(words: &[String], w: &str) -> bool {
    words.iter().any(|x| x == w)
}

/// Thesis, article, other type, or unknown (no dc.type and nothing that looks like a thesis).
/// Whole words only: "Article de synthèse" is an article, "Master plan" only a guess.
pub fn kind_of(dc_type: Option<&str>, title: &str, description: &str) -> Kind {
    match dc_type.map(norm_words) {
        Some(w) if THESIS_TYPES.iter().any(|t| has_word(&w, t)) || format!(" {} ", w.join(" ")).contains(" travail de fin ") => Kind::Dissertation,
        Some(w) if has_word(&w, "article") => Kind::Article,
        Some(_) => Kind::Other,
        None => {
            let raw = format!("{title} {description}").to_lowercase();
            let these = raw.split(|c: char| !c.is_alphanumeric()).any(|x| x == "thèse" || x == "thèses");
            let w = norm_words(&format!("{title} {description}"));
            let text = format!(" {} ", w.join(" "));
            if these
                || has_word(&norm_words(title), "master")
                || THESIS_WORDS.iter().any(|t| has_word(&w, t))
                || THESIS_PHRASES.iter().any(|p| text.contains(&format!(" {p}")))
            {
                Kind::Dissertation
            } else {
                Kind::Unknown
            }
        }
    }
}

/// ISO 639-1 codes, the values Crossref accepts in `language`.
const ISO639_1: &str = "aa ab ae af ak am an ar as av ay az ba be bg bh bi bm bn bo br bs ca ce ch co cr cs cu cv cy da de dv dz ee el en eo es et eu fa ff fi fj fo fr fy ga gd gl gn gu gv ha he hi ho hr ht hu hy hz ia id ie ig ii ik io is it iu ja jv ka kg ki kj kk kl km kn ko kr ks ku kv kw ky la lb lg li ln lo lt lu lv mg mh mi mk ml mn mr ms mt my na nb nd ne ng nl nn no nr nv ny oc oj om or os pa pi pl ps pt qu rm rn ro ru rw sa sc sd se sg si sk sl sm sn so sq sr ss st su sv sw ta te tg th ti tk tl tn to tr ts tt tw ty ug uk ur uz ve vi vo wa wo xh yi yo za zh zu";

/// Is this author value a person's name as Crossref needs it? Not a note such as
/// "Sous la direction de : …", and short enough not to be cut (60 characters per part).
pub fn author_ok(a: &str) -> bool {
    let l = norm_words(a).join(" ");
    let note = a.contains(':') || a.contains(';')
        || ["sous la direction", "dirige par", "directeur", "directrice", "encadre", "encadreur", "promoteur", "supervis"]
            .iter().any(|w| l.starts_with(w) || l.contains(&format!(" {w}")));
    let (given, surname) = split_name(a);
    !note && !surname.is_empty() && surname.chars().count() <= 60 && given.is_none_or(|g| g.chars().count() <= 60)
}

pub fn candidate(item: &Value) -> Candidate {
    let m = &item["metadata"];
    let title = first(m, "dc.title").unwrap_or_default();
    let description = values(m, "dc.description").join(" ");
    let dc_type = first(m, "dc.type");
    // the item's own identifiers first; then a DOI in a citation or relation (a version published elsewhere)
    let own = ["dc.identifier.doi", "dc.identifier", "dc.identifier.uri", "dc.identifier.other"];
    let mut doi_value = own.iter().find_map(|f| values(m, f).into_iter().find(|v| doi_in(v).is_some()).map(|v| (f.to_string(), v)));
    let mut doi = doi_value.as_ref().and_then(|(_, v)| doi_in(v));
    if doi.is_none() {
        let mut ids = vec![];
        for f in ["dc.identifier.citation", "dc.relation.uri"] {
            ids.extend(values(m, f));
        }
        doi = ids.iter().find_map(|v| doi_in(v));
    }
    if doi.is_none() {
        doi_value = first(m, "dc.identifier.doi").map(|v| ("dc.identifier.doi".to_string(), v));
    }
    let handle = item["handle"].as_str().unwrap_or_default().to_string();
    // the landing page: the handle URL, else the first web address that is not a DOI
    let uris: Vec<String> = values(m, "dc.identifier.uri").into_iter().filter(|u| u.starts_with("http") && !u.contains("doi.org")).collect();
    let uri = uris.iter().find(|u| !handle.is_empty() && u.ends_with(&handle)).or(uris.first()).cloned().unwrap_or_default();
    let issued = first(m, "dc.date.issued").unwrap_or_default();
    let year = Some(issued.chars().take(4).collect::<String>()).filter(|y| y.len() == 4 && y.chars().all(|c| c.is_ascii_digit()));
    let month_day = year.as_ref().and_then(|_| {
        let parts: Vec<&str> = issued.get(5..).unwrap_or("").split(['-', 'T']).collect();
        let two = |p: Option<&&str>, max: u32| p.filter(|x| x.len() == 2).and_then(|x| x.parse::<u32>().ok()).filter(|n| (1..=max).contains(n)).map(|n| format!("{n:02}"));
        two(parts.first(), 12).map(|mo| (mo, two(parts.get(1), 31)))
    });
    // "fr", "fr_FR", "fr-BE": the ISO 639-1 code; anything else ("other", "fre") is left out
    let language = first(m, "dc.language.iso")
        .map(|l| l.to_lowercase())
        .filter(|l| l.len() == 2 || l.chars().nth(2).is_some_and(|c| c == '_' || c == '-'))
        .map(|l| l.chars().take(2).collect::<String>())
        .filter(|l| ISO639_1.split(' ').any(|c| c == l));
    let flag = |k: &str| item[k].as_bool();
    let not_public = if flag("withdrawn") == Some(true) {
        Some("withdrawn")
    } else if flag("inArchive") == Some(false) {
        Some("not archived yet")
    } else if flag("discoverable") == Some(false) {
        Some("private")
    } else {
        None
    };
    let kind = kind_of(dc_type.as_deref(), &title, &description);
    Candidate {
        uuid: item["uuid"].as_str().unwrap_or_default().to_string(),
        kind_guessed: dc_type.is_none() && kind == Kind::Dissertation,
        kind,
        not_public,
        handle,
        uri,
        title,
        authors: values(m, "dc.contributor.author"),
        year,
        month_day,
        publisher: first(m, "dc.publisher"),
        language,
        abstract_: first(m, "dc.description.abstract"),
        dc_type,
        doi,
        doi_value,
        uncatalogued: description.contains("File last modified:") && values(m, "dc.contributor.author").is_empty(),
    }
}

/// What a dissertation record still lacks or has wrong (DSpace field names); empty when ready.
pub fn missing(c: &Candidate) -> Vec<String> {
    let this_year = chrono::Datelike::year(&chrono::Local::now());
    let mut out: Vec<String> = vec![];
    if c.title.is_empty() {
        out.push("dc.title".into());
    }
    if c.authors.is_empty() {
        out.push("dc.contributor.author".into());
    }
    for a in c.authors.iter().filter(|a| !author_ok(a)) {
        // e.g. a supervisor note in the author field: it belongs in dc.contributor.advisor
        out.push(format!("dc.contributor.author: not a person's name: \"{}\"", cut(a, 60)));
    }
    let year_ok = c.year.as_deref().and_then(|y| y.parse::<i32>().ok()).is_some_and(|y| (1900..=this_year).contains(&y));
    if !year_ok {
        out.push("dc.date.issued".into());
    }
    if c.handle.rsplit('/').next().is_none_or(|n| n.is_empty()) {
        out.push("handle".into());
    }
    if c.uri.is_empty() {
        out.push("dc.identifier.uri".into());
    }
    out
}

/// 10.<prefix>/<stem>.<handle number>
pub fn doi_for(cfg: &CrossrefPrefs, handle: &str) -> Option<String> {
    let n = handle.rsplit('/').next().filter(|n| !n.is_empty())?;
    let stem = cfg.stem.trim().trim_matches('.');
    let prefix = cfg.prefix.trim().trim_end_matches('/');
    Some(if stem.is_empty() { format!("{prefix}/{n}") } else { format!("{prefix}/{stem}.{n}") })
}

/// What the settings still lack before anything can be sent to Crossref.
pub fn settings_missing(cfg: &CrossrefPrefs) -> Vec<&'static str> {
    let mut out = vec![];
    let p = cfg.prefix.trim();
    if !(p.starts_with("10.") && p.len() > 3 && !p.contains('/')) {
        out.push("prefix");
    }
    for (v, name) in [(&cfg.user, "user"), (&cfg.password, "password"), (&cfg.depositor_name, "depositor_name"),
                      (&cfg.email, "email"), (&cfg.institution, "institution")] {
        if v.trim().is_empty() {
            out.push(name);
        }
    }
    if !cfg.stem.trim().trim_matches('.').chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        out.push("stem (letters, digits and . _ - only)");
    }
    if !cfg.user.trim().is_empty() && !user_ok(&cfg.user) {
        out.push("user (a personal login is email/role)");
    }
    out
}

/// A role name, or a personal login with its role: email/role (or email:role).
pub fn user_ok(user: &str) -> bool {
    let id = login_id(&CrossrefPrefs { user: user.to_string(), ..Default::default() });
    if id.chars().any(char::is_whitespace) {
        return false;
    }
    match id.split_once('/') {
        Some((email, role)) => !email.is_empty() && !role.is_empty(),
        None => !id.contains('@'),
    }
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            // characters XML 1.0 does not allow
            c if (c as u32) < 0x20 && !matches!(c, '\t' | '\n' | '\r') => o.push(' '),
            c => o.push(c),
        }
    }
    o
}

fn cut(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// "Surname, Given" -> (given, surname); a name without a comma is all surname.
fn split_name(a: &str) -> (Option<String>, String) {
    match a.split_once(',') {
        Some((s, g)) if !s.trim().is_empty() => {
            let g = g.trim();
            ((!g.is_empty()).then(|| g.to_string()), s.trim().to_string())
        }
        _ => (None, a.trim().to_string()),
    }
}

/// A deposit batch of dissertations, as Crossref schema 5.3.1 XML.
pub fn batch_xml(cfg: &CrossrefPrefs, items: &[(&Candidate, String)], batch_id: &str, timestamp: &str) -> String {
    let mut x = String::new();
    x.push_str(r#"<?xml version="1.0" encoding="UTF-8"?>
<doi_batch version="5.3.1" xmlns="http://www.crossref.org/schema/5.3.1" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" xmlns:jats="http://www.ncbi.nlm.nih.gov/JATS1" xsi:schemaLocation="http://www.crossref.org/schema/5.3.1 https://www.crossref.org/schemas/crossref5.3.1.xsd">
"#);
    x.push_str(&format!(
        "<head><doi_batch_id>{}</doi_batch_id><timestamp>{}</timestamp><depositor><depositor_name>{}</depositor_name><email_address>{}</email_address></depositor><registrant>{}</registrant></head>\n<body>\n",
        esc(batch_id), esc(timestamp), esc(&cut(&cfg.depositor_name, 130)), esc(cfg.email.trim()), esc(&cut(&cfg.institution, 255))
    ));
    for (c, doi) in items {
        let lang = c.language.as_deref().map(|l| format!(r#" language="{l}""#)).unwrap_or_default();
        x.push_str(&format!("<dissertation publication_type=\"full_text\"{lang}>\n<contributors>"));
        for (i, a) in c.authors.iter().enumerate() {
            let (given, surname) = split_name(a);
            let seq = if i == 0 { "first" } else { "additional" };
            x.push_str(&format!(r#"<person_name sequence="{seq}" contributor_role="author">"#));
            if let Some(g) = given {
                x.push_str(&format!("<given_name>{}</given_name>", esc(&cut(&g, 60))));
            }
            x.push_str(&format!("<surname>{}</surname></person_name>", esc(&cut(&surname, 60))));
        }
        x.push_str("</contributors>\n");
        x.push_str(&format!("<titles><title>{}</title></titles>\n", esc(&c.title)));
        if let Some(ab) = &c.abstract_ {
            let lang = c.language.as_deref().map(|l| format!(r#" xml:lang="{l}""#)).unwrap_or_default();
            x.push_str(&format!("<jats:abstract{lang}><jats:p>{}</jats:p></jats:abstract>\n", esc(ab)));
        }
        let md = match &c.month_day {
            Some((m, Some(d))) => format!("<month>{m}</month><day>{d}</day>"),
            Some((m, None)) => format!("<month>{m}</month>"),
            None => String::new(),
        };
        x.push_str(&format!("<approval_date>{md}<year>{}</year></approval_date>\n", esc(c.year.as_deref().unwrap_or_default())));
        x.push_str(&format!("<institution><institution_name>{}</institution_name>", esc(&cut(&cfg.institution, 1024))));
        if let Some(p) = c.publisher.as_deref().filter(|p| p.trim() != cfg.institution.trim()) {
            x.push_str(&format!("<institution_department>{}</institution_department>", esc(&cut(p, 1024))));
        }
        x.push_str("</institution>\n");
        x.push_str(&format!("<doi_data><doi>{}</doi><resource>{}</resource></doi_data>\n</dissertation>\n", esc(doi), esc(&c.uri)));
    }
    x.push_str("</body>\n</doi_batch>\n");
    x
}

/// Crossref's login: a role account as typed, or a personal account as "email/role"
/// (also accepted as "email:role", the form some tools store it in).
pub fn login_id(cfg: &CrossrefPrefs) -> String {
    let u = cfg.user.trim();
    if u.contains('@') && !u.contains('/') { u.replacen(':', "/", 1) } else { u.to_string() }
}

/// The one place that decides which Crossref system is used: the live one only when the
/// settings say so explicitly, otherwise the test system.
pub fn host(live: bool) -> &'static str {
    if live { "https://doi.crossref.org" } else { "https://test.crossref.org" }
}

pub fn deposit_url(cfg: &CrossrefPrefs) -> String {
    format!("{}/servlet/deposit", host(cfg.live))
}

pub fn result_url(cfg: &CrossrefPrefs) -> String {
    format!("{}/servlet/submissionDownload", host(cfg.live))
}

pub fn client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent(UA)
        .timeout(std::time::Duration::from_secs(120))
        .build()
        .expect("http client")
}

/// Send one batch to Crossref. Crossref queues it; the result comes later (see `result`).
pub async fn deposit(client: &reqwest::Client, cfg: &CrossrefPrefs, batch_id: &str, xml: String) -> Result<(), String> {
    let part = reqwest::multipart::Part::bytes(xml.into_bytes())
        .file_name(format!("{batch_id}.xml"))
        .mime_str("application/xml")
        .map_err(|e| e.to_string())?;
    let form = reqwest::multipart::Form::new()
        .text("operation", "doMDUpload")
        .text("login_id", login_id(cfg))
        .text("login_passwd", cfg.password.clone())
        .part("fname", part);
    let r = client
        .post(deposit_url(cfg))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("network: Crossref deposit: {e}"))?;
    let st = r.status();
    let body = r.text().await.unwrap_or_default();
    // Crossref answers a received batch with a page saying SUCCESS
    if st.as_u16() == 401 || st.as_u16() == 403 {
        return Err(login_refused(cfg, st.as_u16()));
    }
    if !st.is_success() || !body.to_uppercase().contains("SUCCESS") {
        let text: String = strip_tags(&body).chars().take(300).collect();
        return Err(format!("Crossref deposit: HTTP {} {}", st.as_u16(), text.trim()));
    }
    Ok(())
}

/// Is this error Crossref refusing the login? (The message login_refused writes.)
pub fn is_login_refused(e: &str) -> bool {
    e.contains("refused the login")
}

/// Crossref refused the login: say what to check, in place of its login page.
fn login_refused(cfg: &CrossrefPrefs, code: u16) -> String {
    let id = login_id(cfg);
    let hint = if id.contains('@') && !id.contains('/') {
        " A personal login needs its role: email/role (for example me@example.org/myrole)."
    } else {
        ""
    };
    let system = if cfg.live { "live" } else { "test" };
    format!("Crossref ({system} system) refused the login {id} (HTTP {code}): check the user and password in the Crossref settings.{hint}")
}

/// The text of an HTML page: tags removed, and the contents of <style> and <script> too.
fn strip_tags(s: &str) -> String {
    let mut s = s.to_string();
    for tag in ["style", "script"] {
        while let Some(i) = s.to_lowercase().find(&format!("<{tag}")) {
            let close = format!("</{tag}>");
            let end = s.to_lowercase()[i..].find(&close).map(|j| i + j + close.len()).unwrap_or(s.len());
            s.replace_range(i..end, " ");
        }
    }
    let mut o = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => { inside = false; o.push(' '); }
            c if !inside => o.push(c),
            _ => {}
        }
    }
    o.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct RecordResult {
    /// empty for a message about the whole batch (e.g. it did not pass the schema)
    pub doi: String,
    /// registered: Crossref said "Success" or "Warning" (registered, with a remark in `msg`)
    pub ok: bool,
    pub msg: String,
}

/// A message Crossref gave about the whole batch rather than one record, if any.
pub fn batch_message(rs: &[RecordResult]) -> Option<String> {
    rs.iter().find(|r| r.doi.is_empty() && !r.ok && !r.msg.is_empty()).map(|r| r.msg.clone())
}

/// The text between <tag ...> and </tag>, and the tag's attributes, for each occurrence.
fn elements<'a>(xml: &'a str, tag: &str) -> Vec<(&'a str, &'a str)> {
    let (open, close) = (format!("<{tag}"), format!("</{tag}>"));
    let mut out = vec![];
    let mut rest = xml;
    while let Some(i) = rest.find(&open) {
        let after = &rest[i + open.len()..];
        if !after.starts_with([' ', '>', '/']) {
            rest = after;
            continue;
        }
        let Some(gt) = after.find('>') else { break };
        let attrs = &after[..gt];
        let inner_start = &after[gt + 1..];
        let Some(end) = inner_start.find(&close) else { break };
        out.push((attrs, &inner_start[..end]));
        rest = &inner_start[end + close.len()..];
    }
    out
}

fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let key = format!("{name}=\"");
    let i = attrs.find(&key)? + key.len();
    let j = attrs[i..].find('"')?;
    Some(&attrs[i..i + j])
}

/// Parse a submission result: None while Crossref is still working on the batch.
pub fn parse_result(xml: &str) -> Option<Vec<RecordResult>> {
    let (attrs, inner) = elements(xml, "doi_batch_diagnostic").into_iter().next()?;
    if attr(attrs, "status") != Some("completed") {
        return None;
    }
    Some(
        elements(inner, "record_diagnostic")
            .into_iter()
            .map(|(a, body)| {
                let doi = elements(body, "doi").first().map(|(_, d)| d.trim().to_string()).unwrap_or_default();
                let msg = elements(body, "msg").first().map(|(_, m)| m.trim().to_string()).unwrap_or_default();
                RecordResult { doi, ok: matches!(attr(a, "status"), Some("Success") | Some("Warning")), msg }
            })
            .collect(),
    )
}

/// Ask Crossref for a batch's result: None while it is still queued or in progress; with the
/// result, Crossref's XML as received. Sent as a form (POST), so the password is not in a URL.
pub async fn result(client: &reqwest::Client, cfg: &CrossrefPrefs, batch_id: &str) -> Result<Option<(Vec<RecordResult>, String)>, String> {
    let form = reqwest::multipart::Form::new()
        .text("usr", login_id(cfg))
        .text("pwd", cfg.password.clone())
        .text("doi_batch_id", batch_id.to_string())
        .text("type", "result");
    let r = client
        .post(result_url(cfg))
        .multipart(form)
        .send()
        .await
        .map_err(|e| format!("network: Crossref result: {e}"))?;
    let st = r.status();
    let body = r.text().await.unwrap_or_default();
    if st.as_u16() == 401 || st.as_u16() == 403 {
        return Err(login_refused(cfg, st.as_u16()));
    }
    if !st.is_success() {
        return Err(format!("Crossref result: HTTP {} {}", st.as_u16(), strip_tags(&body).chars().take(200).collect::<String>()));
    }
    Ok(parse_result(&body).map(|r| (r, body)))
}

/// What Crossref already knows about an item.
#[derive(Serialize, Clone, Debug, Default)]
pub struct Found {
    /// "match" (very likely the same work) or "possible" (needs a look)
    pub verdict: String,
    pub similarity: f64,
    pub doi: String,
    pub title: String,
    #[serde(rename = "type")]
    pub ctype: String,
    pub container: String,
    pub issn: String,
    pub volume: String,
    pub issue: String,
    pub page: String,
    pub year: String,
    pub publisher: String,
    pub authors: String,
}

fn norm_words(s: &str) -> Vec<String> {
    let folded: String = s
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    folded.split_whitespace().map(String::from).collect()
}

/// How alike two titles are: 0 (nothing in common) to 1 (same words).
pub fn similarity(a: &str, b: &str) -> f64 {
    use std::collections::HashSet;
    let (wa, wb): (HashSet<String>, HashSet<String>) = (norm_words(a).into_iter().collect(), norm_words(b).into_iter().collect());
    if wa.is_empty() || wb.is_empty() {
        return 0.0;
    }
    2.0 * wa.intersection(&wb).count() as f64 / (wa.len() + wb.len()) as f64
}

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Array(a) => a.first().map(s).unwrap_or_default(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// Judge one Crossref search result against the item.
pub fn judge(c: &Candidate, w: &Value) -> Option<Found> {
    let title = s(&w["title"]);
    let sim = similarity(&c.title, &title);
    let year = w["issued"]["date-parts"][0][0].as_i64().map(|y| y.to_string()).unwrap_or_default();
    let year_ok = match (c.year.as_deref().and_then(|y| y.parse::<i64>().ok()), year.parse::<i64>().ok()) {
        (Some(a), Some(b)) => (a - b).abs() <= 1,
        _ => true,
    };
    let families: Vec<String> = w["author"].as_array().map(|a| a.iter().map(|x| s(&x["family"])).collect()).unwrap_or_default();
    let author_ok = match c.authors.first() {
        Some(a) if !families.is_empty() => {
            let ours = norm_words(&split_name(a).1);
            families.iter().any(|f| norm_words(f).iter().any(|x| ours.contains(x)))
        }
        _ => true,
    };
    let verdict = if sim >= 0.9 && year_ok && author_ok {
        "match"
    } else if sim >= 0.75 {
        "possible"
    } else {
        return None;
    };
    Some(Found {
        verdict: verdict.into(),
        similarity: (sim * 100.0).round() / 100.0,
        doi: s(&w["DOI"]),
        title,
        ctype: s(&w["type"]),
        container: s(&w["container-title"]),
        issn: w["ISSN"].as_array().map(|a| a.iter().map(s).collect::<Vec<_>>().join("; ")).unwrap_or_default(),
        volume: s(&w["volume"]),
        issue: s(&w["issue"]),
        page: s(&w["page"]),
        year,
        publisher: s(&w["publisher"]),
        authors: w["author"]
            .as_array()
            .map(|a| a.iter().map(|x| format!("{}, {}", s(&x["family"]), s(&x["given"]))).collect::<Vec<_>>().join("; "))
            .unwrap_or_default(),
    })
}

/// Is this DOI under the prefix in the settings (case does not matter in DOIs)?
pub fn has_prefix(cfg: &CrossrefPrefs, doi: &str) -> bool {
    let p = cfg.prefix.trim().trim_end_matches('/').to_lowercase();
    p.starts_with("10.") && doi.to_lowercase().starts_with(&format!("{p}/"))
}

/// Where a registered DOI points (live system): its URL, or None if the DOI is not registered.
/// Asks the DOI resolver, which knows a DOI as soon as Crossref has accepted it (Crossref's
/// search can take longer to list it). Test-system DOIs are never registered there.
pub async fn doi_target(client: &reqwest::Client, doi: &str) -> Result<Option<String>, String> {
    // a dropped connection, a timeout or a busy server is tried again (5, 10, 20, 40, 80 s):
    // a failed check means the thesis is skipped for this run
    let mut tries = 0;
    let r = loop {
        tries += 1;
        let (retry, err) = match client.get(format!("https://doi.org/api/handles/{doi}")).send().await {
            Ok(r) if r.status().as_u16() == 429 || r.status().as_u16() == 408 || r.status().is_server_error() => {
                (true, format!("doi.org: HTTP {}", r.status().as_u16()))
            }
            Ok(r) => break r,
            Err(e) => (true, format!("network: doi.org: {e}")),
        };
        if !retry || tries >= crate::dspace::PAGE_TRIES {
            return Err(if tries > 1 { format!("{err} (after {tries} tries)") } else { err });
        }
        tokio::time::sleep(std::time::Duration::from_secs(crate::dspace::retry_wait(tries))).await;
    };
    match r.status().as_u16() {
        200 => {
            let v: Value = r.json().await.map_err(|e| format!("doi.org: {e}"))?;
            if v["responseCode"] != 1 {
                return Ok(None);
            }
            let url = v["values"].as_array().and_then(|a| a.iter().find(|x| x["type"] == "URL")).and_then(|x| x["data"]["value"].as_str());
            Ok(Some(url.unwrap_or_default().to_string()))
        }
        404 => Ok(None),
        n => Err(format!("doi.org: HTTP {n}")),
    }
}

/// Is `url` (where a DOI points) this item's landing page? http/https, a trailing slash and
/// case in the host do not matter.
pub fn same_page(url: &str, uri: &str) -> bool {
    let n = |u: &str| u.trim().trim_end_matches('/').replacen("http://", "https://", 1).to_lowercase();
    !uri.trim().is_empty() && n(url) == n(uri)
}

/// Pause between Crossref searches, in milliseconds. Crossref says its limit in each answer
/// (x-rate-limit-limit requests per x-rate-limit-interval; on 9 December 2026 1 per second
/// anonymously, 3 per second with mailto), and the pause is kept a quarter above that
/// (FLOOR_MS); it is doubled (up to 4 s) each time Crossref still answers "too many
/// requests", and eased back to the floor while searches succeed.
static PACE_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1250);
static FLOOR_MS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1250);
const PACE_MAX_MS: u64 = 4000;

/// The pause that keeps a quarter under Crossref's stated limit, from its two headers.
fn floor_from(limit: Option<u64>, interval: Option<&str>) -> Option<u64> {
    let limit = limit.filter(|n| *n > 0)?;
    let secs: u64 = interval?.trim().trim_end_matches('s').parse().ok()?;
    Some((secs * 1000 * 5 / 4).div_ceil(limit).clamp(100, PACE_MAX_MS))
}
/// Tries per search: a refusal for speed (429), a server error, a network error or a timeout
/// is tried again, after a growing wait (or Crossref's Retry-After).
const SEARCH_TRIES: u32 = 6;

/// Wait before try n (1, 2, …) of a search: Crossref's Retry-After if it gave one, else
/// 5, 10, 20, 40, 80 seconds, never more than 2 minutes.
fn search_wait(n: u32, retry_after: Option<u64>) -> u64 {
    retry_after.unwrap_or(5u64 << (n.saturating_sub(1)).min(5)).min(120)
}

/// A GET from Crossref's REST API, paced to the limit Crossref states and tried again after a
/// refusal for speed, a server error, a network error or a timeout. None on 404 (no such work).
async fn api_get(client: &reqwest::Client, url: &str, params: &[(&str, &str)], what: &str) -> Result<Option<Value>, String> {
    use std::sync::atomic::Ordering;
    let mut tries = 0;
    let r = loop {
        tries += 1;
        tokio::time::sleep(std::time::Duration::from_millis(PACE_MS.load(Ordering::SeqCst))).await;
        let sent = client.get(url).query(params).send().await;
        if let Ok(r) = &sent {
            // keep under the limit Crossref states for this pool
            let h = |k: &str| r.headers().get(k).and_then(|v| v.to_str().ok()).map(str::to_string);
            if let Some(f) = floor_from(h("x-rate-limit-limit").and_then(|v| v.parse().ok()), h("x-rate-limit-interval").as_deref()) {
                FLOOR_MS.store(f, Ordering::SeqCst);
            }
        }
        let floor = FLOOR_MS.load(Ordering::SeqCst);
        let (retry, retry_after, err) = match sent {
            Ok(r) if r.status().is_success() => {
                // going well: ease the pause back towards the stated limit
                let _ = PACE_MS.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |p| Some((p * 9 / 10).max(floor)));
                break r;
            }
            Ok(r) if r.status().as_u16() == 404 => return Ok(None),
            Ok(r) => {
                let st = r.status();
                if st.as_u16() == 429 {
                    let _ = PACE_MS.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |p| Some((p.max(floor) * 2).min(PACE_MAX_MS)));
                }
                let ra = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).and_then(|v| v.parse::<u64>().ok());
                (st.as_u16() == 429 || st.is_server_error(), ra, format!("{what}: HTTP {}", st.as_u16()))
            }
            // the connection failed or timed out: worth trying again
            Err(e) => (true, None, format!("network: {what}: {e}")),
        };
        if !retry || tries >= SEARCH_TRIES {
            return Err(if tries > 1 { format!("{err} (after {tries} tries)") } else { err });
        }
        tokio::time::sleep(std::time::Duration::from_secs(search_wait(tries, retry_after))).await;
    };
    r.json().await.map(Some).map_err(|e| format!("{what}: {e}"))
}

/// The polite-pool contact: the depositor email from the settings, if it looks like one.
fn mailto_param(mailto: Option<&str>) -> Option<&str> {
    mailto.map(str::trim).filter(|m| m.contains('@') && !m.contains(char::is_whitespace))
}

/// The record Crossref holds for a DOI (None if it has none), asked with the depositor email.
pub async fn record(client: &reqwest::Client, doi: &str, mailto: Option<&str>) -> Result<Option<Value>, String> {
    let mut params = vec![];
    if let Some(m) = mailto_param(mailto) {
        params.push(("mailto", m));
    }
    let url = format!("https://api.crossref.org/works/{}", doi.trim());
    Ok(api_get(client, &url, &params, "Crossref record").await?.map(|v| v["message"].clone()))
}

/// Where Crossref's record for a thesis differs from DSpace, which counts as right: every
/// author (given name and surname, in order), the title, the approval year, the landing
/// page, and the abstract if DSpace has one. Only what this app deposits is compared. Empty
/// when the record is up to date.
pub fn outdated(c: &Candidate, w: &Value) -> Vec<String> {
    let mut out = vec![];
    let norm = |s: &str| norm_words(s).join(" ");
    let theirs: Vec<(String, String)> = w["author"].as_array().map(|a| a.iter().map(|x| (s(&x["given"]), s(&x["family"]))).collect()).unwrap_or_default();
    let ours: Vec<(String, String)> = c.authors.iter().map(|a| { let (g, f) = split_name(a); (g.unwrap_or_default(), f) }).collect();
    if theirs.len() != ours.len() {
        out.push(format!("authors: {} at Crossref, {} in DSpace", theirs.len(), ours.len()));
    } else {
        for (k, ((tg, tf), (og, of))) in theirs.iter().zip(&ours).enumerate() {
            if norm(tf) != norm(of) || norm(tg) != norm(og) {
                out.push(format!("author {}: \"{}, {}\" at Crossref, \"{}, {}\" in DSpace", k + 1, tf, tg, of, og));
            }
        }
    }
    let title = s(&w["title"]);
    if norm(&title) != norm(&c.title) {
        out.push(format!("title: \"{}\" at Crossref", cut(&title, 80)));
    }
    let year = w["approved"]["date-parts"][0][0].as_i64().or_else(|| w["issued"]["date-parts"][0][0].as_i64()).map(|y| y.to_string());
    if year.is_some() && year != c.year {
        out.push(format!("year: {} at Crossref, {} in DSpace", year.unwrap_or_default(), c.year.clone().unwrap_or_default()));
    }
    let url = s(&w["resource"]["primary"]["URL"]);
    if !url.is_empty() && !c.uri.is_empty() && !same_page(&url, &c.uri) {
        out.push(format!("landing page: {url} at Crossref"));
    }
    if c.abstract_.is_some() && w["abstract"].is_null() {
        out.push("abstract: none at Crossref".into());
    }
    out
}

/// Search Crossref for the item; the best match, if any is close enough. `mailto` (the
/// depositor's email from the Crossref settings) puts the searches in Crossref's "polite"
/// pool, which has higher and steadier limits than anonymous use.
pub async fn lookup(client: &reqwest::Client, c: &Candidate, mailto: Option<&str>) -> Result<Option<Found>, String> {
    if c.title.trim().is_empty() {
        return Ok(None);
    }
    let mut q = c.title.clone();
    if let Some(a) = c.authors.first() {
        q.push(' ');
        q.push_str(&split_name(a).1);
    }
    let mut params = vec![("query.bibliographic", q.as_str()), ("rows", "5"),
                          ("select", "DOI,title,author,issued,container-title,type,publisher,ISSN,volume,issue,page")];
    if let Some(m) = mailto_param(mailto) {
        params.push(("mailto", m));
    }
    let v = api_get(client, "https://api.crossref.org/works", &params, "Crossref search").await?
        .ok_or_else(|| "Crossref search: HTTP 404".to_string())?;
    let mut best: Option<Found> = None;
    for w in v["message"]["items"].as_array().cloned().unwrap_or_default() {
        if let Some(f) = judge(c, &w) {
            let better = match &best {
                None => true,
                Some(b) => (f.verdict == "match" && b.verdict != "match") || (f.verdict == b.verdict && f.similarity > b.similarity),
            };
            if better {
                best = Some(f);
            }
        }
    }
    Ok(best)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn cfg() -> CrossrefPrefs {
        CrossrefPrefs { prefix: "10.99999".into(), stem: "dub".into(), user: "u".into(), password: "p".into(), depositor_name: "Dep".into(),
                        email: "dep@example.org".into(), institution: "Université du Burundi".into(), ..Default::default() }
    }

    fn item() -> Value {
        json!({"uuid": "u1", "handle": "123456789/1095", "metadata": {
            "dc.title": [{"value": "Proposition de la gestion du serveur D.H.C.P"}],
            "dc.contributor.author": [{"value": "Niyonizigiye, Pierre Claver"}, {"value": "Ndayihimbaze, Moïse"}],
            "dc.date.issued": [{"value": "2009"}],
            "dc.publisher": [{"value": "UB, Institut Technique Supérieur"}],
            "dc.description": [{"value": "Projet de fin d'Etudes présenté et soutenu publiquement"}],
            "dc.identifier.uri": [{"value": "https://repository.ub.edu.bi/handle/123456789/1095"}],
            "dc.language.iso": [{"value": "fr"}]}})
    }

    #[test]
    fn candidates() {
        let c = candidate(&item());
        assert_eq!(c.kind, Kind::Dissertation);
        assert_eq!(c.year.as_deref(), Some("2009"));
        assert!(missing(&c).is_empty(), "{:?}", missing(&c));
        assert_eq!(doi_for(&cfg(), &c.handle).as_deref(), Some("10.99999/dub.1095"));
        assert_eq!(kind_of(Some("Article"), "", ""), Kind::Article);
        assert_eq!(kind_of(None, "Rapport annuel", ""), Kind::Unknown);
        let mut i = item();
        i["metadata"]["dc.date.issued"] = json!([{"value": "2211"}]);
        i["metadata"]["dc.contributor.author"] = json!([]);
        assert_eq!(missing(&candidate(&i)), vec!["dc.contributor.author", "dc.date.issued"]);
        i["metadata"]["dc.identifier.doi"] = json!([{"value": "https://doi.org/10.1234/abc"}]);
        assert_eq!(candidate(&i).doi.as_deref(), Some("10.1234/abc"));
        assert!(!candidate(&item()).uncatalogued);
        let raw = json!({"uuid": "u2", "handle": "123456789/2492", "metadata": {
            "dc.title": [{"value": "896-09-GAS"}], "dc.description": [{"value": "File last modified: 2026-12-03T10:00:00+02:00"}]}});
        let r = candidate(&raw);
        assert!(r.uncatalogued);
        assert_eq!(r.kind, Kind::Unknown);
        assert_eq!(doi_in("Revue 12, p. 10.5"), None);
        assert_eq!(doi_in("doi:10.5555/x.y"), Some("10.5555/x.y".into()));
        assert_eq!(doi_in("ISSN 2310.1234 doi:10.1000/abc."), Some("10.1000/abc".into()));
        assert_eq!(doi_in("10.5 cm / 20"), None);
        // kinds: whole words; a guess is marked as one
        assert_eq!(kind_of(Some("Article de synthèse"), "", ""), Kind::Article);
        assert_eq!(kind_of(Some("Mémoire"), "", ""), Kind::Dissertation);
        assert_eq!(kind_of(None, "Mastering the campus", ""), Kind::Unknown);
        assert_eq!(kind_of(None, "Synthèse de travaux", ""), Kind::Unknown);
        assert_eq!(kind_of(None, "Master plan for the campus", ""), Kind::Dissertation);
        // English "these", and "master" in an abstract, are not theses
        assert_eq!(kind_of(None, "Computational models", "These results show a master regulator"), Kind::Unknown);
        assert_eq!(kind_of(None, "Etude du sol", "Thèse de doctorat en agronomie"), Kind::Dissertation);
        assert_eq!(kind_of(None, "THÈSE présentée", ""), Kind::Dissertation);
        let mut g = item();
        g["metadata"].as_object_mut().unwrap().remove("dc.type");
        assert!(candidate(&g).kind_guessed);
        g["metadata"]["dc.type"] = json!([{"value": "Thesis"}]);
        assert!(!candidate(&g).kind_guessed);
        // authors that are notes, not names
        assert!(author_ok("Niyonizigiye, Pierre Claver") && author_ok("Ndikumana"));
        assert!(!author_ok("Sous la direction de : Ir. Constaque HAKIZIMANA ; Ir. Yves N"));
        assert!(!author_ok("Sous la direction du Professeur Pie Ndayishimiye"));
        let mut a = item();
        a["metadata"]["dc.contributor.author"] = json!([{"value": "Nsabimana, Jean"}, {"value": "Sous la direction du : Professeur Pie Ndayishimiye"}]);
        assert!(missing(&candidate(&a)).iter().any(|m| m.contains("not a person's name")));
        // not public
        let mut np = item();
        np["discoverable"] = json!(false);
        assert_eq!(candidate(&np).not_public, Some("private"));
        np["withdrawn"] = json!(true);
        assert_eq!(candidate(&np).not_public, Some("withdrawn"));
        assert_eq!(candidate(&item()).not_public, None);
        // language: ISO 639-1 only
        let mut l = item();
        l["metadata"]["dc.language.iso"] = json!([{"value": "other"}]);
        assert_eq!(candidate(&l).language, None);
        l["metadata"]["dc.language.iso"] = json!([{"value": "fr_FR"}]);
        assert_eq!(candidate(&l).language.as_deref(), Some("fr"));
        // landing page: the handle URL first
        let mut u = item();
        u["metadata"]["dc.identifier.uri"] = json!([{"value": "https://example.org/other"}, {"value": "https://repository.ub.edu.bi/handle/123456789/1095"}]);
        assert_eq!(candidate(&u).uri, "https://repository.ub.edu.bi/handle/123456789/1095");
        assert!(same_page("http://Repository.ub.edu.bi/handle/1/2/", "https://repository.ub.edu.bi/handle/1/2"));
        assert!(!same_page("https://x.org/handle/9/2", "https://repository.ub.edu.bi/handle/1/2"));
        assert!(settings_missing(&cfg()).is_empty());
        let mut k = cfg();
        k.user = "me@example.org:ubrole".into();
        assert_eq!(login_id(&k), "me@example.org/ubrole");
        k.user = "ubrole".into();
        assert_eq!(login_id(&k), "ubrole");
        assert!(login_refused(&k, 401).contains("ubrole"));
        k.user = "me@example.org".into();
        assert!(login_refused(&k, 401).contains("needs its role"));
        assert!(!user_ok("me@example.org") && !user_ok("me@example.org/") && !user_ok("me@example.org /role"));
        assert!(user_ok("me@example.org/role") && user_ok("me@example.org:role") && user_ok("ubrole"));
        assert!(settings_missing(&k).iter().any(|m| m.starts_with("user")));
        assert!(has_prefix(&cfg(), "10.99999/UBGSM.1") && !has_prefix(&cfg(), "10.999999/x") && !has_prefix(&cfg(), "10.1234/x"));
        assert!(!has_prefix(&CrossrefPrefs { prefix: String::new(), ..cfg() }, "10.99999/x"));
        assert_eq!(strip_tags("<html><style>p { color: red }</style><p>Wrong <b>login</b></p><script>x()</script></html>"), "Wrong login");
        let mut i2 = item();
        i2["metadata"]["dc.date.issued"] = json!([{"value": "2019-06-30"}]);
        assert_eq!(candidate(&i2).month_day, Some(("06".into(), Some("30".into()))));
        assert_eq!(candidate(&item()).month_day, None);
        assert_eq!(settings_missing(&CrossrefPrefs::default()), vec!["prefix", "user", "password", "depositor_name", "email", "institution"]);
        assert!(settings_missing(&CrossrefPrefs { stem: "ub gsm".into(), ..cfg() }).iter().any(|m| m.starts_with("stem")));
    }

    /// where the item's own DOI is written, so that a registered DOI can take its place
    #[test]
    fn own_doi_value() {
        assert_eq!(candidate(&item()).doi_value, None);
        let mut i = item();
        // an idea written as the item's DOI (as on 123456789/494): its value is kept to be replaced
        i["metadata"]["dc.identifier.doi"] = json!([{"value": "https://doi.org/10.71105/apzs5r35"}]);
        let c = candidate(&i);
        assert_eq!(c.doi.as_deref(), Some("10.71105/apzs5r35"));
        assert_eq!(c.doi_value, Some(("dc.identifier.doi".into(), "https://doi.org/10.71105/apzs5r35".into())));
        // no DOI in the field at all (as on 123456789/528): replaced too
        i["metadata"]["dc.identifier.doi"] = json!([{"value": "10"}]);
        let c = candidate(&i);
        assert_eq!(c.doi, None);
        assert_eq!(c.doi_value, Some(("dc.identifier.doi".into(), "10".into())));
        // a DOI only in a citation (a version published elsewhere): not the item's own
        i["metadata"]["dc.identifier.doi"] = json!([]);
        i["metadata"]["dc.identifier.citation"] = json!([{"value": "Revue 4, 2021. https://doi.org/10.18162/fp.2021.565"}]);
        let c = candidate(&i);
        assert_eq!(c.doi.as_deref(), Some("10.18162/fp.2021.565"));
        assert_eq!(c.doi_value, None);
    }

    #[test]
    fn xml_is_well_formed_and_valid() {
        let c = candidate(&item());
        let mut c2 = c.clone();
        c2.authors = vec!["Ndikumana & Fils".into()];
        c2.abstract_ = Some("Résumé <court> \u{1} avec \"guillemets\"".into());
        c2.language = None;
        c2.month_day = Some(("06".into(), Some("30".into())));
        let x = batch_xml(&cfg(), &[(&c, "10.99999/dub.1095".into()), (&c2, "10.99999/dub.1096".into())], "dub-test-1", "20261205120000");
        assert!(x.contains("<given_name>Pierre Claver</given_name><surname>Niyonizigiye</surname>"));
        assert!(x.contains("<surname>Ndikumana &amp; Fils</surname>"));
        assert!(x.contains("<institution_department>UB, Institut Technique Supérieur</institution_department>"));
        assert!(!x.contains('\u{1}'));
        // to check against Crossref's schema: CROSSREF_XML_OUT=batch.xml cargo test, then validate the file
        if let Ok(out) = std::env::var("CROSSREF_XML_OUT") {
            std::fs::write(out, &x).unwrap();
        }
    }

    #[test]
    fn test_system_unless_live() {
        let c = cfg();
        assert!(!c.live, "the default is the test system");
        assert!(!CrossrefPrefs::default().live);
        assert_eq!(deposit_url(&c), "https://test.crossref.org/servlet/deposit");
        assert_eq!(result_url(&c), "https://test.crossref.org/servlet/submissionDownload");
        let live = CrossrefPrefs { live: true, ..cfg() };
        assert_eq!(deposit_url(&live), "https://doi.crossref.org/servlet/deposit");
        assert_eq!(result_url(&live), "https://doi.crossref.org/servlet/submissionDownload");
        // settings saved by an older version, or with the field missing, mean the test system
        let p: crate::prefs::Prefs = serde_json::from_str(r#"{"crossref": {"prefix": "10.1"}}"#).unwrap();
        assert!(!p.crossref.live);
        let p: crate::prefs::Prefs = serde_json::from_str("{}").unwrap();
        assert!(!p.crossref.live);
    }

    #[test]
    fn outdated_records() {
        let mut i = item();
        i["metadata"]["dc.description.abstract"] = json!([{"value": "Résumé"}]);
        let c = candidate(&i);
        let full = json!({"title": ["Proposition de la gestion du serveur D.H.C.P"],
            "author": [{"given": "Pierre Claver", "family": "Niyonizigiye"}, {"given": "Moïse", "family": "Ndayihimbaze"}],
            "approved": {"date-parts": [[2009]]}, "abstract": "<jats:p>Résumé</jats:p>",
            "resource": {"primary": {"URL": "https://repository.ub.edu.bi/handle/123456789/1095"}}});
        assert!(outdated(&c, &full).is_empty(), "{:?}", outdated(&c, &full));
        // only the first author went to Crossref, and no abstract
        let mut first_only = full.clone();
        first_only["author"] = json!([{"given": "Pierre Claver", "family": "Niyonizigiye"}]);
        first_only["abstract"] = serde_json::Value::Null;
        let why = outdated(&c, &first_only);
        assert_eq!(why, vec!["authors: 1 at Crossref, 2 in DSpace", "abstract: none at Crossref"]);
        let mut other = full.clone();
        other["author"][1]["family"] = json!("Ndayihimbaze-X");
        other["approved"] = json!({"date-parts": [[2010]]});
        let why = outdated(&c, &other);
        assert_eq!(why.len(), 2, "{why:?}");
        assert!(why[0].starts_with("author 2:") && why[1].starts_with("year: 2010"));
    }

    #[test]
    fn pace_from_crossref_limits() {
        assert_eq!(floor_from(Some(1), Some("1s")), Some(1250));
        assert_eq!(floor_from(Some(3), Some("1s")), Some(417));
        assert_eq!(floor_from(Some(50), Some("1s")), Some(100));
        assert_eq!(floor_from(None, Some("1s")), None);
        assert_eq!(floor_from(Some(0), Some("1s")), None);
        assert_eq!(floor_from(Some(3), None), None);
    }

    #[test]
    fn search_waits() {
        assert_eq!(search_wait(1, None), 5);
        assert_eq!(search_wait(2, None), 10);
        assert_eq!(search_wait(5, None), 80);
        assert_eq!(search_wait(6, None), 120);
        assert_eq!(search_wait(3, Some(30)), 30);
        assert_eq!(search_wait(1, Some(600)), 120);
    }

    #[test]
    fn results() {
        let done = r#"<?xml version="1.0"?><doi_batch_diagnostic status="completed" sp="x">
          <submission_id>1</submission_id><batch_id>b</batch_id>
          <record_diagnostic status="Success"><doi>10.99999/dub.1095</doi><msg>Successfully added</msg></record_diagnostic>
          <record_diagnostic status="Failure"><doi>10.99999/dub.1096</doi><msg>Bad thing</msg></record_diagnostic>
          <record_diagnostic status="Warning"><doi>10.99999/dub.1097</doi><msg>Added with conflict</msg></record_diagnostic>
          <batch_data><record_count>2</record_count></batch_data></doi_batch_diagnostic>"#;
        let r = parse_result(done).unwrap();
        assert_eq!(r.len(), 3);
        assert!(r[0].ok && !r[1].ok && r[2].ok); // Warning: registered, with a remark
        assert_eq!(r[1].msg, "Bad thing");
        assert_eq!(batch_message(&r), None);
        let whole = r#"<doi_batch_diagnostic status="completed"><record_diagnostic status="Failure"><msg>Error: cvc-pattern-valid language "ot"</msg></record_diagnostic></doi_batch_diagnostic>"#;
        let w = parse_result(whole).unwrap();
        assert_eq!(batch_message(&w).as_deref(), Some("Error: cvc-pattern-valid language \"ot\""));
        assert_eq!(parse_result(r#"<doi_batch_diagnostic status="queued"></doi_batch_diagnostic>"#), None);
        assert_eq!(parse_result("<html>unknown</html>"), None);
    }

    #[test]
    fn judging() {
        let c = candidate(&item());
        let w = json!({"DOI": "10.1/x", "title": ["Proposition de la gestion du serveur D.H.C.P : cas du campus Mutanga"],
                       "issued": {"date-parts": [[2009]]}, "author": [{"family": "Niyonizigiye", "given": "P."}], "type": "dissertation"});
        let f = judge(&c, &w).unwrap();
        assert_eq!(f.verdict, "possible"); // a longer title: worth a look, not certain
        let w2 = json!({"DOI": "10.1/y", "title": ["Proposition de la gestion du serveur D.H.C.P"], "issued": {"date-parts": [[2010]]},
                        "author": [{"family": "Niyonizigiye"}]});
        assert_eq!(judge(&c, &w2).unwrap().verdict, "match");
        let w3 = json!({"DOI": "10.1/z", "title": ["Something else entirely"]});
        assert!(judge(&c, &w3).is_none());
        assert!(similarity("Économie du Burundi", "economie du burundi") > 0.99);
    }

    /// Asks doi.org: `cargo test -- --ignored doi_target`
    #[tokio::test]
    #[ignore]
    async fn doi_target_live() {
        let c = client();
        let url = doi_target(&c, "10.1000/1").await.unwrap().unwrap();
        assert!(url.starts_with("http"), "{url}");
        assert_eq!(doi_target(&c, "10.53832/ubtest.1095").await.unwrap(), None); // test system only
    }
}
