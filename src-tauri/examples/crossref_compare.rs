//! Read-only: compare the Crossref records of items with a DOI under a prefix against a public
//! DSpace repository, as "Check existing records" does:
//! `cargo run --example crossref_compare -- https://repository.ub.edu.bi/server 10.71105 [N] [MAILTO|-] [multi]`
//! (`multi`: only items with more than one author in DSpace)
use dspace_upload_app_lib::crossref;

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = a.get(1).cloned().unwrap_or("https://repository.ub.edu.bi/server".into());
    let prefix = a.get(2).cloned().unwrap_or("10.71105".into());
    let max: usize = a.get(3).and_then(|n| n.parse().ok()).unwrap_or(30);
    let mailto = a.get(4).cloned().filter(|m| m != "-");
    let multi = a.get(5).is_some_and(|m| m == "multi");
    let client = crossref::client();
    let (mut page, mut seen, mut differ) = (0, 0, 0);
    'outer: loop {
        let url = format!("{base}/api/discover/search/objects?dsoType=ITEM&size=100&page={page}&query=dc.identifier.doi:*{}*", prefix.replace("10.", ""));
        let d: serde_json::Value = client.get(&url).send().await.unwrap().json().await.unwrap();
        let objs = d["_embedded"]["searchResult"]["_embedded"]["objects"].as_array().cloned().unwrap_or_default();
        if objs.is_empty() { break; }
        for o in objs {
            let c = crossref::candidate(&o["_embedded"]["indexableObject"]);
            let Some(doi) = c.doi.clone() else { continue };
            if multi && c.authors.len() < 2 { continue; }
            match crossref::record(&client, &doi, mailto.as_deref()).await {
                Ok(Some(w)) => {
                    let why = crossref::outdated(&c, &w);
                    if !why.is_empty() { differ += 1; }
                    println!("{:<18} {:<24} {} authors in DSpace | {}", c.handle, doi, c.authors.len(),
                             if why.is_empty() { "matches".to_string() } else { why.join("; ") });
                }
                Ok(None) => println!("{:<18} {:<24} no Crossref record", c.handle, doi),
                Err(e) => println!("{:<18} {:<24} error: {e}", c.handle, doi),
            }
            seen += 1;
            if seen >= max { break 'outer; }
        }
        page += 1;
    }
    println!("{seen} compared, {differ} out of date");
}
