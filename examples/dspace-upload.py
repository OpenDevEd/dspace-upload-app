#!/usr/bin/env python3
"""Upload every file in a folder to a DSpace 7+ collection, with minimal metadata.

Prototype of what the app does: point it at a folder and it runs.

For each file (recursively; hidden files skipped):
    dc.title        = the file name without its extension
    dc.description  = "File last modified: <ISO date-time of the file's mtime>"
Nothing else is asked for. If the collection's submission form requires more
(e.g. dc.date.issued), the error is shown and the run stops, unless
--fill-date is given, which sets dc.date.issued to the file's mtime date.

Two routes:

--mode admin (default; needs collection-admin rights): bypasses the submission
form, so title + description really is all the metadata:
    POST /core/items?owningCollection=<uuid>     archived item with dc.title, dc.description
    POST /core/items/<uuid>/bundles              bundle "ORIGINAL"
    POST /core/bundles/<uuid>/bitstreams         multipart "file" = the file

--mode submit (plain submitters): goes through the submission form, which in
the default 'traditional' form also requires dc.date.issued and dc.type:
    POST  /submission/workspaceitems?owningCollection=<uuid>   new draft
    PATCH /submission/workspaceitems/<id>   add dc.title, dc.description
    POST  /submission/workspaceitems/<id>   multipart "file" = the file
    PATCH /submission/workspaceitems/<id>   /sections/license/granted = true
    POST  /workflow/workflowitems           text/uri-list = the draft -> submitted

A ledger (JSON lines, default <folder>/.dspace-upload-ledger.jsonl) records each
file by relative path, size and mtime. Files already in it are skipped, so a run
can be stopped and restarted at any time.

Usage:
    dspace-upload.py --creds FILE --collection UUID FOLDER [--mode admin|submit] [--dry-run] [--fill-date] [--limit N]
"""
import argparse
import datetime
import json
import os
import sys
import time

import importlib.util

HERE = os.path.dirname(os.path.realpath(__file__))
_spec = importlib.util.spec_from_file_location("dspace_api", os.path.join(HERE, "dspace-api.py"))
dspace_api = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(dspace_api)


class Writer(dspace_api.DSpace):
    """DSpace session that can also write (adds the XSRF header)."""

    def req(self, method, path, **kw):
        url = path if path.startswith("http") else self.base + path
        h = kw.pop("headers", {})
        h["X-XSRF-TOKEN"] = self.xsrf
        r = self._track(self.s.request(method, url, headers=h, timeout=600, **kw))
        return r


def fail(r, what):
    sys.exit(f"{what}: HTTP {r.status_code} {r.text[:800]}")


def section_for(sections, field):
    """Find the submission-form section that holds a metadata field."""
    for name, sec in sections.items():
        if isinstance(sec, dict) and field in sec:
            return name
    return None


def form_sections(ds, wsi):
    """Names of the form sections of this draft, in order (from its submission definition)."""
    # the sections link answers 204 on its own; it has to be embedded
    sd = ds.get(wsi["_links"]["submissionDefinition"]["href"], embed="sections")
    secs = dspace_api.emb(dspace_api.emb(sd, "sections") or {}, "sections")
    return [s["id"] for s in secs if s.get("sectionType") == "submission-form"]


def field_section(ds, wsi, field, cache={}):
    """The form section whose form contains `field`."""
    key = (wsi["_links"]["submissionDefinition"]["href"], field)
    if key in cache:
        return cache[key]
    for sec in form_sections(ds, wsi):
        form = ds.get(f"/config/submissionforms/{sec}")
        for row in form.get("rows", []):
            for f in row.get("fields", []):
                if any(m.get("metadata") == field for m in (f.get("selectableMetadata") or [])):
                    cache[key] = sec
                    return sec
    cache[key] = None
    return None


def minimal_metadata(path):
    st = os.stat(path)
    mtime = datetime.datetime.fromtimestamp(st.st_mtime).astimezone()
    title = os.path.splitext(os.path.basename(path))[0]
    desc = f"File last modified: {mtime.isoformat(timespec='seconds')}"
    return title, desc, mtime


def upload_admin(ds, collection, path):
    title, desc, _ = minimal_metadata(path)
    body = {"name": title, "inArchive": True, "discoverable": True, "withdrawn": False, "type": "item",
            "metadata": {"dc.title": [{"value": title}], "dc.description": [{"value": desc}]}}
    r = ds.req("POST", f"/core/items?owningCollection={collection}", json=body)
    if r.status_code != 201:
        fail(r, "create item")
    item = r.json()
    r = ds.req("POST", f"/core/items/{item['uuid']}/bundles", json={"name": "ORIGINAL", "metadata": {}})
    if r.status_code != 201:
        fail(r, "create bundle")
    bundle = r.json()
    with open(path, "rb") as f:
        r = ds.req("POST", f"/core/bundles/{bundle['uuid']}/bitstreams",
                   files={"file": (os.path.basename(path), f)})
    if r.status_code != 201:
        fail(r, "upload file")
    bs = r.json()
    item = ds.get(f"/core/items/{item['uuid']}")
    return {"status": "submitted", "item": item.get("uuid"), "handle": item.get("handle"),
            "bitstream": bs.get("uuid"), "checksum": (bs.get("checkSum") or {}).get("value")}


def upload_one(ds, collection, path, rel, fill_date, dtype=None, date=None):
    st = os.stat(path)
    mtime = datetime.datetime.fromtimestamp(st.st_mtime).astimezone()
    title = os.path.splitext(os.path.basename(path))[0]
    desc = f"File last modified: {mtime.isoformat(timespec='seconds')}"

    r = ds.req("POST", f"/submission/workspaceitems?owningCollection={collection}&embed=submissionDefinition", json={})
    if r.status_code != 201:
        fail(r, "create draft")
    wsi = r.json()
    wid = wsi["id"]
    # the draft's item link stops working once submitted, so remember the item's own uuid now
    item_uuid = ds.get(wsi["_links"]["item"]["href"]).get("uuid")

    ops = []
    fields = [("dc.title", title), ("dc.description", desc)]
    if date or fill_date:
        fields.append(("dc.date.issued", date or mtime.date().isoformat()))
    if dtype:
        fields.append(("dc.type", dtype))
    for field, value in fields:
        sec = field_section(ds, wsi, field)
        if sec is None:
            print(f"  note: {field} is not on this collection's form; skipped", file=sys.stderr)
            continue
        ops.append({"op": "add", "path": f"/sections/{sec}/{field}", "value": [{"value": value}]})
    r = ds.req("PATCH", f"/submission/workspaceitems/{wid}", json=ops, headers={"Content-Type": "application/json-patch+json"})
    if not r.ok:
        fail(r, "set metadata")

    with open(path, "rb") as f:
        r = ds.req("POST", f"/submission/workspaceitems/{wid}", files={"file": (os.path.basename(path), f)})
    if not r.ok:
        fail(r, "upload file")

    r = ds.req("PATCH", f"/submission/workspaceitems/{wid}", json=[{"op": "add", "path": "/sections/license/granted", "value": "true"}], headers={"Content-Type": "application/json-patch+json"})
    if not r.ok:
        fail(r, "grant license")
    errs = r.json().get("errors") or []
    if errs:
        return {"status": "draft-incomplete", "workspaceitem": wid, "errors": errs}

    r = ds.req("POST", "/workflow/workflowitems", data=ds.base + f"/submission/workspaceitems/{wid}", headers={"Content-Type": "text/uri-list"})
    if not r.ok:
        fail(r, "submit")
    wf = r.json() if r.content else {}
    item = ds.get(f"/core/items/{item_uuid}") if item_uuid else {}
    return {"status": "submitted", "workspaceitem": wid, "workflowitem": wf.get("id"),
            "item": item.get("uuid"), "handle": item.get("handle"), "inArchive": item.get("inArchive")}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("folder")
    ap.add_argument("--creds", required=True)
    ap.add_argument("--collection", required=True, help="collection UUID")
    ap.add_argument("--ledger")
    ap.add_argument("--dry-run", action="store_true")
    ap.add_argument("--mode", choices=["admin", "submit"], default="admin",
                    help="admin: create items directly (needs collection-admin rights); submit: through the submission form")
    ap.add_argument("--fill-date", action="store_true", help="submit mode: also set dc.date.issued from the file's mtime")
    ap.add_argument("--type", dest="dtype", help="submit mode: dc.type for every item (e.g. Other)")
    ap.add_argument("--date", help="submit mode: dc.date.issued for every item (e.g. 2211 as a placeholder)")
    ap.add_argument("--limit", type=int, default=0)
    a = ap.parse_args()

    folder = os.path.realpath(a.folder)
    ledger = a.ledger or os.path.join(folder, ".dspace-upload-ledger.jsonl")
    done = set()
    if os.path.exists(ledger):
        for line in open(ledger):
            e = json.loads(line)
            if e.get("status") == "submitted":
                done.add((e["file"], e["size"], e["mtime"]))

    files = []
    for root, dirs, names in os.walk(folder):
        dirs[:] = sorted(d for d in dirs if not d.startswith("."))
        for n in sorted(names):
            if n.startswith("."):
                continue
            p = os.path.join(root, n)
            st = os.stat(p)
            files.append((p, os.path.relpath(p, folder), st.st_size, int(st.st_mtime)))
    todo = [f for f in files if (f[1], f[2], f[3]) not in done]
    print(f"{len(files)} files, {len(files) - len(todo)} already uploaded, {len(todo)} to do")
    if a.limit:
        todo = todo[: a.limit]
    if a.dry_run:
        for p, rel, size, mt in todo:
            print(f"  would upload {rel} ({size} bytes)")
        return

    c = json.load(open(a.creds))
    pw = c.get("password")
    if c.get("password_file"):
        with open(os.path.join(os.path.dirname(os.path.realpath(a.creds)), c["password_file"])) as f:
            pw = f.read().strip()
    ds = Writer(c["base"], c["user"], pw)

    for i, (p, rel, size, mt) in enumerate(todo, 1):
        t0 = time.time()
        res = upload_admin(ds, a.collection, p) if a.mode == "admin" else upload_one(ds, a.collection, p, rel, a.fill_date, a.dtype, a.date)
        res.update({"file": rel, "size": size, "mtime": mt, "collection": a.collection, "mode": a.mode,
                    "base": c["base"], "at": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
                    "seconds": round(time.time() - t0, 1)})
        with open(ledger, "a") as f:
            f.write(json.dumps(res, ensure_ascii=False) + "\n")
        print(f"[{i}/{len(todo)}] {rel}: {res['status']} {res.get('handle') or ''} ({res['seconds']} s)")
        if res["status"] != "submitted":
            print(json.dumps(res["errors"], indent=1), file=sys.stderr)
            sys.exit("stopped: the collection's form needs more than title/description (try --fill-date)")


if __name__ == "__main__":
    main()
