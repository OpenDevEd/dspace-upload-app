# Android: notes

Status: explored on 6 December 2026, not started. An Android version is worth doing for the Crossref DOI tab only; the uploader would be left out.

## What carries over

- Tauri 2 builds Android apps from the same code (`tauri android init`, `tauri android build`). The Android SDK is installed on bxps (`~/Android/Sdk`), and igsr1 already builds Android apps (the `deploy-to-phone` skill).
- The Login and Crossref DOI tabs use only network calls (DSpace REST API, Crossref, doi.org), settings in the app's own folders and a CSV report. All of this is plain Rust (`reqwest` with rustls, `serde`) and runs on Android.
- Telemetry (PostHog) works unchanged.

## What does not

- **Uploading a folder.** `tauri-plugin-dialog` 2.8 has no folder picker on mobile: `open({ directory: true })` returns `FolderPickerNotImplemented` (`src/commands.rs`, `#[cfg(mobile)]`). Android also gives apps `content://` addresses (the Storage Access Framework), not file paths, so walking a folder, reading the PDFs and writing `.dspace-upload-ledger.jsonl` into the folder would all need Android-specific code (a small Kotlin plugin). Several days of work and testing; left out.
- **Self-updating.** `tauri-plugin-updater` lists Android support as "none". Updates would come from the Play Store or from APKs on the GitHub release page, installed by hand.
- **Save report (CSV).** The save dialog works differently on Android (it returns a `content://` address); the report would be shared through Android's share sheet or saved to Downloads instead.

## Plan for a Crossref-only Android version

1. `npx tauri android init`; set the Android identifier and icons.
2. Behind `#[cfg(mobile)]` / a front-end flag: hide the Upload tab, do not register the updater and process plugins, and replace Save report with a share action.
3. Layout for a phone: the window is designed for 820 px; the tabs, Crossref settings and the results list need a narrow layout (CSS only).
4. Signing: an Android keystore, kept outside the repository like the updater key (repository secrets for CI).
5. CI: a GitHub Actions job (Java, Android SDK and NDK, the Rust Android targets) that builds a signed APK and attaches it to each release.
6. Distribution: APK on the release page first (installing it means allowing apps from unknown sources); Play Store later if wanted (developer account, review, privacy policy, target SDK rules).

Estimate: a working APK in one to two days; a phone-friendly layout and CI in another two to three.
