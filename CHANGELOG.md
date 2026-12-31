# Changelog

What changed in DSpace Upload, for the people who use it. Newest version first; dates are
release dates. Installers are on the
[releases page](https://github.com/OpenDevEd/dspace-upload-app/releases); installed copies from
0.2.0 onwards offer the update themselves.

## 0.5.0 (31 December 2026)

**Before updating:** Register no longer searches Crossref by title unless you ask it to.
Theses that it skipped because of a similar title at Crossref will get a new, permanent DOI if
their metadata is complete. First make duplicates private or withdraw them, and write any DOI
from elsewhere into `dc.identifier.doi`.

### Added

- **Update Crossref records**, a separate button with its own limit. It sends the Crossref
  records of theses that already have a DOI again, with the same DOI, when they differ from
  DSpace. It never creates a DOI and never changes DSpace. On the test system it only lists the
  differences.
- **Search Crossref for the same title first**, a checkbox that is unticked at every start. With
  it ticked, Register skips theses with a similar title at Crossref, as it always did before.

### Changed

- Register only creates new DOIs, so its whole limit goes to theses without one. It still checks
  at doi.org that it does not overwrite another item's DOI.
- Check always lists Crossref records that differ from DSpace. Articles without a DOI are listed
  as "no DOI in DSpace (Crossref not searched)" unless the title search is ticked.

### Removed

- The checkbox "Check existing records and update them if needed"; the new button replaces it.

## 0.4.13 (12 December 2026)

### Fixed

- Uploads look for each file in the whole repository, not only in the chosen collection, so files
  whose item was moved to another collection are not uploaded a second time by accident. The app
  says how many it found elsewhere and asks whether to skip them.

## 0.4.12 (11 December 2026)

### Fixed

- Check and Register survive short network failures: reading from DSpace and checking at doi.org
  are tried up to 6 times. Before, one failed page ended the whole run.

## 0.4.11 (10 December 2026)

### Added

- The app looks for updates while it is open, every 4 hours and after each run. The window title
  says when one is available.

## 0.4.10 (9 December 2026)

### Added

- Existing Crossref records are compared with DSpace, and Register on the live system sends those
  that differ again (for example, records with only the first author).

## 0.4.9 (9 December 2026)

### Fixed

- Far fewer failed Crossref searches: the app keeps to the limit Crossref states, sends the
  depositor email to get the higher limit, and tries again after network errors.

## 0.4.8 (8 December 2026)

### Changed

- Telemetry: events that could not be sent are tried again, and a last event says when telemetry
  is switched off.

### Fixed

- Telemetry events are no longer lost when many are sent at once.

## 0.4.7 (8 December 2026)

### Changed

- When Crossref refuses the login, the run sends nothing more. After 3 such runs in a row,
  Register waits until the username or password is changed, so that the account is not locked.
- Telemetry reports Check and Register as they happen, with the Crossref settings (never the
  password) and Crossref's error messages.

## 0.4.6 (7 December 2026)

### Changed

- The description of each uploaded item ends with a short version tag, such as `DSU0.4.6`.
- Times use the 24-hour clock in every language.

## 0.4.5 (7 December 2026)

### Changed

- DOIs start with `dub` by default (as in `10.71105/dub.2461`), and the Université du Burundi
  default also fills in its DOI prefix.

## 0.4.4 (7 December 2026)

### Added

- Pause and Resume for uploads, remembered when the app is closed.
- An upload and a Crossref run can go on at the same time.

### Changed

- A DOI in DSpace that was never registered is replaced by a new one when the thesis is
  registered.

## 0.4.3 (6 December 2026)

### Changed

- The Crossref settings are always visible, with a blue edge for the test system and a red one for
  the live system.
- A tab that is switched off says why.

## 0.4.2 (6 December 2026)

### Added

- A manual (PDF) in English and French, side by side.
- Upload speed and estimated finish time.

### Changed

- When a file is too large for the repository's web server (error 413), the app explains it and
  says what the administrator can change.
- The language menu is at the top right of every tab, and the default settings are in a "Pick
  default…" menu beside the repository address.

## 0.4.1 (6 December 2026)

### Added

- "PDF extension only" for uploads, ticked by default.
- Command-line options `--folder` and `--test`, and keyboard shortcuts for the tabs and for
  choosing a folder.

### Fixed

- The Crossref settings no longer close while the last field is being typed.
- Articles are no longer taken for theses because of the English words "these" or "master" in the
  abstract.

## 0.4.0 (5 December 2026)

### Added

- Information notes beside the fields, in all six languages.
- DOIs under your own prefix are checked at doi.org. One that is registered for another page is
  reported and never overwritten.
- DOIs from an interrupted Register run are added to DSpace by the next one.

### Changed

- Only public items whose `dc.type` says thesis, and whose authors are people's names, can be
  registered.
- Files are matched to items by their path in the folder, so files with the same name in different
  folders are all uploaded. A file changed since its upload is reported.
- Only `https` addresses are accepted (except on your own computer), and the Crossref password is
  kept only if "Remember the password" is ticked.

### Fixed

- Large files on slow connections are no longer cut off by a time limit.
- Uploads interrupted at a bad moment no longer leave empty or duplicate items behind.
- A damaged PDF can no longer close the app.

## 0.3.3 (5 December 2026)

### Added

- The Crossref DOI tab: Check looks items up in Crossref, and Register creates DOIs for theses, on
  Crossref's test or live system.
- The DSpace login can be remembered.
- Separate tabs for Login, Upload and Crossref DOI.

## 0.3.2 (4 December 2026)

### Changed

- The introduction in the app mentions the PDF properties it reads.

## 0.3.1 (4 December 2026)

### Changed

- Clearer wording of the telemetry question, and a link to the project on GitHub.

## 0.3.0 (4 December 2026)

### Added

- The year and faculty in a PDF's properties (Subject and Keywords) are saved with the item.
- Telemetry, only if you agree: the app asks at first start. Passwords and the files themselves
  are never sent.

## 0.2.2 (3 December 2026)

### Added

- Spanish, Portuguese, Swahili and Arabic (right to left), and a language menu.

## 0.2.1 (3 December 2026)

### Added

- A "Check for updates" button.

### Changed

- The buttons for default settings are no longer beside "Log in".

## 0.2.0 (3 December 2026)

First release with an installer that updates itself. It uploads a folder of files to a DSpace
collection with minimal metadata, tries again after failures, and has an English and French
interface.
