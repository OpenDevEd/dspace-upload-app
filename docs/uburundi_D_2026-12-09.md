# DSpace Upload: changes from 2 to 9 December 2026

- **App:** DSpace Upload, <https://github.com/OpenDevEd/dspace-upload-app>
- **Current version:** 0.4.9 (released 9 December 2026)
- **Written:** 9 December 2026

DSpace Upload started on 2 December as a small desktop app that uploads every file in a folder to a DSpace collection with minimal metadata, so that the Université du Burundi’s scans are safe in its repository before anyone catalogues them. Over the week it gained a second purpose: registering Crossref DOIs for theses through the DSpace REST API, with no change to the DSpace server. This summary lists the changes to the app by area, then how it has been used at the Université du Burundi so far, and the points still open.

## Releases

| Version | Date | Main changes |
|---|---|---|
| 0.2.1–0.2.2 | 3 Dec | Retries, self-updating, six languages (with Arabic right to left) |
| 0.3.0–0.3.2 | 4 Dec | PDF properties kept at upload; opt-in telemetry; GitHub link |
| 0.3.3–0.4.0 | 5 Dec | Crossref DOI tab (Check and Register); remembered login; fixes from code reviews |
| 0.4.1 | 6 Dec | PDF-only option; command line (`--folder`, `--test`); keyboard shortcuts |
| 0.4.2 | 6 Dec | Upload speed and finish estimate; “too large” message for HTTP 413 |
| 0.4.3 | 6 Dec | Crossref settings always shown, with a blue (test) or red (live) edge |
| 0.4.4–0.4.5 | 7 Dec | Upload and Crossref runs at the same time; Pause and Resume; DOI suffix `dub` |
| 0.4.6 | 7 Dec | Version tag in the description (`DSU0.4.6`); 24-hour times |
| 0.4.7 | 8 Dec | Crossref telemetry with settings and errors, as it happens; refused logins not retried |
| 0.4.8 | 8 Dec | Telemetry sent at once, failures retried in memory |
| 0.4.9 | 9 Dec | Crossref searches in the “polite” pool, paced to Crossref’s stated limit, retried after network errors |

Every release is built for Windows and Linux by GitHub Actions, signed for the updater, and carries the user manual as a PDF.

## Uploading

- **Folder to collection:** every PDF in a folder and its subfolders becomes one item. With *PDF extension only* (on by default) only `.pdf` files are taken; hidden and system files are always skipped.
- **Metadata at upload:** the title is the file name; the description gives the file’s modification time, its path within the folder (`Source file:`), and the app’s version (`DSU0.4.9`). For PDFs, the year the scanning team typed into *Subject* becomes `dc.date.issued` (the later year of an academic year such as 2014–2015) and the faculty in *Keywords* becomes `dc.subject`; both are also kept, as typed, in the description. This matters because DSpace rewrites PDFs on download (it adds a cover page) and drops these properties.
- **Two routes:** site administrators create items directly; other accounts go through DSpace’s submission form, with placeholders (`2211`, `Other`) where the form requires a date or type the file does not give.
- **Duplicates and repairs:** before uploading, the app reads the collection. A file already there is skipped; an item left without its file by an interrupted upload gets its file; a file changed since its upload is reported, not replaced.
- **Failures:** temporary errors are retried after 15 s, 1 min and 3 min, then once more at the end of the run. A file over the server’s size limit is reported as “too large for the repository’s web server”, with its size and what the administrator can change.
- **Progress:** below the progress bar, the speed (averaged over the last 2 minutes, and said so) and an estimated finishing time.
- **Pause and Resume:** an upload can be paused and resumed, also after the app has been closed; after logging in again, the app offers to resume.
- **Ledger:** `.dspace-upload-ledger.jsonl` in the folder records every attempt, so a run can be continued and checked.
- **Command line:** `--folder` opens the app with a folder chosen and locked; `--test` starts a test session in which Crossref’s live system cannot be chosen.

## Crossref DOIs

- **Crossref settings:** test or live system, DOI prefix, the start of the suffix (`dub` for the Université du Burundi), Crossref login, depositor and institution. They are always in view, in a box with a blue edge on the test system and a red one on the live system.
- **DOIs:** of the form `10.71105/dub.<handle number>`, so registering an item again updates its record and never creates a second DOI.
- **Check** (changes nothing): for each item without a DOI, a search of Crossref by title and first author, reporting found, possibly found or not found, whether a thesis is ready for a DOI, and why not. Items uploaded but not catalogued yet are listed as such. A report can be saved as CSV.
- **Register:** DOIs for public theses with a title, a person as author, a real year and a handle, that Crossref does not already seem to know; at most the number given per run, sent in batches of 20 as `dissertation` records. On the live system, each DOI Crossref accepts is written to the item in DSpace (`dc.identifier.doi`, `https://doi.org/…`); on the test system DSpace is never changed. Before sending, the app checks at doi.org whether a DOI is already registered, so an interrupted run is completed rather than repeated, and a DOI pointing to another page is reported as a conflict.
- **Searching Crossref:** searches send the depositor email (`mailto`), which puts them in Crossref’s “polite” pool (3 requests a second rather than 1); the app keeps under the limit Crossref states in each answer, slows down if Crossref still says “too many requests”, and tries a failed search up to 6 times. A thesis whose search still fails is skipped, not registered, and tried again by the next Register.
- **Refused logins:** if Crossref refuses the login, the run sends nothing more; after three refused runs with the same login, Register does not start again until the login is changed.
- **Records:** a ledger of registrations, and each batch sent to Crossref with Crossref’s answer, are kept in the app’s data folder.

## Window and languages

- **Six languages:** English, French, Spanish, Portuguese, Swahili and Arabic (right to left), with the language menu at the top right.
- **Tabs:** Login, Upload and Crossref DOI. An upload and a Crossref run can go on at the same time; a green dot marks a tab whose run is going.
- **Login:** the server, email and (unless unticked) password are remembered; *Pick default…* beside the repository address fills in the Université du Burundi or DSpace’s demonstration server.
- **Help in the window:** (i) notes beside the fields; dates and times on a 24-hour clock.

## Telemetry

Telemetry is opt-in: on first start the app asks, and sends nothing unless the person agrees; *Enable telemetry* changes the choice at any time.

- **What is sent:** logins (never the password), each file’s upload result, a summary of each run, and, for Crossref, the start of each run, each thesis’s outcome as it happens with Crossref’s message, and the Crossref settings (never the Crossref password).
- **How it is sent:** each event at once; events that cannot be sent are retried in memory (at most 10), and the next event that gets through says if some had to be dropped. Unticking the box sends a final `telemetry_off`, so silence can be told apart from failure.
- **Reading it:** `scripts/telemetry-report.py` lists installations, events, upload runs and Crossref runs.

## Updates, builds and manual

- **Self-updating:** the app checks for a newer version at start and installs it with one click (not during a run).
- **Manual:** a user manual in English and French, as parallel text, with numbered screenshots of the app in each language. The screenshots are taken by driving the app through WebDriver on an invisible display, and GitHub Actions rebuilds the manual for every release.
- **Android:** a Crossref-only Android version looks feasible; the uploader is not, as Android gives apps no folder access of the kind it needs (notes in `docs/android.md`).

## In use at the Université du Burundi

- **7 December:** Paul Gatavu uploaded a folder of 2,342 scans (9.3 GB) in about 6 hours: 2,317 uploaded, 8 already there, 13 refused. The 13 are all larger than 30 MiB (32 to 51 MB): the repository’s web server (nginx) accepts at most 30 MiB per request, well below DSpace’s own 512 MB.
- **8 December, test system:** every Register run on Crossref’s test system failed. The live system accepted the same login at once, so the account probably has no access to the test system.
- **8 December, live system:** 205 theses received DOIs (`10.71105/dub.…`), deposited at Crossref between 11:19 and 12:18 UTC and written to the items in DSpace; the ones checked resolve to the right pages. Telemetry shows the first 5; the run of 200 sent no summary, which the telemetry in 0.4.7 and 0.4.8 now covers as it happens.
- **9 December, live system:** a Register with a limit of 2,000 (still on 0.4.6) registered 1,116 more theses between 09:00 and 10:49 UTC, so 1,322 public items now carry a `10.71105` DOI; those checked resolve to the right pages. The same run skipped 1,215 theses whose Crossref search failed, most likely because the app searched faster than the 1 request a second Crossref now allows anonymously; 0.4.9 fixes this. 1,930 theses were not ready for a DOI.
- **Repository on 6 December:** 2,745 public items, 432 of them in a collection that is hidden from visitors (public items and files, but not reachable by browsing).

## Open points

- **Upload limit:** the repository’s nginx needs `client_max_body_size 512m;` (or similar) for the 13 large scans, and any others over 30 MiB, to be uploaded.
- **Searches that failed:** the 1,215 theses skipped on 9 December are registered by the next Register, once the app is updated to 0.4.9.
- **Cataloguing:** 1,930 theses were not ready for a DOI on 9 December (missing author, real year or type).
- **Crossref test system:** access for the Université du Burundi’s account would have to be requested from Crossref, if testing there is wanted.
- **Hidden collection:** the 432 public items in the hidden collection probably need moving into *Mémoires et Thèses*.
- **Telemetry:** Paul’s installation reports only while *Activer la télémétrie* is ticked; with 0.4.8 his Crossref runs appear thesis by thesis.
