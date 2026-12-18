#!/usr/bin/env bash
# Publish a new sôma Android release to GitHub Releases for in-app updates.
# Usage: scripts/publish-release.sh <version> [notes]
# Requires: gh authenticated, Android SDK/NDK, cargo tauri, trunk, python3.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="${1:-}"
if [[ -z "$VERSION" ]]; then
  echo "Usage: $0 <version> [notes]" >&2
  exit 2
fi
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Invalid semver version: $VERSION" >&2
  exit 2
fi
NOTES="${2:-"sôma $VERSION"}"
export SOMA_RELEASE_NOTES="$NOTES"

export ANDROID_HOME="${ANDROID_HOME:-$HOME/Android/Sdk}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/30.0.16248370}"
export NDK_HOME="${NDK_HOME:-$ANDROID_NDK_HOME}"

# Update only the version field when it differs so the diff stays minimal.
python3 - "$VERSION" <<'PY'
import json, sys
path = 'src-tauri/tauri.conf.json'
data = json.load(open(path))
if data.get('version') != sys.argv[1]:
    data['version'] = sys.argv[1]
    open(path, 'w').write(json.dumps(data, ensure_ascii=False, indent=2) + '\n')
    print(f"tauri.conf.json version -> {sys.argv[1]}")
else:
    print(f"tauri.conf.json version already {sys.argv[1]}")
PY

cargo tauri android build --debug --target aarch64

APK="src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk"
[[ -f "$APK" ]] || { echo "APK not found: $APK" >&2; exit 1; }

VERSION_CODE=$(python3 - <<'PY'
for line in open('src-tauri/gen/android/app/tauri.properties'):
    if line.startswith('tauri.android.versionCode='):
        print(line.strip().split('=', 1)[1])
        break
else:
    raise SystemExit('versionCode not found in tauri.properties')
PY
)

TMP="$(mktemp -d /tmp/opencode/soma-release.XXXXXX)"
trap 'rm -rf "$TMP"' EXIT
cp "$APK" "$TMP/soma.apk"

python3 - "$TMP" "$VERSION" "$VERSION_CODE" <<'PY'
import hashlib, json, os, sys
tmp, version, code = sys.argv[1], sys.argv[2], int(sys.argv[3])
apk = os.path.join(tmp, 'soma.apk')
h = hashlib.sha256()
with open(apk, 'rb') as f:
    for chunk in iter(lambda: f.read(1024 * 1024), b''):
        h.update(chunk)
data = {
    'version': version,
    'version_code': code,
    'apk_url': 'https://github.com/Santiago1809/app-calorias/releases/latest/download/soma.apk',
    'sha256': h.hexdigest(),
    'size_bytes': os.path.getsize(apk),
}
notes = os.environ.get('SOMA_RELEASE_NOTES', '').strip()
if notes:
    data['notes'] = notes
json.dump(data, open(os.path.join(tmp, 'latest.json'), 'w'), ensure_ascii=False, indent=2)
print(f"APK {data['size_bytes']} bytes, sha256 {data['sha256']}, versionCode {code}")
PY

REPO="Santiago1809/app-calorias"
TAG="v$VERSION"
if gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1; then
  gh release upload "$TAG" "$TMP/soma.apk" "$TMP/latest.json" --repo "$REPO" --clobber
  gh release edit "$TAG" --repo "$REPO" --latest
else
  gh release create "$TAG" "$TMP/soma.apk" "$TMP/latest.json" \
    --repo "$REPO" --target main --title "sôma $VERSION" --notes "$NOTES" --latest
fi

echo "Published: https://github.com/$REPO/releases/tag/$TAG"
echo "Direct APK: https://github.com/$REPO/releases/latest/download/soma.apk"
