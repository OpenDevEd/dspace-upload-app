//! What Crossref's TEST system answers for a wrong password, an "email" login without a
//! role, and an unknown batch id, through the app's `deposit` and `result`:
//!   CROSSREF_JSON=… cargo run --example crossref_login_probe
use dspace_upload_app_lib::{crossref, prefs::CrossrefPrefs};

#[tokio::main]
async fn main() {
    let path = std::env::var("CROSSREF_JSON").expect("set CROSSREF_JSON");
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let s = |k: &str| j[k].as_str().unwrap_or_default().to_string();
    let good = CrossrefPrefs { live: false, prefix: s("doi_prefix"), stem: "ubtest".into(), user: s("depositor_name"), password: s("password"),
                               depositor_name: "probe".into(), email: s("email_address"), institution: "x".into() };
    let email_only = CrossrefPrefs { user: s("email_address"), ..good.clone() };
    let bad_pw = CrossrefPrefs { password: "wrong-password".into(), ..good.clone() };
    let c = crossref::client();
    let xml = crossref::batch_xml(&good, &[], "probe-empty", "1");
    for (name, cfg) in [("wrong password", &bad_pw), ("email without role", &email_only)] {
        println!("{name}: deposit -> {:?}", crossref::deposit(&c, cfg, "probe-empty", xml.clone()).await);
        println!("{name}: result  -> {:?}", crossref::result(&c, cfg, "probe-nonexistent").await.map(|r| r.map(|(v, _)| v)));
    }
    println!("good login, unknown batch: result -> {:?}", crossref::result(&c, &good, "probe-nonexistent").await.map(|r| r.map(|(v, raw)| (v, raw.chars().take(200).collect::<String>()))));
}
