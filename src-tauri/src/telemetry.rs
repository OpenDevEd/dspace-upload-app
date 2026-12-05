//! Usage telemetry to PostHog, only after the person has agreed (opt-in) and while
//! "Enable telemetry" is ticked, and only if the app was built with a token (see build.rs).
//! Events: app_started, login, one per file, run_finished. They carry personal data
//! (email, file names, titles, folder paths, error messages); never the password or the
//! files' contents. Fire-and-forget: a 5-second timeout, failures ignored, nothing
//! queued. See TELEMETRY.md for the full list of properties.

use serde_json::{json, Value};

const TOKEN: &str = env!("TELEMETRY_TOKEN");
const HOST: &str = env!("TELEMETRY_HOST");

pub fn available() -> bool {
    !TOKEN.is_empty() && HOST.starts_with("https://")
}

/// Send one event in the background. `install` is the random installation id.
pub fn send(event: &str, install: &str, props: Value) {
    if !available() || install.is_empty() {
        return;
    }
    let (event, install) = (event.to_string(), install.to_string());
    tauri::async_runtime::spawn(async move {
        let _ = send_now(&event, &install, props).await;
    });
}

/// Send one event and wait for PostHog's answer (HTTP status), for tests.
pub async fn send_now(event: &str, install: &str, mut props: Value) -> Result<u16, String> {
    if !available() {
        return Err("built without telemetry token".into());
    }
    if let Value::Object(m) = &mut props {
        m.insert("app".into(), env!("CARGO_PKG_VERSION").into());
        m.insert("os".into(), std::env::consts::OS.into());
        // anonymous events: no person profile, no location lookup from the IP address
        m.insert("$process_person_profile".into(), false.into());
        m.insert("$geoip_disable".into(), true.into());
    }
    let body = json!({"api_key": TOKEN, "event": event, "distinct_id": install, "properties": props});
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).build().map_err(|e| e.to_string())?;
    let r = client.post(format!("{HOST}/i/v0/e/")).json(&body).send().await.map_err(|e| e.to_string())?;
    Ok(r.status().as_u16())
}

/// The class of an upload error, without its text: "HTTP 413", "network", "timeout", "form", "other".
pub fn error_class(e: &str) -> String {
    if let Some(i) = e.find("HTTP ") {
        let code: String = e[i + 5..].chars().take_while(|c| c.is_ascii_digit()).collect();
        if code.len() == 3 {
            return format!("HTTP {code}");
        }
    }
    let l = e.to_lowercase();
    if l.contains("timed out") || l.contains("timeout") {
        "timeout".into()
    } else if l.starts_with("network") || l.starts_with("connect") {
        "network".into()
    } else if l.contains("form needs more") {
        "form".into()
    } else {
        "other".into()
    }
}

#[cfg(test)]
mod tests {
    use super::error_class;

    #[test]
    fn classes() {
        assert_eq!(error_class("upload file: HTTP 413 Request Entity Too Large"), "HTTP 413");
        assert_eq!(error_class("network: /core/x: error sending request"), "network");
        assert_eq!(error_class("operation timed out"), "timeout");
        assert_eq!(error_class("the collection's form needs more: x"), "form");
        assert_eq!(error_class("no item uuid"), "other");
    }
}
