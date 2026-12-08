//! Usage telemetry to PostHog, only after the person has agreed (opt-in) and while
//! "Enable telemetry" is ticked, and only if the app was built with a token (see build.rs).
//! Events: app_started, login, one per file, run_finished, the DOI events, and
//! telemetry_off when the box is unticked. They carry personal data (email, file names,
//! titles, folder paths, error messages); never the password or the files' contents.
//!
//! Sending never delays the app: each event is sent at once, in the background, with a
//! 5-second timeout. Only an event that could not be sent (no network, a timeout, HTTP 408,
//! 429 or a server error) is kept, in memory only (nothing is written to disk), in a queue of
//! at most [`KEEP`]; the queue is tried again every minute and whenever an event gets through.
//! When the queue is full the oldest is dropped, and the next event that is sent says so
//! (`skipped_some_messages`, `skipped_messages`). Each event carries the time it happened and
//! the time it was sent, so PostHog can file a late one, or one from a computer whose clock is
//! wrong, at the right time. See TELEMETRY.md.

use serde_json::{json, Value};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

/// Events kept, in memory, after they could not be sent; older ones are dropped.
pub const KEEP: usize = 10;
/// Wait before trying the queue again after a failure.
const RETRY_SECS: u64 = 60;

/// events that could not be sent, oldest first (in memory only)
static QUEUE: Mutex<VecDeque<Value>> = Mutex::new(VecDeque::new());
/// how many failed events were dropped since an event last got through
static SKIPPED: AtomicU64 = AtomicU64::new(0);
/// one flush of the queue at a time, and at most one retry loop waiting
static FLUSHING: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
static RETRY: AtomicBool = AtomicBool::new(false);
static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();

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
    let b = body(event, install, props);
    tauri::async_runtime::spawn(async move {
        if deliver(&b).await {
            // the line works: try what is waiting
            flush_soon();
        } else {
            keep(b);
            flush_soon();
        }
    });
}

/// Telemetry was switched off: forget what is waiting (it was not sent, and the person has
/// now said no), so that only the telemetry_off event that follows can still go out.
pub fn forget_queue() {
    if let Ok(mut q) = QUEUE.lock() {
        q.clear();
    }
    SKIPPED.store(0, Ordering::SeqCst);
}

/// Keep an event that could not be sent; beyond KEEP the oldest is dropped (and counted).
fn keep(b: Value) {
    if let Ok(mut q) = QUEUE.lock() {
        push(&mut q, b);
    }
}

fn push(q: &mut VecDeque<Value>, b: Value) {
    q.push_back(b);
    while q.len() > KEEP {
        q.pop_front();
        SKIPPED.fetch_add(1, Ordering::SeqCst);
    }
}

/// Try the queue now; if something is still waiting afterwards, again every minute until
/// it is empty (one such loop at a time).
fn flush_soon() {
    tauri::async_runtime::spawn(async {
        if flush().await || RETRY.swap(true, Ordering::SeqCst) {
            return;
        }
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(RETRY_SECS)).await;
            if flush().await {
                break;
            }
        }
        RETRY.store(false, Ordering::SeqCst);
    });
}

/// Send the waiting events, oldest first, until one fails. True when nothing is left to
/// retry (or another flush is already at it), false when an event could not be sent.
async fn flush() -> bool {
    let Ok(_one) = FLUSHING.try_lock() else { return true };
    loop {
        let Some(b) = QUEUE.lock().ok().and_then(|mut q| q.pop_front()) else { return true };
        if !deliver(&b).await {
            // back at the front, where it was (unless the queue was emptied meanwhile)
            if let Ok(mut q) = QUEUE.lock() {
                q.push_front(b);
                while q.len() > KEEP {
                    q.pop_front();
                    SKIPPED.fetch_add(1, Ordering::SeqCst);
                }
            }
            return false;
        }
    }
}

/// Send one event. True when it is done with: sent, or refused in a way that sending again
/// cannot change (such as 400); false when it should be tried again later.
async fn deliver(b: &Value) -> bool {
    let skipped = SKIPPED.load(Ordering::SeqCst);
    let mut b = b.clone();
    if skipped > 0 {
        b["properties"]["skipped_some_messages"] = true.into();
        b["properties"]["skipped_messages"] = skipped.into();
    }
    match post(&b).await {
        Ok(st) if keep_trying(st).is_none() => {
            if skipped > 0 {
                // reported: count afresh from here
                let _ = SKIPPED.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| Some(n.saturating_sub(skipped)));
            }
            true
        }
        _ => false,
    }
}

/// After an HTTP answer: None if the event is done with (sent, or refused in a way that
/// sending again cannot change, such as 400), else Some(status) to try again later
/// (408, 429 and server errors).
fn keep_trying(status: u16) -> Option<u16> {
    (status == 408 || status == 429 || status >= 500).then_some(status)
}

async fn post(b: &Value) -> Result<u16, String> {
    let client = CLIENT.get_or_init(|| {
        reqwest::Client::builder().timeout(std::time::Duration::from_secs(5)).build().unwrap_or_default()
    });
    // sent_at: when it was sent, beside timestamp (when it happened), so that PostHog can
    // correct for a computer whose clock is wrong
    let mut b = b.clone();
    b["sent_at"] = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true).into();
    let r = client.post(format!("{HOST}/i/v0/e/")).json(&b).send().await.map_err(|e| e.to_string())?;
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
    use super::{error_class, forget_queue, keep_trying, push, KEEP, SKIPPED};
    use std::sync::atomic::Ordering;
    use serde_json::json;
    use std::collections::VecDeque;

    #[test]
    fn queue_keeps_the_newest_and_counts_the_dropped() {
        let before = SKIPPED.load(Ordering::SeqCst);
        let mut q = VecDeque::new();
        for i in 0..15u64 {
            push(&mut q, json!({"n": i}));
        }
        assert_eq!(q.len(), KEEP);
        assert_eq!(q.front().map(|b| b["n"].as_u64()), Some(Some(5)));
        assert_eq!(q.back().map(|b| b["n"].as_u64()), Some(Some(14)));
        assert_eq!(SKIPPED.load(Ordering::SeqCst) - before, 5);
        forget_queue();
        assert_eq!(SKIPPED.load(Ordering::SeqCst), 0);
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
