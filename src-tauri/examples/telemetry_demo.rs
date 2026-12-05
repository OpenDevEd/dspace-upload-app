//! Send one of each telemetry event, marked as a test, and print PostHog's answer:
//! `cargo run --example telemetry_demo`
use dspace_upload_app_lib::telemetry::send_now;
use serde_json::json;

#[tokio::main]
async fn main() {
    let install = "telemetry-demo";
    let events = [
        ("app_started", json!({"lang": "en", "test": true})),
        ("login", json!({"lang": "en", "test": true, "server": "https://demo.dspace.org/server", "email": "dspacedemo+admin@gmail.com", "ok": true, "collections": 596})),
        ("file", json!({"lang": "en", "test": true, "file": "Test mémoire FSEA.pdf", "title": "Test mémoire FSEA", "status": "submitted",
                        "handle": "10673/3188", "embedded": {"subject": "2014-2015", "keywords": "Faculté des Sciences de l'Éducation", "year": "2015"}})),
        ("run_finished", json!({"lang": "en", "test": true, "files": 1, "submitted": 1, "errors": 0, "route": "direct", "pdfs_with_year": 1})),
    ];
    for (event, props) in events {
        println!("{event}: {:?}", send_now(event, install, props).await);
    }
}
