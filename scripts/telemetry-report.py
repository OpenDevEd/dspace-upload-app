#!/usr/bin/env python3
"""What has the app's telemetry (PostHog) received? A summary of installations and events.

    scripts/telemetry-report.py [DAYS]        (default 14)

Reads a PostHog personal API key (phx_…, read access) from local/telemetry-personal.conf
(gitignored; a line `secret_key=phx_…`), or $POSTHOG_PERSONAL_KEY, and the host from
local/telemetry-webhook.conf (`url=`, the EU host by default). The key is never printed.
Telemetry is opt-in: an installation whose user chose "No, thanks" sends nothing at all.
"""
import json
import os
import sys
import urllib.parse
import urllib.request

ROOT = os.path.dirname(os.path.dirname(os.path.realpath(__file__)))


def conf(name, key):
    try:
        for line in open(os.path.join(ROOT, "local", name), encoding="utf-8"):
            k, _, v = line.partition("=")
            if k.strip() == key:
                return v.strip()
    except OSError:
        pass
    return ""


KEY = os.environ.get("POSTHOG_PERSONAL_KEY") or conf("telemetry-personal.conf", "secret_key")
# the private API is on eu.posthog.com (or us.posthog.com), not on the ingestion host eu.i.posthog.com
API = conf("telemetry-webhook.conf", "url").replace(".i.posthog.com", ".posthog.com").rstrip("/") or "https://eu.posthog.com"


def get(path, body=None):
    req = urllib.request.Request(API + path, data=json.dumps(body).encode() if body else None,
                                 headers={"Authorization": f"Bearer {KEY}", "Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.load(r)


def table(rows, header):
    rows = [[("" if c is None else str(c)) for c in r] for r in rows]
    widths = [max(len(h), *(len(r[i]) for r in rows)) if rows else len(h) for i, h in enumerate(header)]
    print("  ".join(h.ljust(w) for h, w in zip(header, widths)))
    for r in rows:
        print("  ".join(c.ljust(w) for c, w in zip(r, widths)))
    if not rows:
        print("(none)")


def main():
    days = int(sys.argv[1]) if len(sys.argv) > 1 else 14
    if not KEY.startswith("phx_"):
        sys.exit("no PostHog personal API key (phx_…) in local/telemetry-personal.conf or $POSTHOG_PERSONAL_KEY")
    projects = get("/api/projects/")["results"]
    pid = projects[0]["id"]

    def q(sql):
        return get(f"/api/projects/{pid}/query/", {"query": {"kind": "HogQLQuery", "query": sql}})["results"]

    since = f"timestamp > now() - interval {days} day"
    print(f"PostHog project {pid} ({projects[0]['name']}), last {days} days\n")

    print("Installations (newest first). test = started with --test or a test event")
    rows = q(f"""
        select distinct_id, formatDateTime(max(timestamp), '%Y-%m-%d %H:%i'), argMax(properties.app, timestamp),
               argMax(properties.os, timestamp), argMax(properties.lang, timestamp),
               argMax(properties.server, timestamp), countIf(properties.test = true) > 0, count()
        from events where {since} and event not like '$%'
        group by distinct_id order by max(timestamp) desc limit 50""")
    table([[r[0][:8], r[1], r[2], r[3], r[4], (r[5] or "").replace("https://", ""), "test" if r[6] else "", r[7]] for r in rows],
          ["install", "last seen (UTC)", "version", "os", "lang", "server", "", "events"])

    print("\nNot ours: installations on Windows or macOS (our own runs are all on Linux)")
    others = [r for r in rows if r[3] and r[3] != "linux"]
    table([[r[0][:8], r[1], r[2], r[3], (r[5] or "").replace("https://", "")] for r in others],
          ["install", "last seen (UTC)", "version", "os", "server"])

    print("\nEvents per day")
    table(q(f"""select toDate(timestamp), event, count() from events where {since} and event not like '$%'
                group by toDate(timestamp), event order by toDate(timestamp) desc, event"""),
          ["day", "event", "count"])

    print("\nUploads (run_finished): files, uploaded, failed, error classes")
    table(q(f"""select formatDateTime(timestamp, '%Y-%m-%d %H:%i'), left(distinct_id, 8), properties.app,
                       properties.files, properties.submitted, properties.errors, properties.error_classes
                from events where {since} and event = 'run_finished' order by timestamp desc limit 20"""),
          ["time (UTC)", "install", "version", "files", "uploaded", "failed", "error classes"])
    doi_runs(q, since)

    print("\nCrossref as it happens (doi_started, doi_item), newest first")
    table([[r[0], r[1], r[2], r[3], r[4], r[5], (r[6] or "")[:100]] for r in q(f"""
              select formatDateTime(timestamp, '%Y-%m-%d %H:%i:%S'), left(distinct_id, 8), event,
                     if(properties.live = true, 'live', 'test'), properties.handle, coalesce(properties.status, properties.run),
                     coalesce(properties.detail, properties.doi)
              from events where {since} and event in ('doi_started', 'doi_item') order by timestamp desc limit 30""")],
          ["time (UTC)", "install", "event", "system", "handle", "status/run", "detail"])


def doi_runs(q, since):
    print("\nCrossref runs (doi_check, doi_register, doi_update): counts, settings (no password), failures")
    for t, inst, ev, props in q(f"""select formatDateTime(timestamp, '%Y-%m-%d %H:%i'), left(distinct_id, 8), event, properties
                                     from events where {since} and event in ('doi_check', 'doi_register', 'doi_update')
                                     order by timestamp desc limit 15"""):
        p = json.loads(props) if isinstance(props, str) else props
        cr = p.get("crossref") or {}
        print(f"{t}  {inst}  {ev}  {'live' if p.get('live') or cr.get('live') else 'test'}  limit={p.get('limit', '')}  {json.dumps(p.get('counts', {}))}")
        if cr:
            print(f"    settings: prefix={cr.get('prefix')} stem={cr.get('stem')} login={cr.get('login_id')} password_set={cr.get('password_set')}"
                  f" depositor={cr.get('depositor_name')} <{cr.get('email')}> institution={cr.get('institution')}")
        if p.get("error"):
            print(f"    run error: {p['error']}")
        if p.get("failure_classes"):
            print(f"    failure classes: {json.dumps(p['failure_classes'])}")
        for f in (p.get("failures") or [])[:5]:
            print(f"    {f.get('handle')}  {f.get('doi') or ''}  {f.get('status')}: {f.get('detail')}")


if __name__ == "__main__":
    main()
