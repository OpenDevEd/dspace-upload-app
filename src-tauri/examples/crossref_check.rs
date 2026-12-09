//! Read-only: look up items of a public DSpace repository in Crossref, as the app's Check does,
//! without logging in: `cargo run --example crossref_check -- https://repository.ub.edu.bi/server articles 40`
use dspace_upload_app_lib::crossref;

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = a.get(1).cloned().unwrap_or("https://repository.ub.edu.bi/server".into());
    let kinds = a.get(2).cloned().unwrap_or("all".into());
    let max: usize = a.get(3).and_then(|n| n.parse().ok()).unwrap_or(20);
    let client = crossref::client();
    let (mut page, mut seen) = (0, 0);
    let mut counts = std::collections::BTreeMap::<String, usize>::new();
    'outer: loop {
        let url = format!("{base}/api/discover/search/objects?dsoType=ITEM&size=100&page={page}");
        let d: serde_json::Value = client.get(&url).send().await.unwrap().json().await.unwrap();
        let objs = d["_embedded"]["searchResult"]["_embedded"]["objects"].as_array().cloned().unwrap_or_default();
        if objs.is_empty() { break; }
        for o in objs {
            let c = crossref::candidate(&o["_embedded"]["indexableObject"]);
            let want = match kinds.as_str() { "articles" => c.kind == crossref::Kind::Article, "theses" => c.kind == crossref::Kind::Dissertation, _ => true };
            if !want || c.doi.is_some() { continue; }
            let r = crossref::lookup(&client, &c, None).await;
            let (v, line) = match &r {
                Ok(Some(f)) => (f.verdict.clone(), format!("{} {:.2} {} | {} | {} {}", f.doi, f.similarity, f.ctype, f.title.chars().take(60).collect::<String>(), f.container.chars().take(40).collect::<String>(), f.year)),
                Ok(None) => ("none".into(), format!("missing: {:?}", crossref::missing(&c))),
                Err(e) => ("error".into(), e.clone()),
            };
            *counts.entry(v.clone()).or_default() += 1;
            println!("{:8} {:<16} {:?} {} :: {}", v, c.handle, c.kind, c.title.chars().take(50).collect::<String>(), line);
            seen += 1;
            if seen >= max { break 'outer; }
        }
        page += 1;
    }
    println!("{counts:?}");
}
