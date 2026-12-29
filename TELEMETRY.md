# Telemetry

The app sends usage events to a PostHog project (EU host), but only with the person's agreement. **Opt-in:** on first start, in place of the login form, the app asks whether it may send usage data. It explains what is sent and offers *Yes, send usage data* and *No, thanks*. Nothing is sent before that choice, or after *No*. The box **Enable telemetry** at the bottom of the window changes the choice at any time. The answer and the setting are remembered (`localStorage` keys `telemetry-consent`, `yes`/`no`, and `telemetry`, `on`/`off`).

## Events

Every event also carries the app's version and the interface language; in a test session (`--test`, see the README) it carries `test: true`, so test runs can be told apart from real use.

| Event | When | Properties |
|---|---|---|
| `app_started` | the app starts, or the person agrees | language |
| `telemetry_off` | the person unticks *Enable telemetry* (only if it was ticked) | language. The last event from that installation until telemetry is ticked again, so silence can be told apart from sending that fails; events still waiting to be sent are forgotten at this point |
| `login` | each login attempt | server, email, success, number of collections; on failure the error class and message. **Never the password.** |
| `file` | each file, after each attempt | the ledger entry: file path within the folder, size, modification time, title, server, collection, status, handle, item and bitstream ids, checksum, seconds, attempts, pass; for PDFs the embedded Subject, Keywords and year; fields the form had no place for; the error message. **Never the file's contents.**; `elsewhere: true` when the file was skipped as already in another collection |
| `doi_started` | the start of a Check or Register, at once | Check or Register, test or live, the limit, the collection, the server, whether *Check existing records and update them if needed* is ticked (`update_existing`), whether *Search Crossref for the same title first* is ticked (`search_titles`), and the Crossref settings (never the password) |
| `doi_item` | as each thesis's outcome is known, during the run | for Register every outcome (registered, Crossref record updated, Crossref record out of date, accepted by the test system, failed, pending, not sent, conflict, found or possibly found in Crossref), for Check only what went wrong and records out of date: handle, title (120 characters), type, the DOI, the status and Crossref's message (300 characters), test or live, the server |
| `doi_check`, `doi_register` | the end of a Check or Register run in the DOIs tab (also when stopped or failed) | server; for Check the kinds of items chosen, for Register test or live system and the limit; the number of items per outcome (already has a DOI, found in Crossref, ready, registered, failed, …); whether it was stopped; the error if it failed; the Crossref settings (test or live, prefix, start of the suffix, username, depositor name and email, institution, and whether a password is set: **never the password itself**); and for each thesis that went wrong (failed, lookup failed, conflict, pending, not sent; up to 50 per run) its handle, the DOI tried and Crossref's message, with a count per error class |
| `run_finished` | the end of each run (also when stopped or failed) | server, collection, the folder's name (not its full path), whether only PDFs were taken, counts (files, submitted, repaired, exists, changed, errors), bytes, seconds, whether a second pass ran, route (direct or submission), error classes, PDFs with a year, with keywords, or unreadable, cancelled, and the error if the run failed; how many were skipped as already in another collection (`exists_elsewhere`) |

Every event also carries the app version, the operating system and a random installation id (`distinct_id`; a UUID made on first start, kept in `localStorage`). Events are anonymous in PostHog's sense: `$process_person_profile: false` (no person profiles) and `$geoip_disable: true` (no location lookup from the IP address). To keep IP addresses out entirely, also turn on *Discard client IP data* in the PostHog project settings.

Sending never delays an upload (`src-tauri/src/telemetry.rs`): each event is sent at once, in the background, with a 5-second timeout. Only an event that could not be sent (no network, a timeout, HTTP 408, 429 or a server error) is kept, **in memory only** (nothing is written to disk), in a queue of at most 10; the queue is tried again every minute and whenever another event gets through, and it is lost when the app is closed. When the queue is full, the oldest is dropped, and the next event that is sent carries `skipped_some_messages: true` and `skipped_messages` (how many). An event PostHog refuses for good (another 4xx) is dropped. Each event carries the time it happened (`timestamp`) and the time it was sent (`sent_at`), so PostHog can file a late one, or one from a computer whose clock is wrong, at the right time. When telemetry is switched off, events still waiting are forgotten (not sent); only `telemetry_off` goes out.

## Configuration

The PostHog project token and host are built into the app (`src-tauri/build.rs`). The build reads the environment variables `POSTHOG_TOKEN` and `POSTHOG_HOST` if they are set, otherwise the gitignored `local/telemetry-webhook.conf`:

```
token=phc_…
url=https://eu.i.posthog.com
```

In GitHub Actions they are the repository secrets `POSTHOG_TOKEN` and `POSTHOG_HOST`. A build without a token sends nothing.

The `phc_` project token can only send events, not read them, and PostHog intends it to be embedded in clients. Anyone can read it from the installer and send events to the project, so treat the data as unauthenticated.

## Data protection

The events include email addresses, file names and titles, so this is personal data. Because collection is opt-in, with an explanation shown before the choice, consent is the basis. It is still worth setting a retention period in PostHog, turning on *Discard client IP data*, and telling the partner institutions.

## Reading the data

`scripts/telemetry-report.py [DAYS]` (default 14) prints the installations (version, system, language, server, last seen), the events per day and the upload runs with their error classes. It needs a PostHog personal API key with read access (`phx_…`) in the gitignored `local/telemetry-personal.conf` (a line `secret_key=phx_…`) or in `$POSTHOG_PERSONAL_KEY`; the key is never printed. An installation whose user chose "No, thanks" sends nothing, so it does not appear at all.
