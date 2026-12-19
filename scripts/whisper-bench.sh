#!/usr/bin/env bash
# Benchmark de whisper.cpp en el teléfono (arm64 Android) para elegir modelo.
# Experimento de medición: no toca la app. Requisitos y artefactos en
# ~/.cache/soma-whisper-bench/ (ver README/informe de T35).
#
# Uso:
#   scripts/whisper-bench.sh
# Variables:
#   SERIAL            serial adb (por defecto R58RA315STM, Galaxy A12)
#   WHISPER_BINARIO   binario a medir: whisper-cli (defecto) o whisper-cli-dotprod
#   COOLDOWN          segundos de enfriamiento entre corridas (defecto 10)
#   BENCH_ROOT        carpeta de trabajo local (defecto ~/.cache/soma-whisper-bench)
#   BENCH_MODELOS     modelos separados por comas (defecto los tres)
#   BENCH_HILOS       hilos separados por comas (defecto 4,8)
#   BENCH_WAVS        patrón glob en audio/ (defecto *.wav)
set -uo pipefail
export LC_ALL=C

SERIAL="${SERIAL:-R58RA315STM}"
BENCH_ROOT="${BENCH_ROOT:-$HOME/.cache/soma-whisper-bench}"
DEVICE_DIR="/data/local/tmp/whisper-bench"
# whisper-cli-dotprod usa instrucciones dotprod y muere con SIGILL (código 132) en el
# Galaxy A12 (Exynos 850, Cortex-A55 sin dotprod): el genérico es el seguro por defecto.
BINARIO="${WHISPER_BINARIO:-whisper-cli}"
COOLDOWN="${COOLDOWN:-10}"

split_csv() {
  local csv="$1" out=() x
  IFS=',' read -r -a out <<< "$csv"
  for x in "${out[@]}"; do printf '%s\n' "$x"; done
}
mapfile -t MODELOS < <(split_csv "${BENCH_MODELOS:-ggml-tiny-q5_1.bin,ggml-base-q5_1.bin,ggml-small-q5_1.bin}")
mapfile -t HILOS < <(split_csv "${BENCH_HILOS:-4,8}")
WAV_PATRON="${BENCH_WAVS:-*.wav}"

adbd() { adb -s "$SERIAL" "$@"; }

# --- 1. Comprobar teléfono -------------------------------------------------
estado="$(adb devices 2>/dev/null | awk -v s="$SERIAL" '$1==s {print $2}')"
if [ "$estado" != "device" ]; then
  echo "Teléfono $SERIAL no disponible (estado: ${estado:-no aparece en adb devices})." >&2
  echo "Qué hacer:" >&2
  echo "  1) Conecta el Galaxy A12 (SM-A127M) por USB." >&2
  echo "  2) Activa Depuración USB y acepta «Permitir depuración USB» en el teléfono." >&2
  echo "  3) Verifica con: adb devices   (debe decir '$SERIAL  device')." >&2
  echo "     Si aparece 'unauthorized', acepta el diálogo; si 'offline', desconecta y reconecta." >&2
  echo "  4) Vuelve a correr: scripts/whisper-bench.sh" >&2
  exit 3
fi

# --- 2. Comprobar artefactos locales ---------------------------------------
faltan=0
if [ ! -f "$BENCH_ROOT/bin/$BINARIO" ]; then echo "Falta: $BENCH_ROOT/bin/$BINARIO" >&2; faltan=1; fi
for m in "${MODELOS[@]}"; do
  f="$BENCH_ROOT/models/$m"
  if [ ! -f "$f" ]; then echo "Falta: $f" >&2; faltan=1; fi
done
shopt -s nullglob
WAVS=("$BENCH_ROOT"/audio/$WAV_PATRON)
if [ "${#WAVS[@]}" -eq 0 ]; then
  echo "No hay WAV en $BENCH_ROOT/audio/ con el patrón '$WAV_PATRON' (mínimo jfk.wav; añade tus grabaciones)." >&2
  faltan=1
fi
if [ "$faltan" -ne 0 ]; then exit 2; fi

fecha="$(date +%Y%m%d-%H%M%S)"
RESULTS="$BENCH_ROOT/results-$fecha.txt"
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# --- 3. Script auxiliar que corre una medición en el teléfono --------------
cat > "$TMP/run-one.sh" <<'EOS'
#!/system/bin/sh
# Uso: run-one.sh <binario> <modelo> <wav> <hilos> <prefijo>
BIN="$1"; MODEL="$2"; WAV="$3"; TH="$4"; PREFIX="$5"
cd /data/local/tmp/whisper-bench || exit 2
./"$BIN" -m "$MODEL" -f "$WAV" -l es -t "$TH" -nt > "$PREFIX.out" 2> "$PREFIX.err" &
p=$!
peak=0
while kill -0 "$p" 2>/dev/null; do
  for d in /proc/[0-9]*; do
    [ -r "$d/comm" ] || continue
    c="$(cat "$d/comm" 2>/dev/null)"
    case "$c" in
      whisper-cli*)
        v="$(awk '/VmHWM/{print $2}' "$d/status" 2>/dev/null)"
        if [ -n "$v" ] && [ "$v" -gt "$peak" ]; then peak="$v"; fi
        ;;
    esac
  done
  sleep 0.1
done
wait "$p"
echo "$?" > "$PREFIX.rc"
echo "$peak" > "$PREFIX.mem"
EOS
adb push "$TMP/run-one.sh" "$DEVICE_DIR/run-one.sh" >/dev/null

# --- 4. Subir binario, modelos y wavs (modelos solo si cambia el tamaño) ----
adbd shell "mkdir -p '$DEVICE_DIR'"

subir_si_cambia() {
  local local_f="$1" remoto="$2"
  local lsize rsize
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
for m in "${MODELOS[@]}"; do
  subir_si_cambia "$BENCH_ROOT/models/$m" "$DEVICE_DIR/$m"
done
for w in "${WAVS[@]}"; do
  subir_si_cambia "$w" "$DEVICE_DIR/$(basename "$w")"
done

# --- 5. Utilidades de temperatura (sin root; si no se puede, se omite) ------
leer_temp() {
  adbd shell 'for z in /sys/class/thermal/thermal_zone*/temp; do cat "$z" 2>/dev/null; echo; done' 2>/dev/null \
    | tr -d '\r' | awk 'NF && $1+0 > max {max=$1+0} END {if (max>0) printf "%.1f", max/1000}'
}

# --- 6. Correr mediciones ----------------------------------------------------
{
  echo "Benchmark whisper.cpp arm64 Android — $fecha"
  echo "Teléfono: $SERIAL | binario: $BINARIO | hilos: ${HILOS[*]} | cooldown: ${COOLDOWN}s"
  echo
  printf '%-16s %-22s %5s %7s %10s %10s %12s %8s %9s  %s\n' \
    "audio" "modelo" "hilos" "dur(s)" "carga(ms)" "encode(ms)" "total(ms)" "RTF" "pico(MB)" "texto"
  echo "------------------------------------------------------------------------------------------------------------------------------------------------"
} | tee "$RESULTS"

for wav_path in "${WAVS[@]}"; do
  wav="$(basename "$wav_path")"
  dur="$(ffprobe -v error -show_entries format=duration -of default=nw=1:nk=1 "$wav_path")"
  for m in "${MODELOS[@]}"; do
    for t in "${HILOS[@]}"; do
      pref="r"
      temp_antes="$(leer_temp || true)"
      adbd shell "cd '$DEVICE_DIR' && sh run-one.sh '$BINARIO' '$m' '$wav' '$t' '$pref'" >/dev/null 2>&1
      rc="$(adbd shell "cat '$DEVICE_DIR/$pref.rc' 2>/dev/null" | tr -d '\r\n')"
      pico_kb="$(adbd shell "cat '$DEVICE_DIR/$pref.mem' 2>/dev/null" | tr -d '\r\n')"
      adbd shell "cat '$DEVICE_DIR/$pref.err'" 2>/dev/null | tr -d '\r' > "$TMP/err.txt"
      adbd shell "cat '$DEVICE_DIR/$pref.out'" 2>/dev/null | tr -d '\r' > "$TMP/out.txt"
      temp_despues="$(leer_temp || true)"

      carga="$(grep -E 'whisper_print_timings: *load time *=' "$TMP/err.txt" | head -1 | sed -E 's/.*= *([0-9.]+).*/\1/')"
      encode="$(grep -E 'whisper_print_timings: *encode time *=' "$TMP/err.txt" | head -1 | sed -E 's/.*= *([0-9.]+).*/\1/')"
      total="$(grep -E 'whisper_print_timings: *total time *=' "$TMP/err.txt" | head -1 | sed -E 's/.*= *([0-9.]+).*/\1/')"
      texto="$(tr '\n' ' ' < "$TMP/out.txt" | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//; s/[[:space:]]+/ /g')"
      # whisper-cli también puede escribir el texto en stderr si no hay stdout útil
      if [ -z "$texto" ]; then
        texto="$(grep -vE '^(whisper_|ggml_|system_info|main:|whisper-cli:|whisper_model_load|whisper_init|whisper_backend)' "$TMP/err.txt" | tr '\n' ' ' | sed -E 's/^[[:space:]]+//; s/[[:space:]]+$//; s/[[:space:]]+/ /g')"
      fi

      rtf="$(awk -v t="${total:-0}" -v d="$dur" 'BEGIN {if (d+0>0) printf "%.2f", (t/1000)/d; else print "n/d"}')"
      pico_mb="$(awk -v k="${pico_kb:-0}" 'BEGIN {if (k+0>0) printf "%.1f", k/1024; else print "n/d"}')"
      temp="n/d"
      if [ -n "${temp_antes:-}" ] && [ -n "${temp_despues:-}" ]; then
        temp="${temp_antes}->${temp_despues}C"
      fi

      linea="$(printf '%-16s %-22s %5s %7.2f %10s %10s %12s %8s %9s  %s' \
        "$wav" "$m" "$t" "$dur" "${carga:-n/d}" "${encode:-n/d}" "${total:-n/d}" "$rtf" "$pico_mb" "${texto:-<vacío>}")"
      echo "$linea" | tee -a "$RESULTS"
      if [ "$rc" != "0" ]; then
        echo "  !! whisper-cli terminó con código ${rc:-?} (ver $TMP no disponible tras salir)" | tee -a "$RESULTS"
        tail -3 "$TMP/err.txt" | sed 's/^/     /' | tee -a "$RESULTS"
      fi
      if [ "$temp" != "n/d" ]; then
        echo "  temp: $temp" | tee -a "$RESULTS"
      fi
      adbd shell "rm -f '$DEVICE_DIR/$pref.out' '$DEVICE_DIR/$pref.err' '$DEVICE_DIR/$pref.rc' '$DEVICE_DIR/$pref.mem'"
      sleep "$COOLDOWN"
    done
  done
done

echo
echo "Resultados guardados en: $RESULTS"
echo "También quedaron en el teléfono (puedes borrar con: adb shell rm -rf $DEVICE_DIR):"
echo "  binario, modelos y wavs en $DEVICE_DIR"
