//! Telemetry settings (PostHog project token and host) are built into the app from the
//! environment variables POSTHOG_TOKEN and POSTHOG_HOST if set (CI), otherwise from the
//! gitignored ../local/telemetry-webhook.conf (lines `token=…` and `url=…`). Without
//! them the app is built without telemetry and sends nothing.
use std::path::PathBuf;

fn main() {
    let conf = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap()).join("../local/telemetry-webhook.conf");
    println!("cargo:rerun-if-changed={}", conf.display());
    println!("cargo:rerun-if-env-changed=POSTHOG_TOKEN");
    println!("cargo:rerun-if-env-changed=POSTHOG_HOST");
    let file = std::fs::read_to_string(&conf).unwrap_or_default();
    let from_file = |key: &str| {
        file.lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == key)
            .map(|(_, v)| v.trim().to_string())
    };
    let token = std::env::var("POSTHOG_TOKEN").ok().filter(|s| !s.is_empty()).or_else(|| from_file("token")).unwrap_or_default();
    let host = std::env::var("POSTHOG_HOST").ok().filter(|s| !s.is_empty()).or_else(|| from_file("url")).unwrap_or_default();
    println!("cargo:rustc-env=TELEMETRY_TOKEN={token}");
    println!("cargo:rustc-env=TELEMETRY_HOST={}", host.trim_end_matches('/'));
    tauri_build::build()
}
