#!/usr/bin/env bash
# Publish a new sôma Android release to GitHub Releases for in-app updates.
# Usage: scripts/publish-release.sh <version> [notes] [--legacy-alias]
# Options:
#   --legacy-alias  Also upload soma.apk as a temporary bridge for installs <= 0.4.0.
# Requires: gh authenticated, Android SDK/NDK, cargo tauri, trunk, python3.
# Dry run: SOMA_RELEASE_DRY_RUN=1 SOMA_RELEASE_FAKE_APK=<file> scripts/publish-release.sh <version> [notes] [--legacy-alias]
#   Builds nothing, never calls gh/network, and prints the generated latest.json and asset list.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

REPO="Santiago1809/soma"

VERSION=""
NOTES=""
NOTES_SET=0
LEGACY_ALIAS=0
for arg in "$@"; do
  case "$arg" in
    --legacy-alias)
      LEGACY_ALIAS=1
      ;;
    --*)
      echo "Unknown option: $arg" >&2
      exit 2
      ;;
    *)
      if [[ -z "$VERSION" ]]; then
        VERSION="$arg"
      elif [[ "$NOTES_SET" == "0" ]]; then
        NOTES="$arg"
        NOTES_SET=1
      else
        echo "Too many arguments." >&2
        exit 2
      fi
      ;;
  esac
done

if [[ -z "$VERSION" ]]; then
  echo "Usage: $0 <version> [notes] [--legacy-alias]" >&2
  exit 2
fi
if [[ ! "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]; then
  echo "Invalid semver version: $VERSION" >&2
  exit 2
fi
if [[ "$NOTES_SET" == "0" ]]; then
  NOTES="sôma $VERSION"
fi
export SOMA_RELEASE_NOTES="$NOTES"

# S43(a): publishing requires the local build-time cloud configuration. Never
# print its values, only which required keys are missing.
CLOUD_ENV="src-tauri/cloud.env"
if [[ ! -f "$CLOUD_ENV" ]]; then
  echo "Falta src-tauri/cloud.env: crea el archivo con SOMA_CLOUD_URL, SOMA_CLOUD_PUBLISHABLE_KEY y SOMA_GOOGLE_WEB_CLIENT_ID antes de publicar." >&2
  exit 1
fi
if ! python3 - "$CLOUD_ENV" <<'PY'
import sys
required = {
    'SOMA_CLOUD_URL',
    'SOMA_CLOUD_PUBLISHABLE_KEY',
    'SOMA_GOOGLE_WEB_CLIENT_ID',
}
found = {}
try:
    with open(sys.argv[1], encoding='utf-8') as f:
        for raw in f:
            line = raw.strip()
            if not line or line.startswith('#') or '=' not in line:
                continue
            key, value = line.split('=', 1)
            key = key.strip()
            value = value.strip()
            if len(value) >= 2 and value[0] == value[-1] and value[0] in ('"', "'"):
                value = value[1:-1].strip()
            if key in required:
                found[key] = value
except OSError:
    sys.exit(2)
missing = sorted(k for k in required if not found.get(k))
if missing:
    print('cloud.env incompleto; faltan: ' + ', '.join(missing), file=sys.stderr)
    sys.exit(1)
PY
then
  echo "src-tauri/cloud.env está incompleto; no se publicó nada." >&2
  exit 1
fi

APK_ASSET="soma-$VERSION.apk"

read_version_code() {
  if [[ -f src-tauri/gen/android/app/tauri.properties ]]; then
    python3 - <<'PY'
for line in open('src-tauri/gen/android/app/tauri.properties'):
    if line.startswith('tauri.android.versionCode='):
        print(line.strip().split('=', 1)[1])
        break
else:
    raise SystemExit('versionCode not found in tauri.properties')
PY
  else
    echo "src-tauri/gen/android/app/tauri.properties not found" >&2
    return 1
  fi
}

write_latest_json() {
  local tmp="$1" version="$2" code="$3" apk_name="$4"
  python3 - "$tmp" "$version" "$code" "$apk_name" <<'PY'
import hashlib, json, os, sys
tmp, version, code, apk_name = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]
apk = os.path.join(tmp, apk_name)
h = hashlib.sha256()
with open(apk, 'rb') as f:
    for chunk in iter(lambda: f.read(1024 * 1024), b''):
        h.update(chunk)
data = {
    'version': version,
    'version_code': code,
    # Keep the former repository name: apps up to 0.5.0 reject any other prefix.
    # GitHub redirects it, as long as no new repository takes that name.
    'apk_url': f'https://github.com/Santiago1809/app-calorias/releases/download/v{version}/{apk_name}',
    'sha256': h.hexdigest(),
    'size_bytes': os.path.getsize(apk),
}
notes = os.environ.get('SOMA_RELEASE_NOTES', '').strip()
if notes:
    data['notes'] = notes
json.dump(data, open(os.path.join(tmp, 'latest.json'), 'w'), ensure_ascii=False, indent=2)
print(f"APK {data['size_bytes']} bytes, sha256 {data['sha256']}, versionCode {code}")
PY
}

if [[ "${SOMA_RELEASE_DRY_RUN:-0}" == "1" ]]; then
  FAKE_APK="${SOMA_RELEASE_FAKE_APK:-}"
  if [[ -z "$FAKE_APK" || ! -f "$FAKE_APK" ]]; then
    echo "SOMA_RELEASE_DRY_RUN=1 requires SOMA_RELEASE_FAKE_APK=<existing file>" >&2
    exit 2
  fi
  TMP="$(mktemp -d)"
  trap 'rm -rf "$TMP"' EXIT
  cp "$FAKE_APK" "$TMP/$APK_ASSET"
  VERSION_CODE="$(read_version_code)"
  write_latest_json "$TMP" "$VERSION" "$VERSION_CODE" "$APK_ASSET"
  ASSETS=("$APK_ASSET" "latest.json")
  if [[ "$LEGACY_ALIAS" == "1" ]]; then
    cp "$FAKE_APK" "$TMP/soma.apk"
    ASSETS+=("soma.apk")
  fi
  echo "DRY RUN (no build, no gh, no network)"
  echo "Assets: ${ASSETS[*]}"
  echo "latest.json:"
  cat "$TMP/latest.json"
  echo
  echo "Direct APK: https://github.com/$REPO/releases/download/v$VERSION/$APK_ASSET"
  exit 0
fi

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

# sherpa-onnx (librerías nativas + API JVM) se descarga/verifica siempre; es
# idempotente. Ningún modelo de voz va en el APK: se descargan desde la app.
bash "$ROOT/scripts/fetch-sherpa-libs.sh"

BUILD_ARGS=(--debug --target aarch64)
APK="src-tauri/gen/android/app/build/outputs/apk/universal/debug/app-universal-debug.apk"
# Gradle updates an existing APK in place and leaves dead space where the old
# native library was, which can double its size: always package from scratch.
rm -f "$APK"
rm -rf src-tauri/gen/android/app/build/intermediates/incremental/packageUniversalDebug
cargo tauri android build "${BUILD_ARGS[@]}"

[[ -f "$APK" ]] || { echo "APK not found: $APK" >&2; exit 1; }

# S42: refuse to publish an APK that is debuggable, belongs to another package,
# or was signed with any certificate other than the project keystore.
EXPECTED_PACKAGE="com.soma.calorias.debug"
EXPECTED_SIGNER_SHA256="cff82a043c40719762ac8eaa80dd516e35ef405a786d92d49a024478b1ce1286"
BUILD_TOOLS_DIR="$(find "$ANDROID_HOME/build-tools" -maxdepth 1 -mindepth 1 -type d 2>/dev/null | sort -V | tail -n 1 || true)"
AAPT2="${BUILD_TOOLS_DIR:+$BUILD_TOOLS_DIR/aapt2}"
APKSIGNER="${BUILD_TOOLS_DIR:+$BUILD_TOOLS_DIR/apksigner}"
[[ -x "$AAPT2" ]] || AAPT2="$(command -v aapt2 || true)"
[[ -x "$APKSIGNER" ]] || APKSIGNER="$(command -v apksigner || true)"
[[ -x "$AAPT2" ]] || { echo "aapt2 not found; cannot verify APK before publishing." >&2; exit 1; }
[[ -x "$APKSIGNER" ]] || { echo "apksigner not found; cannot verify APK before publishing." >&2; exit 1; }

BADGING="$("$AAPT2" dump badging "$APK")"
if grep -q "application-debuggable" <<<"$BADGING"; then
  echo "Built APK is debuggable (application-debuggable); refusing to publish." >&2
  exit 1
fi
PACKAGE_LINE="$(grep -m1 '^package: name=' <<<"$BADGING" || true)"
if [[ "$PACKAGE_LINE" != "package: name='$EXPECTED_PACKAGE'"* ]]; then
  echo "APK package mismatch; expected $EXPECTED_PACKAGE, found: ${PACKAGE_LINE:-<none>}" >&2
  exit 1
fi
SIGNER_OUT="$("$APKSIGNER" verify --print-certs "$APK")"
# Lines look like "V2 Signer: certificate SHA-256 digest: <hex>", one per scheme.
SIGNER_SHAS="$(awk '/certificate SHA-256 digest:/ {print tolower($NF)}' <<<"$SIGNER_OUT" | sort -u)"
if [[ -z "$SIGNER_SHAS" ]]; then
  echo "Could not read the APK signing certificate; refusing to publish." >&2
  exit 1
fi
if [[ "$SIGNER_SHAS" != "$EXPECTED_SIGNER_SHA256" ]]; then
  echo "APK signing certificate mismatch; refusing to publish." >&2
  echo "Expected: $EXPECTED_SIGNER_SHA256" >&2
  echo "Found: $SIGNER_SHAS" >&2
  exit 1
fi
echo "APK verified: package=$EXPECTED_PACKAGE, non-debuggable, signer=$EXPECTED_SIGNER_SHA256"

# Installed apps reject updates over 512 MB; stop well before that limit.
MAX_APK_BYTES=$((400 * 1024 * 1024))
APK_BYTES="$(stat -c %s "$APK")"
if (( APK_BYTES > MAX_APK_BYTES )); then
  echo "APK is $APK_BYTES bytes, over the $MAX_APK_BYTES limit; not publishing." >&2
  exit 1
fi

VERSION_CODE="$(read_version_code)"

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
cp "$APK" "$TMP/$APK_ASSET"
write_latest_json "$TMP" "$VERSION" "$VERSION_CODE" "$APK_ASSET"
ASSETS=("$TMP/$APK_ASSET" "$TMP/latest.json")
if [[ "$LEGACY_ALIAS" == "1" ]]; then
  cp "$APK" "$TMP/soma.apk"
  ASSETS+=("$TMP/soma.apk")
fi

TAG="v$VERSION"
if gh release view "$TAG" --repo "$REPO" >/dev/null 2>&1; then
  gh release upload "$TAG" "${ASSETS[@]}" --repo "$REPO" --clobber
  gh release edit "$TAG" --repo "$REPO" --latest
else
  gh release create "$TAG" "${ASSETS[@]}" \
    --repo "$REPO" --target main --title "sôma $VERSION" --notes "$NOTES" --latest
fi

echo "Published: https://github.com/$REPO/releases/tag/$TAG"
echo "Direct APK: https://github.com/$REPO/releases/download/v$VERSION/$APK_ASSET"
