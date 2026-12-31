# RESUME: DSpace Upload (state on 16 December 2026)

- **App:** DSpace Upload, a Tauri 2 + Svelte desktop app: <https://github.com/OpenDevEd/dspace-upload-app>
- **Released:** v0.4.13 (12 December 2026). Windows and Linux installers, self-updating; the bilingual (English/French) manual is attached to every release.
- **Main user:** Paul Gatavu (Université du Burundi, digital librarian), installation `eff7f193`, Windows, French. Last seen on v0.4.11; his app offers updates every 4 hours and after each run.
- **Other sessions work in this repo too:** always `git pull --ff-only` first, and check `git log` for their commits (they released 0.4.4, 0.4.5 and parts of the telemetry).

## What the app does now

- **Upload:** a folder of PDFs to a DSpace collection, minimal metadata (file name as title; description: file time, `Source file:` path, `DSU<version>` tag), PDF Subject/Keywords as year and faculty; retries, Pause/Resume (remembered across restarts), speed and finish estimate, ledger `.dspace-upload-ledger.jsonl` in the folder. Since 0.4.13 the whole repository is checked first (items moved to other collections once described), with a “skip them?” question.
- **Crossref DOI tab:** Check (read-only) and Register (live or test system) for theses with complete metadata; DOIs `10.71105/dub.<handle number>`; writes `dc.identifier.doi` to DSpace after Crossref accepts; a separate Update Crossref records button (after 0.4.13; own limit, never makes a DOI) re-deposits Crossref records that differ from DSpace (e.g. only the first author); the Crossref title search is a checkbox, unticked by default (after 0.4.13; duplicates and DOIs from elsewhere are settled upstream, before items reach DSpace), exact DOIs are always checked at doi.org; polite-pool searches paced to Crossref’s stated limit; refused logins not retried; DSpace pages and doi.org checks retried (0.4.12).
- **Telemetry (opt-in, PostHog EU):** per file, per DOI item as it happens, run summaries, the Crossref settings without the password; failed events retried in memory (at most 10).

## Where things are

- **Telemetry report:** `scripts/telemetry-report.py [DAYS]` (reads the personal key from the gitignored `local/telemetry-personal.conf`; never printed). Paul’s computer clock runs about an hour fast.
- **Manual:** `scripts/manual/make-manual.sh` (screenshots by driving the app through `tauri-driver` + `WebKitWebDriver` on Xvfb, then Quarto/Typst); the text is in `scripts/manual/build_qmd.py`. GitHub Actions rebuilds it on every push to main and attaches it to releases.
- **Release:** `CARGO_HOME=$PWD/.cargo-home scripts/release.sh X.Y.Z` (needs the sandbox off for the push). Local build for tests: `CARGO_HOME=$PWD/.cargo-home CARGO_TARGET_DIR=$PWD/local/target-manual npx tauri build --debug --no-bundle`.
- **Test examples (src-tauri/examples):** `crossref_check`, `crossref_compare` (Crossref records vs DSpace), `upload_demo`, `add_doi_demo`, `telemetry_demo`, `telemetry_burst`. Live tests use sandbox.dspace.org with its public demo account (demo.dspace.org is often down).
- **Notes:** `docs/uburundi_D_2026-12-09.md` (summary of 2–9 December, also in `~/Downloads`), `docs/docid.md` (DOCiD research and decisions), `docs/android.md`, `TELEMETRY.md`. The partner notes are in the openscholar repo (`uburundi/notes/`, on igsr1).

## State at the Université du Burundi (11–12 December)

- About 3,036 public items with a `10.71105` DOI; everything that is ready has one. 1,388 theses still not ready (mostly a supervisor note in `dc.contributor.author`, which belongs in `dc.contributor.advisor`).
- About 1,970 duplicates from Paul’s upload of 11–12 December (files already uploaded on 3–7 December, then moved): recorded on the openscholar side (`ub-originals/reuploads.jsonl`) for the university to delete. 0.4.13 prevents new ones.
- Scans over 30 MiB are refused by the repository’s nginx (`client_max_body_size 30m`); about 13–20 files. Only the university’s server administrator can raise it (`client_max_body_size 512m;`).

## Open items

1. **DOCiD registration: on hold, not to be built for now** (decided 16 December 2026). First we need to clarify with the DOCiD group (Africa PID Alliance / TCC Africa) what can get a DOCiD: whether theses and mémoires qualify, under which resource type, and whose account. Research is in `docs/docid.md`; after that clarification, the five decisions there (account, the app or TCC’s harvester, resource type for mémoires, files or link only, daily limit).
2. **Paul on 0.4.13:** confirm in telemetry that he has updated (the network retries and the duplicate check).
3. **Possible follow-ups:** skip a DSpace page that still fails after retries and report it; resume a long Register where it stopped; a Crossref-only Android version (`docs/android.md`).
