#!/usr/bin/env python3
"""Show or change who can see a DSpace collection and the items/files added to it.

    collection-access.py [--creds FILE] show    COLLECTION_UUID
    collection-access.py [--creds FILE] private COLLECTION_UUID GROUP_UUID [GROUP_UUID...] [--dry-run]
    collection-access.py [--creds FILE] public  COLLECTION_UUID [--dry-run]

"private": for READ (the collection), DEFAULT_ITEM_READ (new items) and
DEFAULT_BITSTREAM_READ (new files), add a policy for each GROUP, then remove the
Anonymous policy. New rules are added before old ones are removed, so there is
no moment without access. "public" adds Anonymous back for the three actions
(the group policies stay; remove them by hand if wanted).

Needs canManagePolicies on the collection (collection admin). Items already in
the collection keep their own policies; this only changes the collection and
the defaults for items added from now on.
"""
import argparse
import importlib.util
import json
import os
import sys

HERE = os.path.dirname(os.path.realpath(__file__))
_spec = importlib.util.spec_from_file_location("dspace_api", os.path.join(HERE, "dspace-api.py"))
dspace_api = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(dspace_api)

ACTIONS = ["READ", "DEFAULT_ITEM_READ", "DEFAULT_BITSTREAM_READ"]


def connect(creds):
    c = json.load(open(creds))
    pw = c.get("password")
    if c.get("password_file"):
        with open(os.path.join(os.path.dirname(os.path.realpath(creds)), c["password_file"])) as f:
            pw = f.read().strip()
    return dspace_api.DSpace(c["base"], c["user"], pw)


def policies(ds, uuid):
    r = ds.get("/authz/resourcepolicies/search/resource", uuid=uuid, embed="group", size=100)
    if "error" in r:
        sys.exit(f"cannot read policies: {r}")
    out = []
    for p in dspace_api.emb(r, "resourcepolicies"):
        g = (p.get("_embedded") or {}).get("group") or {}
        out.append({"id": p["id"], "action": p["action"], "group": g.get("name"), "group_uuid": g.get("uuid"),
                    "start": p.get("startDate"), "end": p.get("endDate")})
    return out


def show(ds, uuid):
    for p in policies(ds, uuid):
        print(f"  {p['action']:<24} {p['group']!r:<50} id={p['id']}")


def req(ds, method, path, **kw):
    url = ds.base + path
    h = kw.pop("headers", {})
    h["X-XSRF-TOKEN"] = ds.xsrf
    r = ds._track(ds.s.request(method, url, headers=h, timeout=120, **kw))
    if not r.ok:
        sys.exit(f"{method} {path}: HTTP {r.status_code} {r.text[:300]}")
    return r


def add_policy(ds, uuid, group, action, dry):
    if dry:
        print(f"  would add    {action:<24} group {group}")
        return
    body = {"action": action, "policyType": "TYPE_CUSTOM", "type": "resourcepolicy",
            "name": None, "description": None, "startDate": None, "endDate": None}
    req(ds, "POST", f"/authz/resourcepolicies?resource={uuid}&group={group}", json=body)
    print(f"  added        {action:<24} group {group}")


def remove_policy(ds, p, dry):
    if dry:
        print(f"  would remove {p['action']:<24} {p['group']!r} (id {p['id']})")
        return
    req(ds, "DELETE", f"/authz/resourcepolicies/{p['id']}")
    print(f"  removed      {p['action']:<24} {p['group']!r} (id {p['id']})")


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--creds", default=os.path.join(HERE, ".credentials.json"))
    ap.add_argument("cmd", choices=["show", "private", "public"])
    ap.add_argument("collection")
    ap.add_argument("groups", nargs="*")
    ap.add_argument("--dry-run", action="store_true")
    a = ap.parse_args()
    ds = connect(a.creds)

    print("before:")
    show(ds, a.collection)
    if a.cmd == "show":
        return
    before = policies(ds, a.collection)
    if a.cmd == "private":
        if not a.groups:
            sys.exit("give at least one group uuid that keeps access")
        for action in ACTIONS:
            for g in a.groups:
                if not any(p["action"] == action and p["group_uuid"] == g for p in before):
                    add_policy(ds, a.collection, g, action, a.dry_run)
        for p in before:
            if p["action"] in ACTIONS and p["group"] == "Anonymous":
                remove_policy(ds, p, a.dry_run)
    else:
        anon = ds.get("/eperson/groups/search/byMetadata", query="Anonymous")
        anon_id = next((g["uuid"] for g in dspace_api.emb(anon, "groups") if g["name"] == "Anonymous"), None)
        if not anon_id:
            sys.exit("Anonymous group not found")
        for action in ACTIONS:
            if not any(p["action"] == action and p["group"] == "Anonymous" for p in before):
                add_policy(ds, a.collection, anon_id, action, a.dry_run)
    if not a.dry_run:
        print("after:")
        show(ds, a.collection)


if __name__ == "__main__":
    main()
