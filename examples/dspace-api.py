#!/usr/bin/env python3
"""Log in to a DSpace 7+ REST API with a password and report what the account may do.

Read-only: after the login POST, only GET requests are made.

Credentials file (JSON, never committed, mode 600):
    {"base": "https://repository.ub.edu.bi/server/api",
     "user": "user@example.org",
     "password": "..."}          # or "password_file": "/path/to/file"

Usage:
    dspace-api.py [--creds FILE] check          # who am I, groups, rights, collections
    dspace-api.py [--creds FILE] get PATH       # GET one API path, print JSON

Protocol (DSpace REST, password auth):
    1. GET  /authn/status         -> DSPACE-XSRF-TOKEN header + DSPACE-XSRF-COOKIE
    2. POST /authn/login          form user=..&password=.., header X-XSRF-TOKEN
                                  -> Authorization: Bearer <JWT> (about 30 min)
    3. every request: Authorization: Bearer <JWT>, and X-XSRF-TOKEN on writes;
       a refreshed DSPACE-XSRF-TOKEN in any response replaces the old one.
"""
import argparse
import json
import os
import sys
import urllib.parse

import requests

HERE = os.path.dirname(os.path.realpath(__file__))
DEFAULT_CREDS = os.path.join(HERE, ".credentials.json")
UA = "Mozilla/5.0 (compatible; dspace-api-client)"


class DSpace:
    def __init__(self, base, user, password):
        self.base = base.rstrip("/")
        self.s = requests.Session()
        self.s.headers["User-Agent"] = UA
        self.xsrf = None
        self._login(user, password)

    def _track(self, r):
        t = r.headers.get("DSPACE-XSRF-TOKEN")
        if t:
            self.xsrf = t
        return r

    def _login(self, user, password):
        self._track(self.s.get(self.base + "/authn/status", timeout=60))
        if not self.xsrf:
            sys.exit("no DSPACE-XSRF-TOKEN from /authn/status")
        r = self._track(self.s.post(
            self.base + "/authn/login",
            data={"user": user, "password": password},
            headers={"X-XSRF-TOKEN": self.xsrf},
            timeout=60))
        auth = r.headers.get("Authorization")
        if r.status_code != 200 or not auth:
            sys.exit(f"login failed: HTTP {r.status_code} {r.text[:200]}")
        self.s.headers["Authorization"] = auth  # "Bearer <jwt>", never printed

    def get(self, path, **params):
        url = path if path.startswith("http") else self.base + path
        r = self._track(self.s.get(url, params=params or None, timeout=120))
        if not r.ok:
            return {"error": r.status_code, "path": path}
        return r.json()


def emb(d, key):
    return (d.get("_embedded") or {}).get(key, [])


def check(ds):
    out = {}
    st = ds.get("/authn/status", embed="eperson")
    ep = (st.get("_embedded") or {}).get("eperson") or {}
    out["status"] = {"authenticated": st.get("authenticated"),
                     "method": st.get("authenticationMethod"),
                     "email": ep.get("email"), "name": ep.get("name")}
    if ep.get("id"):
        g = ds.get(f"/eperson/epersons/{ep['id']}/groups", size=100)
        out["groups"] = g if "error" in g else [x["name"] for x in emb(g, "groups")]
    sites = emb(ds.get("/core/sites"), "sites")
    if sites:
        uri = sites[0]["_links"]["self"]["href"]
        a = ds.get("/authz/authorizations/search/object", uri=uri, size=100)
        out["site_features"] = sorted(x["id"].split("_")[1] for x in emb(a, "authorizations"))
    for key, path, emkey in [
        ("submit_collections", "/core/collections/search/findSubmitAuthorized", "collections"),
        ("admin_collections", "/core/collections/search/findAdminAuthorized", "collections"),
        ("admin_communities", "/core/communities/search/findAdminAuthorized", "communities"),
    ]:
        d = ds.get(path, size=100)
        out[key] = d if "error" in d else [f"{x['name']} [{x['uuid']}]" for x in emb(d, emkey)]
    for c in emb(ds.get("/core/collections/search/findSubmitAuthorized", size=100), "collections"):
        uri = c["_links"]["self"]["href"]
        a = ds.get("/authz/authorizations/search/object", uri=uri, size=100)
        out.setdefault("collection_features", {})[c["name"]] = sorted(
            x["id"].split("_")[1] for x in emb(a, "authorizations"))
    print(json.dumps(out, indent=1, ensure_ascii=False))


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--creds", default=DEFAULT_CREDS)
    sub = ap.add_subparsers(dest="cmd", required=True)
    sub.add_parser("check")
    g = sub.add_parser("get")
    g.add_argument("path")
    args = ap.parse_args()

    st = os.stat(args.creds)
    if st.st_mode & 0o077:
        print(f"warning: {args.creds} is readable by others; chmod 600 it", file=sys.stderr)
    with open(args.creds) as f:
        c = json.load(f)
    pw = c.get("password")
    if c.get("password_file"):
        pf = os.path.join(os.path.dirname(os.path.realpath(args.creds)), c["password_file"])
        with open(pf) as f:
            pw = f.read().strip()
    ds = DSpace(c.get("base", "https://repository.ub.edu.bi/server/api"), c["user"], pw)
    if args.cmd == "check":
        check(ds)
    else:
        print(json.dumps(ds.get(urllib.parse.unquote(args.path)), indent=1, ensure_ascii=False))


if __name__ == "__main__":
    main()
