#!/usr/bin/env bash
# Build the user manual (docs/manual/DSpace-Upload-manual.pdf):
#   scripts/manual/make-manual.sh [--no-shots]
# 1. two dummy PDFs in a scratch folder; 2. screenshots, by driving the app through
# tauri-driver on an invisible display (xvfb-run), with a throwaway profile; 3. trim them;
# 4. write docs/manual/manual.qmd (scripts/manual/build_qmd.py: the English/French text) and
# render it with Quarto/Typst (static Ubuntu fonts in local/fonts).
# Needs: an app binary with the pages built in (APP, default local/target-manual/debug/
# dspace-upload-app; build it with: CARGO_TARGET_DIR=local/target-manual npx tauri build
# --debug --no-bundle), tauri-driver (TAURI_DRIVER, default local/tools/bin/tauri-driver),
# WebKitWebDriver, xvfb-run, exiftool, ImageMagick, quarto.
set -euo pipefail
SELF="$(readlink -f "${BASH_SOURCE[0]}" 2>/dev/null || printf '%s' "${BASH_SOURCE[0]}")"
ROOT="$(cd "$(dirname "$SELF")/../.." && pwd)"
cd "$ROOT"
APP="${APP:-$ROOT/local/target-manual/debug/dspace-upload-app}"
export TAURI_DRIVER="${TAURI_DRIVER:-$ROOT/local/tools/bin/tauri-driver}"
SCRATCH="${SCRATCH:-$ROOT/local/manual-run}"
IMG="$ROOT/docs/manual/img"
VERSION="$(python3 -c 'import json;print(json.load(open("package.json"))["version"])')"

if [ "${1:-}" != "--no-shots" ]; then
  [ -x "$APP" ] || { echo "no app binary at $APP (see the comment at the top)" >&2; exit 1; }
  [ -x "$TAURI_DRIVER" ] || { echo "no tauri-driver at $TAURI_DRIVER" >&2; exit 1; }
  rm -rf "$SCRATCH"
  src="$(find /usr/share/doc -name '*.pdf' -size -300k -print -quit 2>/dev/null || true)"
  [ -n "$src" ] || { echo "no sample PDF found to copy" >&2; exit 1; }
  stamp="$(date +%Y%m%d-%H%M)"
  rm -rf "$IMG.new" && mkdir -p "$IMG.new"
  # one run per language, each with a fresh profile and its own two dummy scans (with a year
  # and a faculty in their document properties), so that neither run finds the other's files
  for lang in ${LANGS:-en fr}; do
    # outside the repo, so the folder path shown in the screenshots has no user name in it
    FILES="${TMPDIR:-/tmp}/Scans"
    rm -rf "$FILES"
    P="$SCRATCH/profile-$lang"
    mkdir -p "$FILES" "$P/config" "$P/data" "$P/cache"
    cp "$src" "$FILES/EX-0001 $lang $stamp.pdf"
    cp "$src" "$FILES/EX-0002 $lang $stamp.pdf"
    exiftool -q -overwrite_original -Subject="2014-2015" -Keywords="Faculté des Sciences" "$FILES/EX-0001 $lang $stamp.pdf"
    exiftool -q -overwrite_original -Subject="2016" -Keywords="Faculté de Médecine" "$FILES/EX-0002 $lang $stamp.pdf"
    XDG_CONFIG_HOME="$P/config" XDG_DATA_HOME="$P/data" XDG_CACHE_HOME="$P/cache" \
      xvfb-run -a -s "-screen 0 1280x2200x24" python3 scripts/manual/screenshots.py "$APP" "$FILES" "$IMG.new" "$lang"
  done
  # trim the empty background below the content, keep a margin
  for f in "$IMG.new"/*.png; do
    case "$f" in
      */08-*) ;;   # a screenshot of the results box alone: nothing to trim
      *) convert "$f" -fuzz 2% -trim +repage -bordercolor '#f4f5f7' -border 16 "$f" ;;
    esac
  done
  rm -rf "$IMG" && mv "$IMG.new" "$IMG"
fi

# the static Ubuntu fonts (Typst loses bold with the variable system font); Ubuntu Font Licence
mkdir -p local/fonts
for f in ubuntu/Ubuntu-Regular ubuntu/Ubuntu-Bold ubuntu/Ubuntu-Italic ubuntu/Ubuntu-BoldItalic ubuntumono/UbuntuMono-Regular; do
  [ -s "local/fonts/${f#*/}.ttf" ] || curl -sfL -o "local/fonts/${f#*/}.ttf" "https://github.com/google/fonts/raw/main/ufl/$f.ttf"
done

export XDG_CACHE_HOME="$ROOT/local/.cache" XDG_DATA_HOME="$ROOT/local/.local"
python3 scripts/manual/build_qmd.py docs/manual/manual.qmd
quarto render docs/manual/manual.qmd --to typst -M subtitle:"Version $VERSION"
mv -f docs/manual/manual.pdf docs/manual/DSpace-Upload-manual.pdf
pdfinfo docs/manual/DSpace-Upload-manual.pdf | grep -E 'Pages|Page size'
pdffonts docs/manual/DSpace-Upload-manual.pdf | grep -c 'Ubuntu-Bold' >/dev/null || echo "WARNING: Ubuntu-Bold not embedded" >&2
echo "docs/manual/DSpace-Upload-manual.pdf"
