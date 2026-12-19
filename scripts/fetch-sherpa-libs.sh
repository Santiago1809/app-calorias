#!/usr/bin/env bash
# Descarga las librerías nativas de sherpa-onnx v2.0.4 (solo arm64-v8a) y la
# API JVM, con sha256 fijado. No se versionan: quedan bajo src-tauri/gen/android.
# Idempotente: si ya están verificadas, no descarga nada.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
CACHE_DIR="${SOMA_SHERPA_CACHE:-${HOME}/.cache/soma-sherpa-libs}"
JNI_DIR="${ROOT}/src-tauri/gen/android/app/src/main/jniLibs/arm64-v8a"
LIBS_DIR="${ROOT}/src-tauri/gen/android/app/libs"

VERSION="v2.0.4"
TAR_NAME="sherpa-onnx-${VERSION}-android.tar.bz2"
TAR_URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/${VERSION}/${TAR_NAME}"
TAR_SHA256="f173fd0253aba5a2258816a72dc2789e34f9a7ac27d29994e347adb9bdfe7305"
TAR_SIZE=53205675

JAR_NAME="sherpa-onnx-jvm-2.0.4.jar"
JAR_URL="https://github.com/k2-fsa/sherpa-onnx/releases/download/${VERSION}/${JAR_NAME}"
JAR_SHA256="fcafcfc2f038d3b6837f6169fb1a1ff58fa67d75dc1461b0045a9f40669df899"

ONNXRUNTIME_SHA256="33847ad43bffe204699fd4a27f7f3603452a8cdaf2f9a44983a0bc31ffcf2da1"
JNI_SHA256="1df70a2f964d0a5d0ecc91c68fb989c2d3e65a012da20d64e7118994dac49853"

sha256_of() {
  sha256sum "$1" | awk '{print $1}'
}

verified() {
  local file="$1" expected="$2"
  [[ -f "$file" ]] && [[ "$(sha256_of "$file")" == "$expected" ]]
}

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

need_onnx=true
need_jni=true
verified "${JNI_DIR}/libonnxruntime.so" "$ONNXRUNTIME_SHA256" && need_onnx=false
verified "${JNI_DIR}/libsherpa-onnx-jni.so" "$JNI_SHA256" && need_jni=false

if [[ "$need_onnx" == "false" && "$need_jni" == "false" ]] && verified "${LIBS_DIR}/${JAR_NAME}" "$JAR_SHA256"; then
  echo "Librerías de sherpa-onnx ya presentes y verificadas."
  exit 0
fi

mkdir -p "$CACHE_DIR" "$JNI_DIR" "$LIBS_DIR"

if [[ ! -f "${LIBS_DIR}/${JAR_NAME}" ]] || ! verified "${LIBS_DIR}/${JAR_NAME}" "$JAR_SHA256"; then
  CACHED_JAR="${CACHE_DIR}/${JAR_NAME}"
  if ! verified "$CACHED_JAR" "$JAR_SHA256"; then
    echo "Descargando ${JAR_NAME}..."
    curl -fL --retry 3 --retry-delay 2 -o "${TMP}/${JAR_NAME}" "$JAR_URL"
    if [[ "$(sha256_of "${TMP}/${JAR_NAME}")" != "$JAR_SHA256" ]]; then
      echo "El jar de sherpa-onnx no coincide con el sha256 esperado." >&2
      exit 1
    fi
    mv -f "${TMP}/${JAR_NAME}" "$CACHED_JAR"
  fi
  cp "$CACHED_JAR" "${TMP}/${JAR_NAME}"
  mv -f "${TMP}/${JAR_NAME}" "${LIBS_DIR}/${JAR_NAME}"
  chmod 644 "${LIBS_DIR}/${JAR_NAME}"
fi

if [[ "$need_onnx" == "true" || "$need_jni" == "true" ]]; then
  CACHED_TAR="${CACHE_DIR}/${TAR_NAME}"
  tar_ok=false
  if [[ -f "$CACHED_TAR" ]]; then
    size="$(stat -c %s "$CACHED_TAR" 2>/dev/null || echo 0)"
    if [[ "$size" == "$TAR_SIZE" && "$(sha256_of "$CACHED_TAR")" == "$TAR_SHA256" ]]; then
      tar_ok=true
    fi
  fi
  if [[ "$tar_ok" == "false" ]]; then
    echo "Descargando ${TAR_NAME}..."
    curl -fL --retry 3 --retry-delay 2 -o "${TMP}/${TAR_NAME}" "$TAR_URL"
    size="$(stat -c %s "${TMP}/${TAR_NAME}" 2>/dev/null || echo 0)"
    if [[ "$size" != "$TAR_SIZE" || "$(sha256_of "${TMP}/${TAR_NAME}")" != "$TAR_SHA256" ]]; then
      echo "El paquete nativo de sherpa-onnx no coincide con el sha256 esperado." >&2
      exit 1
    fi
    mv -f "${TMP}/${TAR_NAME}" "$CACHED_TAR"
  fi
  mkdir -p "${TMP}/extract"
  tar -xjf "$CACHED_TAR" -C "${TMP}/extract" \
    ./jniLibs/arm64-v8a/libonnxruntime.so \
    ./jniLibs/arm64-v8a/libsherpa-onnx-jni.so
  SRC_DIR="${TMP}/extract/jniLibs/arm64-v8a"
  if ! verified "${SRC_DIR}/libonnxruntime.so" "$ONNXRUNTIME_SHA256"; then
    echo "libonnxruntime.so no coincide con el sha256 esperado." >&2
    exit 1
  fi
  if ! verified "${SRC_DIR}/libsherpa-onnx-jni.so" "$JNI_SHA256"; then
    echo "libsherpa-onnx-jni.so no coincide con el sha256 esperado." >&2
    exit 1
  fi
  if [[ "$need_onnx" == "true" ]]; then
    cp "${SRC_DIR}/libonnxruntime.so" "${TMP}/libonnxruntime.so"
    mv -f "${TMP}/libonnxruntime.so" "${JNI_DIR}/libonnxruntime.so"
    chmod 644 "${JNI_DIR}/libonnxruntime.so"
  fi
  if [[ "$need_jni" == "true" ]]; then
    cp "${SRC_DIR}/libsherpa-onnx-jni.so" "${TMP}/libsherpa-onnx-jni.so"
    mv -f "${TMP}/libsherpa-onnx-jni.so" "${JNI_DIR}/libsherpa-onnx-jni.so"
    chmod 644 "${JNI_DIR}/libsherpa-onnx-jni.so"
  fi
fi

echo "Librerías de sherpa-onnx listas en ${JNI_DIR} y ${LIBS_DIR}."
