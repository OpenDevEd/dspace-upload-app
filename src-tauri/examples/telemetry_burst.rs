//! Send a burst of events at once through the app's telemetry, as Register does after a batch:
//! `cargo run --example telemetry_burst -- N` (default 25); all N should arrive in PostHog.
use dspace_upload_app_lib::telemetry::send;
use serde_json::json;

fn main() {
    let n: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(25);
    let run = chrono::Utc::now().format("%H%M%S").to_string();
    for i in 0..n {
        send("telemetry_burst_test", "telemetry-burst", json!({"run": run, "i": i, "test": true}));
    }
    println!("sent {n} as run {run}");
    std::thread::sleep(std::time::Duration::from_secs(20));
}
