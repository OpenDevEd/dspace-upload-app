//! Exercise Register end to end against Crossref's TEST system (test.crossref.org), with the
//! same functions the app uses: pick theses without a DOI from a public DSpace repository,
//! build the batch XML, deposit it, and poll for Crossref's result. Never the live system,
//! and DSpace is not changed (no login).
//!
//!   CROSSREF_JSON=~/.config/zotero-cli/crossref-user.json \
//!   cargo run --example crossref_test_register -- https://repository.ub.edu.bi/server 2 ubtest
//!
//! CROSSREF_JSON holds depositor_name ("email:role" or a role), email_address, password and
//! doi_prefix. The batch XML and Crossref's result are written to ../tmp/crossref-test/.
use dspace_upload_app_lib::{crossref, prefs::CrossrefPrefs};

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let base = a.get(1).cloned().unwrap_or("https://repository.ub.edu.bi/server".into());
    let n: usize = a.get(2).and_then(|n| n.parse().ok()).unwrap_or(1);
    let stem = a.get(3).cloned().unwrap_or("ubtest".into());
    let path = std::env::var("CROSSREF_JSON").expect("set CROSSREF_JSON");
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(&path).expect("read CROSSREF_JSON")).expect("json");
    let s = |k: &str| j[k].as_str().unwrap_or_default().to_string();
    let cfg = CrossrefPrefs {
        live: false, // never the live system from here
        prefix: s("doi_prefix"),
        stem,
        user: s("depositor_name"),
        password: s("password"),
        depositor_name: "DSpace Upload test".into(),
        email: s("email_address"),
        institution: "Université du Burundi".into(),
    };
    assert!(!cfg.live);
    println!("host {}  login {}  prefix {}  missing settings {:?}", crossref::host(cfg.live), crossref::login_id(&cfg), cfg.prefix, crossref::settings_missing(&cfg));

    // 1. choose theses as Register does: no DOI, complete metadata, unknown to Crossref
    let client = crossref::client();
    let mut chosen: Vec<(crossref::Candidate, String)> = vec![];
    let mut page = 0;
    'outer: loop {
        let url = format!("{base}/api/discover/search/objects?dsoType=ITEM&size=100&page={page}");
        let d: serde_json::Value = client.get(&url).send().await.unwrap().json().await.unwrap();
        let objs = d["_embedded"]["searchResult"]["_embedded"]["objects"].as_array().cloned().unwrap_or_default();
        if objs.is_empty() {
            break;
        }
        for o in objs {
            let c = crossref::candidate(&o["_embedded"]["indexableObject"]);
            if c.kind != crossref::Kind::Dissertation || c.doi.is_some() || c.uncatalogued || !crossref::missing(&c).is_empty() {
                continue;
            }
            if let Ok(None) = crossref::lookup(&client, &c, None).await {
                let doi = crossref::doi_for(&cfg, &c.handle).unwrap();
                println!("chosen {} -> {doi}  {}", c.handle, c.title.chars().take(60).collect::<String>());
                chosen.push((c, doi));
                if chosen.len() >= n {
                    break 'outer;
                }
            }
        }
        page += 1;
    }

    // 2. deposit and poll, as doi_register does
    let out = std::path::Path::new("../tmp/crossref-test");
    std::fs::create_dir_all(out).unwrap();
    let stamp = chrono::Local::now().format("%Y%m%d%H%M%S").to_string();
    let batch_id = format!("test-{}-{stamp}-1", cfg.stem);
    let pairs: Vec<(&crossref::Candidate, String)> = chosen.iter().map(|(c, d)| (c, d.clone())).collect();
    let xml = crossref::batch_xml(&cfg, &pairs, &batch_id, &chrono::Local::now().format("%Y%m%d%H%M%S%3f").to_string());
    std::fs::write(out.join(format!("{batch_id}.xml")), &xml).unwrap();
    println!("deposit {batch_id} ({} records)", pairs.len());
    if let Err(e) = crossref::deposit(&client, &cfg, &batch_id, xml).await {
        println!("DEPOSIT FAILED: {e}");
        std::process::exit(1);
    }
    println!("deposit accepted; polling every 15 s");
    for i in 0..60 {
        tokio::time::sleep(std::time::Duration::from_secs(15)).await;
        match crossref::result(&client, &cfg, &batch_id).await {
            Ok(Some((r, raw))) => {
                std::fs::write(out.join(format!("{batch_id}.result.xml")), raw).unwrap();
                for x in r {
                    println!("{} {} {}", if x.ok { "OK  " } else { "FAIL" }, x.doi, x.msg);
                }
                return;
            }
            Ok(None) => println!("  [{i}] not finished yet"),
            Err(e) => println!("  [{i}] result error: {e}"),
        }
    }
    println!("gave up waiting");
}
