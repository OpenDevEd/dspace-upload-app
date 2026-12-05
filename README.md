# dspace-upload-app

**DSpace Upload**: a small desktop app (Tauri 2 + Svelte) for institutions digitising large collections over variable-quality connections. Point it at a folder, and it uploads every file in it to a DSpace 7+ collection through the REST API. Started for the Université du Burundi's repository (DSpace 10), during Africa Evidence Week 2026, as part of [Openscholar](https://openscholar.ai)'s work with African institutional repositories.

## Rationale

Digitisation can produce files faster than it produces metadata. The usual routes into DSpace tend to ask for both at once, which, in our experience, can slow the work down:

- **The repository may be close to the scanner.** At a university, the computer doing the digitisation and the DSpace server are often on the same campus network. Putting files into DSpace can then be quick, while moving them elsewhere (shared drives, cloud folders, USB sticks) may be slower or less safe.
- **DSpace's bulk import can be hard to use in practice.** DSpace can import many items at once, but only from a prepared package in its "Simple Archive Format": a ZIP with one folder per item, each holding the files, a `contents` list and a `dublin_core.xml` metadata file. Importing through the web interface also depends on the server being set up for it (a working directory for imports, and the import process enabled for the right users). As bulk import is used fairly rarely, staff may not be aware of it, and it may be switched off, as it currently is on the Université du Burundi's repository.
- **Waiting for metadata may keep files on personal drives.** If items can only go into the repository once their metadata is complete, scans may stay on individual computers, or be passed around on drives, while someone catalogues them. That can make files easier to lose and working together harder.
- **Many small uploads may be safer than one large one.** DSpace receives each file in a single request and, as far as we can tell, cannot resume an upload that breaks off part-way (downloads can resume; uploads start again from the beginning). A bulk import of 100 scans of 5 MB each, as one 500 MB ZIP, would have to arrive in one piece: a dropped connection near the end means sending all of it again, and by default DSpace accepts at most 512 MB per request. Uploading the files one by one means a break costs at most the file in progress, which the app retries; files already uploaded are kept and skipped on the next run. Scans are usually compressed already, so a ZIP would not make the transfer much smaller.

The approach we suggest is therefore to upload first and describe later. Each file goes into the repository straight away, with minimal metadata (the file name and the file's modification time, and for PDFs the year and faculty from the document properties); material that should not be public yet can go into a private collection. Once the files are in DSpace, others with access can work on them, and metadata can be extracted or added from the repository copy, without files having to be passed around on drives.

So far, the connection seems good enough for this. On 2 December 2026 we measured downloads from the Université du Burundi's repository, from outside Burundi, at about 5 MB/s for large files, with about 2 seconds of overhead per request (a 4.6 MB thesis took 4–5 seconds). On 3 December, the university's digitisation team uploaded with this app at about one file every 20–30 seconds, and we were able to retrieve the first 31 files (about 75 MB) for metadata extraction without difficulty. These are single measurements, and speeds will vary.

**Why Tauri:** the app is built with [Tauri](https://tauri.app) rather than Electron, to help keep the download small. Tauri uses the web view that is already part of the operating system (WebView2 on Windows 10 and 11) instead of shipping its own browser, so the Windows installer is about 2.5 MB (similar in size to a single scanned PDF), where an Electron app typically needs 100 MB or more. This can matter where connections are slow or expensive, and it helps keep updates quick.

## What it does

- The interface is in **English, French, Spanish, Portuguese, Swahili and Arabic** (language menu at the top right; Arabic is shown right to left). It starts in the computer's language if it is one of these, and remembers the choice.
- Log in with email and password (the server, email, collection and last folder are remembered; the password is not). A row at the top of the login form, **Fill in default settings**, has two buttons: **Université du Burundi** (the address only; it clears the demo login) and **Use demo server** (demo.dspace.org with its public admin account, for trying the app with dummy files). If other default settings would be useful, for example for your own repository, let us know by [opening an issue](https://github.com/OpenDevEd/dspace-upload-app/issues).
- Choose one of the collections the account can **submit to**, and a folder.
- Every file in the folder (and its subfolders; hidden files skipped) becomes one item:
  - `dc.title` = the file name without its extension;
  - `dc.description` = `File last modified: <the file's modification time>`;
  - for a PDF, the metadata the scanning team typed into it (document properties) is kept: the **Subject** (the year) and the **Keywords** (the faculty). A year in the Subject becomes `dc.date.issued` (for an academic year such as `2014-2015`, the later year); the Keywords become `dc.subject`; and both are added, as written, to `dc.description` (`Embedded PDF metadata: Subject: …; Keywords: …`), so nothing is lost if a value does not fit a field. This matters because DSpace adds a citation cover page to PDFs on download, which rewrites the file and drops these properties.
- Two routes, chosen automatically:
  - **site administrators**: items are created directly (`POST /core/items`, ORIGINAL bundle, bitstream), bypassing the submission form, so nothing beyond the fields above is set;
  - **everyone else** (submit or collection-admin rights): after the server refuses the direct route (403), the app uses DSpace's normal submission route (draft, metadata, file, licence, submit). Fields are set only where the collection's form has them. If the form requires a date issued and a type that the file does not give, they get the placeholders `2211` and `Other`, to be corrected later (search for 2211). In a collection without a review step the items are archived at once.
- The collection's default access rules apply, so a private collection gives private items.
- Before uploading, the app reads what is already in the collection (by title and by `dc.identifier.other`): a file whose item is there **with** its file is skipped; an item that is there **without** its file (an earlier upload broke off) gets the file added, keeping its handle.
- **Failures:** temporary errors (network, timeouts, server errors 5xx, 408, 429) are retried after 15 s, 1 min and 3 min; permanent ones (e.g. 403, 413 file too large, 422) are not. Files that still fail get a second pass at the end of the run. A failed upload leaves nothing behind: the half-made item (direct route) or draft (submission route) is deleted. Running the folder again retries whatever is still missing.
- A ledger, `.dspace-upload-ledger.jsonl` in the folder, gets one line per upload attempt, including files skipped as already there and failures with their error message. Each line has the file's path, size and modification time, the outcome, and when uploaded the handle and checksum; for PDFs the embedded Subject and Keywords and the year taken from them (`embedded`), plus any field the collection's form had no place for (`not_set`). Stopping and starting again continues where it left off; a file that changes is uploaded again.
- **Telemetry (opt-in):** on first start the app asks whether it may send usage data; nothing is sent unless the person agrees. The box **Enable telemetry** at the bottom of the window changes the choice at any time. While it is on, the app sends usage events to the developers' PostHog project: logins (server and email, never the password), each file's path within the folder, title, PDF properties and upload success or failure (with the error message), and a summary of each run, which includes the folder's full path on the computer (and so possibly the user name in it). Never the files themselves. Details in [TELEMETRY.md](TELEMETRY.md).
- An expired login token (about 30 minutes) is renewed automatically during long runs.

## Updates

From version 0.2.0 the app updates itself: when it starts, it checks the latest GitHub release and, if there is a newer version, shows **Update now** (in the chosen language). **Check for updates**, next to the version number at the bottom of the window, does the same at any time. One click downloads the signed installer, installs it and restarts the app (not during an upload). Version 0.1.0 has no updater, so install 0.2.0 or later by hand once.

To publish a release: `scripts/release.sh X.Y.Z`. It sets the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, commits, tags `vX.Y.Z` and pushes; GitHub Actions builds and signs the installers and publishes the release with `latest.json`. Updates are signed: the public key is in `tauri.conf.json`, the private key and its password are the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (keep a copy of both outside GitHub: without them, installed apps can no longer be updated).

## Download and build

**Download:** the installers are on the release page, https://github.com/OpenDevEd/dspace-upload-app/releases/latest (no GitHub account needed): for Windows the `-setup.exe` (or the `.msi`), for Linux the `.AppImage` (or `.deb` / `.rpm`). The installers are not yet code-signed, so Windows may warn about an unknown publisher: choose *More info*, then *Run anyway*.

Releases are built by GitHub Actions from a version tag (`scripts/release.sh`, see Updates): the release stays a draft until Windows and Linux are both built, then it is published. Every push to `main` is also built, with the installers attached to the run as artifacts (for testing; these need a GitHub login).

To build locally: Node.js, Rust (1.92 or later) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/), then

```
npm ci
npm run tauri dev      # run in development
npm run tauri build    # installers in src-tauri/target/release/bundle/
```

A local build includes telemetry only if `local/telemetry-webhook.conf` (gitignored) holds the PostHog token and host; releases built by GitHub Actions take them from the repository secrets `POSTHOG_TOKEN` and `POSTHOG_HOST`. Without them the app sends nothing. See [TELEMETRY.md](TELEMETRY.md).

Examples in `src-tauri/examples/` exercise the app's code without the window (run them in `src-tauri/`):

- `cargo run --example upload_demo -- BASE USER PASSWORD COLLECTION_UUID FILE`: upload one file, including its PDF properties;
- `cargo run --example repair_demo -- BASE USER PASSWORD ITEM_UUID FILE`: add a file to an item that lacks it;
- `cargo run --example check -- BASE USER PASSWORD_FILE`: log in and list the collections the account administers (read-only);
- `cargo run --example telemetry_demo`: send one test event of each kind to PostHog and print the answers.

## Python examples

`examples/dspace-api.py` logs in with a password and reports what the account may do (read-only). `examples/dspace-upload.py` is the prototype of the app (same ledger format), with `--mode admin` (default) or `--mode submit` (through the submission form).

```
examples/dspace-api.py check        # who am I, groups, site rights, collections I can submit to or administer
examples/dspace-api.py get PATH     # GET one API path (e.g. /core/collections) and print the JSON
examples/dspace-api.py --creds FILE check
```

Credentials go in `.credentials.json` (gitignored, mode 600):

```json
{"base": "https://your-repository.example.org/server/api",
 "user": "user@example.org",
 "password_file": "/path/to/password.txt"}
```

`password_file` is relative to the credentials file, or absolute; `"password": "..."` works too.

### DSpace REST login, in short

1. `GET /server/api/authn/status` returns a CSRF token (`DSPACE-XSRF-TOKEN` header plus cookie).
2. `POST /server/api/authn/login` with form fields `user`, `password` and header `X-XSRF-TOKEN` returns `Authorization: Bearer <JWT>` (about 30 minutes).
3. Send the bearer token on every request, and `X-XSRF-TOKEN` on writes; a refreshed token in any response replaces the old one.

### Testing against the public demo

https://demo.dspace.org (DSpace 10.x) and https://sandbox.dspace.org (11.x) are public and reset regularly. Their published accounts use the password `dspace`: `dspacedemo+submit@gmail.com` (submitter) and `dspacedemo+admin@gmail.com` (administrator). Use a separate credentials file, e.g. `.credentials-demo.json` with `"base": "https://demo.dspace.org/server/api"`.

## Licence

Copyright © 2026 Open Development & Education. Licensed under the GNU Affero General Public License, version 3 or (at your option) any later version (AGPL-3.0-or-later); see [LICENSE](LICENSE).
