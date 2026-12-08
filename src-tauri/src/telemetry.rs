//! Usage telemetry to PostHog, only after the person has agreed (opt-in) and while
//! "Enable telemetry" is ticked, and only if the app was built with a token (see build.rs).
//! Events: app_started, login, one per file, run_finished, the DOI events, and
//! telemetry_off when the box is unticked. They carry personal data (email, file names,
//! titles, folder paths, error messages); never the password or the files' contents.
//!
//! Sending never delays the app: each event joins a queue of at most [`KEEP`] events, kept
//! in a file in the app's data folder, and is sent in the background with a 5-second
//! timeout. An event that could not be sent (no network, a timeout, a server error) stays
//! queued and is tried again with the next event, every minute while any are waiting, and
//! at the next start; when an 11th arrives, the oldest is dropped. Each event carries the
//! time it happened, so a late one is filed under the right time. See TELEMETRY.md.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// Events kept while they cannot be sent; older ones are dropped.
pub const KEEP: usize = 10;
/// Wait before trying the queue again after a failure.
const RETRY_SECS: u64 = 60;

/// (sequence number, request body), oldest first
static QUEUE: Mutex<VecDeque<(u64, Value)>> = Mutex::new(VecDeque::new());
static SEQ: AtomicU64 = AtomicU64::new(0);
static FILE: OnceLock<PathBuf> = OnceLock::new();
/// one flush at a time, and at most one retry waiting
static FLUSHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static RETRY: AtomicBool = AtomicBool::new(false);

const TOKEN: &str = env!("TELEMETRY_TOKEN");
const HOST: &str = env!("TELEMETRY_HOST");

pub fn available() -> bool {
    !TOKEN.is_empty() && HOST.starts_with("https://")
}

/// Where the queue is kept (the app's data folder): events left from the last session are
/// loaded, and sent. They were collected while telemetry was on, so they go out even if it
/// is off now; that is how a final telemetry_off still arrives after the app was closed offline.
pub fn init(file: PathBuf) {
    if let Ok(text) = std::fs::read_to_string(&file)
        && let Ok(Value::Array(saved)) = serde_json::from_str::<Value>(&text)
        && let Ok(mut q) = QUEUE.lock()
    {
        for b in saved.into_iter().rev().take(KEEP).collect::<Vec<_>>().into_iter().rev() {
            q.push_back((SEQ.fetch_add(1, Ordering::SeqCst), b));
        }
    }
    let _ = FILE.set(file);
    if QUEUE.lock().map(|q| !q.is_empty()).unwrap_or(false) {
        kick();
    }
}

/// Queue one event and send the queue in the background. `install` is the random installation id.
pub fn send(event: &str, install: &str, props: Value) {
    if !available() || install.is_empty() {
        return;
    }
    let b = body(event, install, props);
    if let Ok(mut q) = QUEUE.lock() {
        push(&mut q, SEQ.fetch_add(1, Ordering::SeqCst), b);
        save(&q);
    }
    kick();
}

/// Add to the queue, dropping the oldest beyond [`KEEP`].
fn push(q: &mut VecDeque<(u64, Value)>, seq: u64, b: Value) {
    q.push_back((seq, b));
    while q.len() > KEEP {
        q.pop_front();
    }
}

fn save(q: &VecDeque<(u64, Value)>) {
    if let Some(f) = FILE.get() {
        let all: Vec<&Value> = q.iter().map(|(_, b)| b).collect();
        if let Ok(text) = serde_json::to_string(&all) {
            let tmp = f.with_extension("tmp");
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(&tmp, f);
            }
        }
    }
}

/// Send the queue in the background; if an event could not be sent, try again every
/// minute until the queue is empty (one such loop at a time).
fn kick() {
    tauri::async_runtime::spawn(async {
        if !flush().await && !RETRY.swap(true, Ordering::SeqCst) {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(RETRY_SECS)).await;
                if flush().await {
                    break;
                }
            }
            RETRY.store(false, Ordering::SeqCst);
        }
    });
}

/// Send the queued events, oldest first, until one fails. True when nothing is left to
/// retry (or another flush is already at it), false when an event could not be sent.
async fn flush() -> bool {
    let Ok(_one) = FLUSHING.try_lock() else { return true };
    loop {
        let Some((seq, b)) = QUEUE.lock().ok().and_then(|q| q.front().cloned()) else { return true };
        let done = match post(&b).await {
            Ok(st) => keep_trying(st).is_none(),
            Err(_) => false,
        };
        if !done {
            return false;
        }
        // sent (or refused for good): off the queue, unless a newer event pushed it out meanwhile
        if let Ok(mut q) = QUEUE.lock() {
            if q.front().is_some_and(|(s, _)| *s == seq) {
                q.pop_front();
            }
            save(&q);
        }
    }
}

/// After an HTTP answer: None if the event is done with (sent, or refused in a way that
/// sending again cannot change, such as 400), else Some(status) to try again later
/// (408, 429 and server errors).
fn keep_trying(status: u16) -> Option<u16> {
    (status == 408 || status == 429 || status >= 500).then_some(status)
}

async fn post(b: &Value) -> Result<u16, String> {
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).build().map_err(|e| e.to_string())?;
    let r = client.post(format!("{HOST}/i/v0/e/")).json(b).send().await.map_err(|e| e.to_string())?;
    Ok(r.status().as_u16())
}

/// Send one event at once (not queued) and wait for PostHog's answer (HTTP status), for tests.
pub async fn send_now(event: &str, install: &str, props: Value) -> Result<u16, String> {
    if !available() {
        return Err("built without telemetry token".into());
    }
    post(&body(event, install, props)).await
}

/// The request body for one event, stamped with the time it happened.
fn body(event: &str, install: &str, mut props: Value) -> Value {
    if let Value::Object(m) = &mut props {
        m.insert("app".into(), env!("CARGO_PKG_VERSION").into());
        m.insert("os".into(), std::env::consts::OS.into());
        // anonymous events: no person profile, no location lookup from the IP address
        m.insert("$process_person_profile".into(), false.into());
        m.insert("$geoip_disable".into(), true.into());
    }
    let at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
    json!({"api_key": TOKEN, "event": event, "distinct_id": install, "properties": props, "timestamp": at})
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
    use super::{error_class, keep_trying, push, KEEP};
    use serde_json::json;
    use std::collections::VecDeque;

    #[test]
    fn queue_keeps_the_newest() {
        let mut q = VecDeque::new();
        for i in 0..15u64 {
            push(&mut q, i, json!({"n": i}));
        }
        assert_eq!(q.len(), KEEP);
        assert_eq!(q.front().map(|(s, _)| *s), Some(5));
        assert_eq!(q.back().map(|(s, _)| *s), Some(14));
    }

    #[test]
    fn what_is_tried_again() {
        assert_eq!(keep_trying(200), None);
        assert_eq!(keep_trying(400), None); // refused for good: sending again would not help
        assert_eq!(keep_trying(429), Some(429));
        assert_eq!(keep_trying(503), Some(503));
    }

    #[test]
    fn classes() {
        assert_eq!(error_class("upload file: HTTP 413 Request Entity Too Large"), "HTTP 413");
        assert_eq!(error_class("network: /core/x: error sending request"), "network");
        assert_eq!(error_class("operation timed out"), "timeout");
        assert_eq!(error_class("the collection's form needs more: x"), "form");
        assert_eq!(error_class("no item uuid"), "other");
    }
}
