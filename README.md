# dspace-upload-app

**DSpace Upload**: a small desktop app (Tauri 2 + Svelte) for institutions digitising large collections over variable-quality connections. Point it at a folder, and it uploads every file in it to a DSpace 7+ collection through the REST API. Started for the Université du Burundi's repository (DSpace 10), during Africa Evidence Week 2026, as part of OpenScholar==add link=='s work with African institutional repositories.

## Rationale

​		

## What it does

- The interface is in **English and French** ==update== (switch at the top right; it starts in French when the system language is French, and remembers the choice).
- Log in with email and password (the server, email and last folder are remembered; the password is not). Two buttons fill in the server: **Université du Burundi** (address only; it clears the demo login) and **Use demo server** (demo.dspace.org with its public admin account, for trying the app with dummy files). ==Let us know if additional defaults are useful.==
- Choose one of the collections the account **administers**, and a folder.
- Every file in the folder (and its subfolders; hidden files skipped) becomes one item:
  - `dc.title` = the file name without its extension;
  - `dc.description` = `File last modified: <the file's modification time>`.
- Two routes, chosen automatically:
  - **site administrators**: items are created directly (`POST /core/items`, ORIGINAL bundle, bitstream), bypassing the submission form, so nothing else is set;
  - **everyone else** (submit or collection-admin rights): after the server refuses the direct route (403), the app uses DSpace's normal submission route (draft, metadata, file, licence, submit). If the collection's form requires a date issued and a type, they get the placeholders `2211` and `Other`, to be corrected later (search for 2211). In a collection without a review step the items are archived at once.
- The collection's default access rules apply, so a private collection gives private items.
- Before uploading, the app reads what is already in the collection (by title and by `dc.identifier.other`): a file whose item is there **with** its file is skipped; an item that is there **without** its file (an earlier upload broke off) gets the file added, keeping its handle.
- **Failures:** temporary errors (network, timeouts, server errors 5xx, 408, 429) are retried after 15 s, 1 min and 3 min; permanent ones (e.g. 403, 413 file too large, 422) are not. Files that still fail get a second pass at the end of the run. A failed upload leaves nothing behind: the half-made item (direct route) or draft (submission route) is deleted. Running the folder again retries whatever is still missing.
- A ledger, `.dspace-upload-ledger.jsonl` in the folder, records every file uploaded (path, size, mtime, handle, checksum). Stopping and starting again continues where it left off; a file that changes is uploaded again.
- An expired login token (about 30 minutes) is renewed automatically during long runs.

## Updates

From version 0.2.0 the app updates itself: when it starts, it checks the latest GitHub release and, if there is a newer version, shows **Update now** / **Mettre à jour**. One click downloads the signed installer, installs it and restarts the app (not during an upload). Version 0.1.0 has no updater, so install 0.2.0 by hand once.

To publish a release: `scripts/release.sh 0.2.1`. It sets the version in `package.json`, `src-tauri/tauri.conf.json` and `src-tauri/Cargo.toml`, commits, tags `v0.2.1` and pushes; GitHub Actions builds and signs the installers and publishes the release with `latest.json`. Updates are signed: the public key is in `tauri.conf.json`, the private key and its password are the repository secrets `TAURI_SIGNING_PRIVATE_KEY` and `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (keep a copy of both outside GitHub: without them, installed apps can no longer be updated).

## Download and build

Windows installers (`.exe`, `.msi`) and Linux packages (`.deb`, `.AppImage`) are built by GitHub Actions on every push: see the latest run under **Actions > build** and its artifacts. Tagging `v*` also makes a draft release.

To build locally: Node.js, Rust (1.92 or later) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/), then

```
npm ci
npm run tauri dev      # run in development
npm run tauri build    # installers in src-tauri/target/release/bundle/
```

`src-tauri/examples/upload_demo.rs` exercises the upload code without the window: `cargo run --example upload_demo -- BASE USER PASSWORD COLLECTION_UUID FILE` (in `src-tauri/`).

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
