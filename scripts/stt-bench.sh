#!/usr/bin/env bash
# Benchmark de sherpa-onnx (arm64 Android) en el teléfono: tiempo, pico de memoria
# y texto por frase/modelo/hilos. Experimento de medición (T40): no toca la app.
#
# Requisitos en el PC:
#   - ~/.cache/soma-stt-bench/bin/sherpa-onnx-offline (arm64, build genérico sin dotprod)
#   - modelos extraídos en ~/.cache/soma-stt-bench/models/x/<directorio-del-modelo>/
#   - grabaciones en ~/.cache/soma-whisper-bench/audio/frase1.wav ... frase5.wav
# Uso:
#   scripts/stt-bench.sh
# Variables:
#   SERIAL          serial adb (defecto R58RA315STM, Galaxy A12)
#   COOLDOWN        segundos entre corridas (defecto 12)
#   BENCH_HILOS     hilos separados por comas (defecto 2,4; 8 es errático en el A12)
#   BENCH_MODELOS   ids separados por comas (defecto los offline del catálogo)
#   BENCH_ROOT      carpeta de trabajo local (defecto ~/.cache/soma-stt-bench)
#   AUDIO_DIR       carpeta de los wav (defecto ~/.cache/soma-whisper-bench/audio)
set -uo pipefail
export LC_ALL=C

SERIAL="${SERIAL:-R58RA315STM}"
BENCH_ROOT="${BENCH_ROOT:-$HOME/.cache/soma-stt-bench}"
AUDIO_DIR="${AUDIO_DIR:-$HOME/.cache/soma-whisper-bench/audio}"
DEVICE_DIR="/data/local/tmp/stt-bench"
BINARIO="${BINARIO:-sherpa-onnx-offline}"
COOLDOWN="${COOLDOWN:-12}"

split_csv() {
  local csv="$1" out=() x
  IFS=',' read -r -a out <<< "$csv"
  for x in "${out[@]}"; do printf '%s\n' "$x"; done
}
mapfile -t HILOS < <(split_csv "${BENCH_HILOS:-2,4}")
mapfile -t MODELOS < <(split_csv "${BENCH_MODELOS:-moonshine-base-es,whisper-tiny-int8,whisper-base-int8,whisper-small-int8,parakeet-v3-int8}")

adbd() { adb -s "$SERIAL" "$@"; }

# Catálogo de modelos offline (directorio dentro de models/x/ y archivos necesarios).
modelo_dir() {
  case "$1" in
    moonshine-base-es)  echo "sherpa-onnx-moonshine-base-es-quantized-2026-02-27" ;;
    whisper-tiny-int8)  echo "sherpa-onnx-whisper-tiny" ;;
    whisper-base-int8)  echo "sherpa-onnx-whisper-base" ;;
    whisper-small-int8) echo "sherpa-onnx-whisper-small" ;;
    parakeet-v3-int8)   echo "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8" ;;
    *) return 1 ;;
  esac
}
modelo_archivos() {
  case "$1" in
    moonshine-base-es)  echo "encoder_model.ort decoder_model_merged.ort tokens.txt" ;;
    whisper-tiny-int8)  echo "tiny-encoder.int8.onnx tiny-decoder.int8.onnx tiny-tokens.txt" ;;
    whisper-base-int8)  echo "base-encoder.int8.onnx base-decoder.int8.onnx base-tokens.txt" ;;
    whisper-small-int8) echo "small-encoder.int8.onnx small-decoder.int8.onnx small-tokens.txt" ;;
    parakeet-v3-int8)   echo "encoder.int8.onnx decoder.int8.onnx joiner.int8.onnx tokens.txt" ;;
    *) return 1 ;;
  esac
}
# Imprime los argumentos de sherpa-onnx-offline para un modelo; $2 = dir en el teléfono.
modelo_args() {
  local id="$1" d="$2"
  case "$id" in
    moonshine-base-es)
      printf '%s\n' "--moonshine-encoder=$d/encoder_model.ort" \
        "--moonshine-merged-decoder=$d/decoder_model_merged.ort" \
        "--tokens=$d/tokens.txt" ;;
    whisper-tiny-int8)
      printf '%s\n' "--whisper-encoder=$d/tiny-encoder.int8.onnx" \
        "--whisper-decoder=$d/tiny-decoder.int8.onnx" \
        "--tokens=$d/tiny-tokens.txt" "--whisper-language=es" "--whisper-task=transcribe" ;;
    whisper-base-int8)
      printf '%s\n' "--whisper-encoder=$d/base-encoder.int8.onnx" \
        "--whisper-decoder=$d/base-decoder.int8.onnx" \
        "--tokens=$d/base-tokens.txt" "--whisper-language=es" "--whisper-task=transcribe" ;;
    whisper-small-int8)
      printf '%s\n' "--whisper-encoder=$d/small-encoder.int8.onnx" \
        "--whisper-decoder=$d/small-decoder.int8.onnx" \
        "--tokens=$d/small-tokens.txt" "--whisper-language=es" "--whisper-task=transcribe" ;;
    parakeet-v3-int8)
      printf '%s\n' "--encoder=$d/encoder.int8.onnx" "--decoder=$d/decoder.int8.onnx" \
        "--joiner=$d/joiner.int8.onnx" "--tokens=$d/tokens.txt" ;;
    *) return 1 ;;
  esac
}

# --- 1. Comprobar teléfono -------------------------------------------------
estado="$(adb devices 2>/dev/null | awk -v s="$SERIAL" '$1==s {print $2}')"
if [ "$estado" != "device" ]; then
  echo "Teléfono $SERIAL no disponible (estado: ${estado:-no aparece en adb devices})." >&2
  echo "Qué hacer:" >&2
  echo "  1) Conecta el Galaxy A12 (SM-A127M) por USB." >&2
  echo "  2) Activa Depuración USB y acepta «Permitir depuración USB» en el teléfono." >&2
  echo "  3) Verifica con: adb devices   (debe decir '$SERIAL  device')." >&2
  echo "  4) Vuelve a correr: scripts/stt-bench.sh" >&2
  exit 3
fi

# --- 2. Comprobar artefactos locales ---------------------------------------
faltan=0
if [ ! -f "$BENCH_ROOT/bin/$BINARIO" ]; then echo "Falta: $BENCH_ROOT/bin/$BINARIO" >&2; faltan=1; fi
for id in "${MODELOS[@]}"; do
  dir="$(modelo_dir "$id")" || { echo "Modelo desconocido: $id" >&2; faltan=1; continue; }
  for f in $(modelo_archivos "$id"); do
    if [ ! -f "$BENCH_ROOT/models/x/$dir/$f" ]; then
      echo "Falta: $BENCH_ROOT/models/x/$dir/$f" >&2; faltan=1
    fi
  done
done
shopt -s nullglob
WAVS=("$AUDIO_DIR"/frase*.wav)
if [ "${#WAVS[@]}" -eq 0 ]; then
  echo "No hay WAV en $AUDIO_DIR (frase1.wav … frase5.wav)." >&2; faltan=1
fi
if [ "$faltan" -ne 0 ]; then exit 2; fi

fecha="$(date +%Y%m%d-%H%M%S)"
mkdir -p "$BENCH_ROOT/out"
RESULTS="$BENCH_ROOT/results-$fecha.txt"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# --- 3. Script auxiliar en el teléfono: mide ms con /proc/uptime y pico VmHWM -
cat > "$TMP/run-one.sh" <<'EOS'
#!/system/bin/sh
# Uso: run-one.sh <prefijo> <hilos> -- <binario> <args...>
PREFIX="$1"; TH="$2"; shift 3
BIN="$1"; shift
t0="$(cut -d' ' -f1 /proc/uptime)"
"$BIN" "--num-threads=$TH" "$@" > "$PREFIX.out" 2> "$PREFIX.err" &
p=$!
peak=0
while kill -0 "$p" 2>/dev/null; do
  for d in /proc/[0-9]*; do
    [ -r "$d/comm" ] || continue
    c="$(cat "$d/comm" 2>/dev/null)"
    case "$c" in
      sherpa-onnx*)
        v="$(awk '/VmHWM/{print $2}' "$d/status" 2>/dev/null)"
        if [ -n "$v" ] && [ "$v" -gt "$peak" ]; then peak="$v"; fi
        ;;
    esac
  done
  sleep 0.1
done
wait "$p"
rc=$?
t1="$(cut -d' ' -f1 /proc/uptime)"
awk -v a="$t0" -v b="$t1" 'BEGIN{printf "%.0f\n",(b-a)*1000}' > "$PREFIX.ms"
echo "$rc" > "$PREFIX.rc"
echo "$peak" > "$PREFIX.mem"
EOS
adb push "$TMP/run-one.sh" "$DEVICE_DIR/run-one.sh" >/dev/null

# --- 4. Subir binario, modelos y wavs (solo si cambia el tamaño) -----------
adbd shell "mkdir -p '$DEVICE_DIR'"

subir_si_cambia() {
  local local_f="$1" remoto="$2" lsize rsize
  lsize="$(stat -c %s "$local_f")"
  rsize="$(adbd shell "stat -c %s '$remoto' 2>/dev/null" 2>/dev/null | tr -d '\r')"
  if [ "$rsize" = "$lsize" ]; then
    echo "Ya en el teléfono: $(basename "$remoto") ($lsize bytes)"
  else
    echo "Subiendo $(basename "$local_f") ($lsize bytes)…"
    adbd push "$local_f" "$remoto" >/dev/null || { echo "Falló adb push de $local_f" >&2; exit 1; }
  fi
}

subir_si_cambia "$BENCH_ROOT/bin/$BINARIO" "$DEVICE_DIR/$BINARIO"
adbd shell "chmod 755 '$DEVICE_DIR/$BINARIO'"
for id in "${MODELOS[@]}"; do
  dir="$(modelo_dir "$id")"
  adbd shell "mkdir -p '$DEVICE_DIR/models/$id'"
  for f in $(modelo_archivos "$id"); do
    subir_si_cambia "$BENCH_ROOT/models/x/$dir/$f" "$DEVICE_DIR/models/$id/$f"
  done
done
for w in "${WAVS[@]}"; do
  subir_si_cambia "$w" "$DEVICE_DIR/$(basename "$w")"
done

# --- 5. Correr mediciones ---------------------------------------------------
{
  echo "Benchmark sherpa-onnx arm64 Android — $fecha"
  echo "Teléfono: $SERIAL | binario: $BINARIO | hilos: ${HILOS[*]} | cooldown: ${COOLDOWN}s"
  echo
  printf '%-13s %-20s %5s %7s %10s %9s %9s %9s  %s\n' \
    "audio" "modelo" "hilos" "dur(s)" "total(ms)" "RTF" "pico(MB)" "rc" "texto"
  echo "--------------------------------------------------------------------------------------------------------------"
} | tee "$RESULTS"

for wav_path in "${WAVS[@]}"; do
  wav="$(basename "$wav_path")"
  dur="$(python3 - "$wav_path" <<'PY'
import sys, wave
with wave.open(sys.argv[1], 'rb') as w:
    print(f"{w.getnframes() / w.getframerate():.2f}")
PY
)"
  for id in "${MODELOS[@]}"; do
    d="$DEVICE_DIR/models/$id"
    mapfile -t args < <(modelo_args "$id" "$d")
    for t in "${HILOS[@]}"; do
      pref="r"
      # Lanza el proceso en el teléfono (sin bloquear el loop de muestreo local).
      adbd shell "cd '$DEVICE_DIR' && sh run-one.sh '$pref' '$t' -- './$BINARIO' '${args[0]}' '${args[1]}' '${args[2]}' ${args[3]:+'"${args[3]}"'} ${args[4]:+'"${args[4]}"'} '$wav'" >/dev/null 2>&1
      rc="$(adbd shell "cat '$DEVICE_DIR/$pref.rc' 2>/dev/null" | tr -d '\r\n')"
      ms="$(adbd shell "cat '$DEVICE_DIR/$pref.ms' 2>/dev/null" | tr -d '\r\n')"
      pico_kb="$(adbd shell "cat '$DEVICE_DIR/$pref.mem' 2>/dev/null" | tr -d '\r\n')"
      adbd shell "cat '$DEVICE_DIR/$pref.out'" 2>/dev/null | tr -d '\r' > "$TMP/out.txt"
      adbd shell "cat '$DEVICE_DIR/$pref.err'" 2>/dev/null | tr -d '\r' > "$TMP/err.txt"
      texto="$(tr '\n' ' ' < "$TMP/out.txt" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//; s/[[:space:]]+/ /g')"
      if [ -z "$texto" ]; then
        texto="$(grep -vE 'sherpa-onnx|onnxruntime' "$TMP/err.txt" | tr '\n' ' ' | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//; s/[[:space:]]+/ /g')"
      fi
      rtf="$(awk -v m="${ms:-0}" -v d="$dur" 'BEGIN{if(d>0) printf "%.2f", m/1000/d; else print "n/d"}')"
      pico_mb="$(awk -v k="${pico_kb:-0}" 'BEGIN{if(k>0) printf "%.1f", k/1024; else print "n/d"}')"
      printf '%-13s %-20s %5s %7s %10s %9s %9s %9s  %s\n' \
        "$wav" "$id" "$t" "$dur" "${ms:-n/d}" "$rtf" "$pico_mb" "${rc:-n/d}" "$texto" | tee -a "$RESULTS"
      sleep "$COOLDOWN"
    done
  done
done
