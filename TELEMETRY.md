# Telemetry

The app sends usage events to a PostHog project (EU host) while **Enable telemetry**, at the bottom of the window, is ticked. It is ticked by default and the setting is remembered (`localStorage` key `telemetry`, `on`/`off`). A line under the box says what is sent, in the chosen language.

## Events

| Event | When | Properties |
|---|---|---|
| `app_started` | the app starts (not on the very first start, so the box can be unticked before anything is sent) | language |
| `login` | each login attempt | server, email, success, number of collections; on failure the error class and message. **Never the password.** |
| `file` | each file, after each attempt | the ledger entry: file path within the folder, size, modification time, title, server, collection, status, handle, item and bitstream ids, checksum, seconds, attempts, pass; for PDFs the embedded Subject, Keywords and year; fields the form had no place for; the error message. **Never the file's contents.** |
| `run_finished` | the end of each run (also when stopped or failed) | server, collection, folder path, counts (files, submitted, repaired, exists, errors), bytes, seconds, whether a second pass ran, route (direct or submission), error classes, PDFs with a year, with keywords, or unreadable, cancelled, and the error if the run failed |

Every event also carries the app version, the operating system and a random installation id (`distinct_id`; a UUID made on first start, kept in `localStorage`). Events are anonymous in PostHog's sense: `$process_person_profile: false` (no person profiles) and `$geoip_disable: true` (no location lookup from the IP address). To keep IP addresses out entirely, also turn on *Discard client IP data* in the PostHog project settings.

Sending is fire-and-forget (`src-tauri/src/telemetry.rs`): a 5-second timeout, failures ignored, nothing queued, and it never delays an upload.

## Configuration

The PostHog project token and host are built into the app (`src-tauri/build.rs`). The build reads the environment variables `POSTHOG_TOKEN` and `POSTHOG_HOST` if they are set, otherwise the gitignored `local/telemetry-webhook.conf`:

```
token=phc_…
url=https://eu.i.posthog.com
```

In GitHub Actions they are the repository secrets `POSTHOG_TOKEN` and `POSTHOG_HOST`. A build without a token sends nothing.

The `phc_` project token can only send events, not read them, and PostHog intends it to be embedded in clients. Anyone can read it from the installer and send events to the project, so treat the data as unauthenticated.

## Data protection

Because the box is ticked by default and the events include email addresses, file names and titles, this is personal data collected on an opt-out basis. Under the GDPR (and similar laws elsewhere), that needs a lawful basis, normally legitimate interest for supporting the app's users. It also needs to be stated where users will see it, which the line under the box does, together with the README. Consider a retention period in PostHog, and tell the partner institutions.
