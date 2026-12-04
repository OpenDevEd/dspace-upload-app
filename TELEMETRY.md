# Telemetry: plan

Status: **planned**. The checkbox **Enable telemetry** is at the bottom of the window. It is ticked by default and remembered between runs (`localStorage` key `telemetry`, `on`/`off`), but nothing is sent yet.

## Purpose

To see whether the app is used and whether it works, without asking people to send logs: how many files go up, how fast, how often uploads fail and with which error classes, and which versions are still in use. This would let us notice problems (for example a server that starts refusing uploads, or a broken update) before someone reports them.

## How it would work

- The Rust side sends a small JSON document with `POST` to a webhook URL that is built into the app. It is sent only when the box is ticked. The front end passes the setting to each command.
- **Where the URL is kept:** in `local/telemetry-webhook.url`, one line. `local/` is gitignored, so the URL stays out of the repository. `src-tauri/build.rs` would read the environment variable `TELEMETRY_WEBHOOK` if it is set, otherwise that file, and pass the URL to the code (`option_env!`). In GitHub Actions the URL would be a repository secret, `TELEMETRY_WEBHOOK`. A build without a URL simply sends nothing. Keeping the URL out of git does not make it secret: it is inside every installer (see decision 2).
- The sending is fire-and-forget, with a 5-second timeout. It never delays or blocks an upload, failures are ignored, and nothing is queued or retried. When the network is slow or expensive, losing some events is acceptable.
- At most one event at the start of the app and one at the end of each run, so a run of 1000 files sends one event, not 1000.
- A random installation id (a UUID made on first start, kept in `localStorage`) to count installations. It is not linked to the person, the account or the computer name.

## What would be sent

```json
{
  "event": "run_finished",
  "app": "0.3.0", "os": "windows", "lang": "fr",
  "install": "9b1c…",
  "server": "repository.ub.edu.bi",
  "route": "submission",
  "files": 120, "submitted": 115, "exists": 3, "repaired": 1, "errors": 1,
  "bytes": 734003200, "seconds": 2710, "second_pass": true,
  "error_classes": {"HTTP 413": 1},
  "embedded": {"pdfs": 118, "with_year": 110, "with_keywords": 112, "unreadable": 0},
  "not_set": {"dc.subject": 0},
  "cancelled": false
}
```

Plus an `app_started` event (app version, OS, language, installation id, and whether the update check found a newer version).

## What would never be sent

File names, titles, folder paths, metadata values, handles, the email address, the password, error message text (only the class, such as `HTTP 413` or `network`), and IP addresses kept by us. The receiver should not log the IP address.

## Decisions needed

1. **Receiver.** Options: a small endpoint on our own server that appends to a file or database; a workflow tool webhook (n8n); or a chat webhook (Discord or Slack) for a readable feed. An own endpoint is easiest to keep private. A chat webhook is quickest, but its URL in a public app lets anyone post to the channel.
2. **The webhook URL will be public.** Anyone can read it from the installer. The receiver must check the payload's shape, limit the rate, and never trust its contents. No secret can be kept in the app.
3. **On by default.** You asked for this. Under the GDPR and the ePrivacy rules (and similar laws, such as Burundi's personal data rules), opt-out collection is defensible only if the data really is anonymous. The installation id and the server name make that borderline. Two safeguards are suggested: (a) say clearly what is sent, in the app (a short line or link beside the box) and in the README; (b) send nothing on the very first start until the window has been shown once, so the box can be unticked before anything goes out.
4. **Whether to send the server host.** It is useful (which repositories use the app), but it identifies the institution.

## Implementation steps (once the receiver is chosen)

1. `src-tauri/src/telemetry.rs`: `send(event: Value)`. It does nothing unless enabled, and it spawns the request on the async runtime.
2. `upload` command: take a `telemetry: bool` argument; count outcomes and error classes during the run; send `run_finished` at the end (also on Stop, with `cancelled: true`).
3. Front end: pass `telemetry` to `upload`; call a `telemetry_started` command once the window is shown; add a one-line explanation beside the box in the six languages.
4. README: what is sent and how to switch it off.
5. Receiver: accept only the known fields, drop the IP address, and give a weekly summary.
