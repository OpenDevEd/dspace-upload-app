#!/usr/bin/env bash
# Make a release: set the version everywhere, commit, tag vX.Y.Z and push.
# GitHub Actions then builds, signs and publishes the release with latest.json,
# and installed apps (0.2.0 and later) offer the update when they start.
#   scripts/release.sh 0.2.1
set -euo pipefail
SELF="$(readlink -f "${BASH_SOURCE[0]}" 2>/dev/null || printf '%s' "${BASH_SOURCE[0]}")"
ROOT="$(cd "$(dirname "$SELF")/.." && pwd)"
V="${1:?usage: release.sh X.Y.Z}"
[[ "$V" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "version must look like 1.2.3" >&2; exit 1; }
cd "$ROOT"
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "commit or stash your changes first" >&2; exit 1; }
git rev-parse "v$V" >/dev/null 2>&1 && { echo "tag v$V exists already" >&2; exit 1; }
python3 -I - "$V" <<'PY'
import json, re, sys
v = sys.argv[1]
for p in ("package.json", "src-tauri/tauri.conf.json"):
    d = json.load(open(p)); d["version"] = v
    json.dump(d, open(p, "w"), indent=2); open(p, "a").write("\n")
p = "src-tauri/Cargo.toml"; s = open(p).read()
s = re.sub(r'(?m)^version = "[^"]+"', f'version = "{v}"', s, count=1); open(p, "w").write(s)
PY
# the repo-local Cargo home if there is one (in a sandbox ~/.cargo may be read-only)
if [ -d .cargo-home ]; then export CARGO_HOME="$ROOT/.cargo-home"; fi
(cd src-tauri && cargo update -p dspace-upload-app --offline >/dev/null 2>&1) \
  || echo "warning: Cargo.lock not updated; run: cd src-tauri && cargo update -p dspace-upload-app" >&2
git add package.json src-tauri/tauri.conf.json src-tauri/Cargo.toml src-tauri/Cargo.lock
git commit -m "Release v$V"
git tag -a "v$V" -m "DSpace Upload $V"
git push origin HEAD "v$V"
echo "Pushed v$V. Build and release: https://github.com/OpenDevEd/dspace-upload-app/actions"
