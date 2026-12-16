# DOCiD™: notes for a registration process in DSpace Upload

- **Status (16 December 2026):** on hold. The DOCiD feature is not to be built for now: first we need to clarify with the DOCiD group (Africa PID Alliance / TCC Africa) what can get a DOCiD.

- **Written:** 11 December 2026
- **Sources:** Openscholar’s notes (`openscholar/africa-evidence-week/africa-pid-alliance-docid.md`, the email to TCC Africa of 29 November 2026), the DOCiD documentation v2.0 saved on 2 December 2026 (`openscholar/tmp/docid/`), Openscholar’s DOCiD client in `OpenDevEd/doi-sync-core` (`src/docid/client.ts`, `src/docid/deposit.ts`), its plan (`OpenDevEd/openscholar`, `plans/identifier-services/README.md`), and DOCiD’s own source (`Africa-PID-Alliance/DOCiD`).

## What DOCiD is

DOCiD™ (Digital Object Container Identifier) is the Africa PID Alliance’s persistent identifier, run by the Training Centre in Communication (TCC Africa), University of Nairobi. Each record gets a Handle under `20.500.14351`, with a landing page at `https://docid.africapidalliance.org/docid/20.500.14351/…`. Suffixes are opaque (they carry no meaning and must not be parsed). DOCiD links other identifiers (DOI, ORCID, ROR and others) rather than replacing them; a record can carry the work’s DOI.

## The API (as Openscholar’s client uses it)

All under `https://docid.africapidalliance.org/api/v1`. The demo deployment (`docid-demo…`) is **not** a sandbox: every mint, there too, is a real, permanent Handle.

| Step | Request | Notes |
|---|---|---|
| Sign in | `POST /auth/login` `{email, password}` | Returns `token`, `refresh_token` (24 hours) and `user_id` |
| Refresh | `POST /auth/refresh` (Bearer refresh token) | Returns `access_token` |
| Resource types | `GET /publications/get-list-resource-types` | Only the types the account’s category allows; ids differ between deployments, so types are found by name |
| Mint | `POST /cordoi/assign-doi/container-id` `{title, description}` with an `Idempotency-Key` header | Returns the Handle; a repeated key returns the Handle already minted |
| Deposit | `POST /publications/publish`, multipart | `documentDocid`, `documentTitle`, `documentDescription` (required), `resourceType` (id), `doi`, `creators[i][family_name]`, `[given_name]`, `[role]` (`8` = Author), organisations, funders, optional files. Sent **once**: a second deposit makes a second record |
| Find an earlier deposit | `GET /publications/my-docids/<user_id>` | So a deposit whose answer was lost is never sent again |
| Update | `PUT /publications/update-publication/<id>` | Owner only: title, description, DOI. Keeps the same DOCiD |
| Withdraw, reinstate | `POST /publications/<id>/delete`, `/restore` | The Handle keeps resolving, to a tombstone |
| Files | `POST /publications/<id>/files` | Each file gets a Handle of its own; at most 25 MB |

**Limits:** by default 5 mints a minute and 100 a day per account (Openscholar asked TCC to raise its own for Africa Evidence Week).

## Resource types and theses

The production deployment’s resource types are Indigenous Knowledge, Patent, Cultural Heritage, Project, Funder and DMP, with Manuscripts and Book added for publisher accounts. A migration in DOCiD’s source (`d5e7b91c2a04`) adds **Masters Thesis** and **PhD Thesis**. Which types an account may use depends on its *category*: a restricted category can use only the types mapped to it. On 23 November Openscholar’s account could use none until TCC changed it. There is no type for a first-degree (*licence*) mémoire.

## DOCiD and DSpace

- A DOCiD record has a field `handle_url` for “a handle held by an external repository, typically a harvested DSpace item”. The normal deposit does not set it: only DOCiD’s own DSpace synchronisation does.
- DOCiD can harvest DSpace collections itself (`backend/app/service_dspace_collections.py`): it reads the items, mints a DOCiD for each, and writes the DOCiD back into DSpace by **appending its landing page URL to the item’s `dc.identifier.uri`**. It takes a DOI from `dc.identifier.doi`, `dc.identifier.other` or `dc.identifier`.
- So there are two routes for the Université du Burundi: DOCiD (TCC Africa) harvests its repository, or DSpace Upload registers DOCiDs itself, as it does Crossref DOIs.

## Who can harvest, mint and link (11 December 2026)

Three steps, with different gatekeepers:

1. **Reading the repository: anyone.** The Université du Burundi’s items are public, and the DSpace REST API answers anonymous visitors. DOCiD’s own harvester reads collections “as an anonymous visitor” (`service_dspace_collections.py`), so it never sees what the public cannot.
2. **Minting DOCiDs: anyone with a DOCiD account.** DOCiD does not check that the account minting owns the work, so Openscholar’s account could, technically, mint DOCiDs for the university’s theses from harvested metadata. In practice: the default limit is 100 mints a day, and the account’s category must allow a thesis type (on 23 November Openscholar’s allowed none until TCC changed it).
3. **Writing the DOCiD back into DSpace: only with the university.** Appending the DOCiD to `dc.identifier.uri` needs a DSpace account that may edit the items. In DOCiD’s design, “an institution gives DOCiD one DSpace account that is Administrator of the collections DOCiD watches”. DOCiD’s DSpace harvest is configured by TCC on its own server (the DSpace address and account are server settings; its API routes need a DOCiD login), so a DOCiD user cannot point it at another repository.

**Why not mint on our own initiative:** DOCiDs are permanent (they can only be withdrawn to a tombstone, never deleted); identifiers minted without the institution would not be linked from its repository, could be duplicated if the university or TCC registers the same theses later, and would put the university’s works under an identity it did not choose. The Crossref DOIs, by contrast, are registered under the university’s own prefix, by Paul.

**So there are two proper routes, both with the university’s agreement:**

- **The app** (“us harvesting”, with permission): Paul’s DSpace Upload reads the theses, mints with a DOCiD account and writes the DOCiD into DSpace with his login, as Register does for Crossref.
- **TCC’s harvester:** DOCiD watches the university’s collections once a day (with a lighter check every minute), mints a DOCiD for each new public record, tombstones records DSpace later restricts or deletes, and writes the DOCiD back. It needs TCC to configure the university’s DSpace and the university to give DOCiD an administrator account for those collections.

## Decisions to take before building

1. **Account:** the university’s own DOCiD account (needs a category allowing thesis types, and a raised daily limit), Openscholar’s account, or configurable in the app.
2. **Route:** the app, TCC’s harvester, or both (whichever is ready first).
3. **Resource type for mémoires:** DOCiD has Masters Thesis and PhD Thesis but no first-degree type: choose in the app’s settings, file as Masters Thesis or Manuscripts, and/or ask TCC to add a type.
4. **Files:** link only (the PDF stays in DSpace; recommended) or upload the PDF (each file gets its own Handle; at most 25 MB a file).
5. **With TCC:** the daily limit (100 by default; the university has about 3,000 theses, so about a month at that rate), Handle resolution at hdl.handle.net (not working in November), and the account’s category.

## Open questions (November 2026, from the email to TCC Africa)

- Handles under `20.500.14351` did not resolve at hdl.handle.net, while the record opened on DOCiD.
- Production access to the Manuscripts and Book types, licence and publication date fields.
- The daily limit (100 by default).

## Proposed process in DSpace Upload

A **DOCiD** section in the Crossref DOI tab (or a tab of its own), working like Register:

1. **Settings:** DOCiD account (email and password, password remembered like the others), and the resource type to use for theses, chosen from the types the account may use.
2. **Which items:** theses with complete metadata (as for Crossref), without a DOCiD yet (no `docid.africapidalliance.org` or `20.500.14351` in `dc.identifier.uri`).
3. **Per thesis:** mint with an idempotency key derived from the item (its UUID), so a repeated run gets the same Handle; deposit title, abstract (or title), authors, resource type and the thesis’s Crossref DOI if it has one; write the landing page URL into `dc.identifier.uri`, as DOCiD’s own harvester does. Before depositing, look for an earlier deposit under that Handle (`my-docids`), so a lost answer never makes a second record.
4. **Limits:** at most the number given per run, paced to 5 a minute, and stop at the daily limit (HTTP 429) with a clear message; the next run continues.
5. **Files:** not sent (the PDF stays in DSpace; DOCiD takes at most 25 MB a file and gives each file a Handle of its own).
6. **Records and telemetry:** as for Crossref (ledger, report, `doi_item`-style events; never the password).

Decisions needed: whose account (the university’s or Openscholar’s), which resource type for mémoires, whether DOCiD’s own harvesting is preferred, and whether TCC raises the daily limit.
