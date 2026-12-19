#!/usr/bin/env bash
# Prueba interactiva de dictado para whisper.cpp: graba las 5 frases con el
# micrófono del PC (16 kHz mono s16 -> WAV), las transcribe en el teléfono con
# whisper-bench.sh y muestra la coincidencia de palabras por modelo.
# Experimento de medición: no toca la app.
#
# Uso:
#   scripts/whisper-record-test.sh
# Variables:
#   SERIAL            serial adb (por defecto R58RA315STM, Galaxy A12)
#   BENCH_ROOT        carpeta de trabajo (defecto ~/.cache/soma-whisper-bench)
#   SOURCE            fuente de entrada (defecto la predeterminada de PipeWire)
#   SOMA_RECORD_DRY=1 no graba ni usa el teléfono: importa los WAV existentes
#                     en audio/ y compara con el último results-*.txt
set -uo pipefail
export LC_ALL=C

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
SERIAL="${SERIAL:-R58RA315STM}"
BENCH_ROOT="${BENCH_ROOT:-$HOME/.cache/soma-whisper-bench}"
AUDIO="$BENCH_ROOT/audio"
FRASES="$BENCH_ROOT/frases.txt"
BENCH_SCRIPT="$SCRIPT_DIR/whisper-bench.sh"
DRY="${SOMA_RECORD_DRY:-0}"
MAX_SEG=30

# --- 1. Comprobar artefactos ------------------------------------------------
faltan=0
for f in "$FRASES" "$BENCH_ROOT/bin/whisper-cli" \
         "$BENCH_ROOT/models/ggml-tiny-q5_1.bin" \
         "$BENCH_ROOT/models/ggml-base-q5_1.bin" \
         "$BENCH_ROOT/models/ggml-small-q5_1.bin" \
         "$BENCH_SCRIPT"; do
  if [ ! -f "$f" ]; then echo "Falta artefacto: $f" >&2; faltan=1; fi
done
if [ ! -d "$AUDIO" ]; then echo "Falta la carpeta: $AUDIO" >&2; faltan=1; fi
if [ "$faltan" -ne 0 ]; then
  echo "Prepara los artefactos en $BENCH_ROOT (ver informe de T35) y reintenta." >&2
  exit 2
fi

# --- 2. Comprobar teléfono (salvo en DRY) -----------------------------------
if [ "$DRY" != "1" ]; then
  estado="$(adb -s "$SERIAL" get-state 2>/dev/null || true)"
  if [ "$estado" != "device" ]; then
    echo "Teléfono $SERIAL no disponible (estado: ${estado:-no aparece en adb})." >&2
    echo "Conecta el Galaxy A12 por USB, activa Depuración USB, acepta el diálogo" >&2
    echo "en el teléfono y verifica con: adb devices   (debe decir '$SERIAL  device')." >&2
    exit 3
  fi
fi

# --- 3. Comprobar micrófono (salvo en DRY) ----------------------------------
if [ "$DRY" != "1" ]; then
  if ! command -v pactl >/dev/null 2>&1; then
    echo "No hay micrófono utilizable: falta pactl (PipeWire/PulseAudio)." >&2
    exit 4
  fi
  fuentes="$(pactl list short sources 2>/dev/null | awk '$2 !~ /\.monitor$/ {print $1 "\t" $2}')"
  if [ -z "$fuentes" ]; then
    echo "No hay micrófono: pactl no lista ninguna fuente de entrada." >&2
    echo "Revisa el micrófono y el servidor de audio (pactl list short sources)." >&2
    exit 4
  fi
  echo "Fuentes de entrada:"
  echo "$fuentes" | awk -F'\t' '{printf "  %s  %s\n", $1, $2}'
  if [ -n "${SOURCE:-}" ]; then
    if ! echo "$fuentes" | awk -F'\t' -v s="$SOURCE" '$2==s {ok=1} END {exit !ok}'; then
      echo "La fuente SOURCE='$SOURCE' no está entre las entradas disponibles." >&2
      exit 4
    fi
  else
    SOURCE="$(pactl get-default-source 2>/dev/null || true)"
    if [ -z "$SOURCE" ] || echo "$SOURCE" | grep -q '\.monitor$'; then
      SOURCE="$(echo "$fuentes" | head -1 | cut -f2)"
    fi
  fi
  echo "Usando fuente: $SOURCE"
  echo
fi

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

grabar() {
  local out="$1" pid="" log="$TMP/rec.log"
  rm -f "$out"
  if command -v pw-record >/dev/null 2>&1; then
    pw-record --rate 16000 --channels 1 --format s16 --target "$SOURCE" "$out" 2>"$log" &
    pid=$!
    sleep 0.4
    if ! kill -0 "$pid" 2>/dev/null; then
      wait "$pid" 2>/dev/null || true
      pid=""
    fi
  fi
  if [ -z "$pid" ]; then
    if ! command -v ffmpeg >/dev/null 2>&1; then
      echo "No se pudo grabar: pw-record falló y no hay ffmpeg." >&2
      return 1
    fi
    ffmpeg -hide_banner -loglevel error -y -f pulse -i "$SOURCE" \
      -ar 16000 -ac 1 -c:a pcm_s16le "$out" 2>"$log" &
    pid=$!
    sleep 0.4
    if ! kill -0 "$pid" 2>/dev/null; then
      echo "No se pudo grabar con el micrófono (ver abajo)." >&2
      cat "$log" >&2
      return 1
    fi
  fi
  # Enter detiene; si no llega, se corta a los MAX_SEG segundos.
  read -r -t "$MAX_SEG" _ || true
  kill -INT "$pid" 2>/dev/null || true
  wait "$pid" 2>/dev/null || true
  if [ ! -s "$out" ]; then
    echo "La grabación quedó vacía (¿micrófono en uso o silenciado?)." >&2
    cat "$log" >&2
    return 1
  fi
  return 0
}

analizar_audio() {
  local f="$1" info dur peak
  dur="$(ffprobe -v error -show_entries format=duration -of default=nw=1:nk=1 "$f" 2>/dev/null || echo '?')"
  info="$(ffmpeg -hide_banner -i "$f" -af volumedetect -f null - 2>&1 || true)"
  peak="$(echo "$info" | sed -nE 's/.*max_volume: *(-?[0-9.]+) *dB.*/\1/p' | head -1)"
  echo "Duración: ${dur%s} s | pico: ${peak:-?} dB"
  if [ -n "$peak" ]; then
    if awk -v p="$peak" 'BEGIN {exit !(p < -45)}'; then
      echo "  AVISO: audio casi silencio (pico < -45 dB); revisa el micrófono."
    elif awk -v p="$peak" 'BEGIN {exit !(p >= -1)}'; then
      echo "  AVISO: audio saturado (pico >= -1 dB); baja el volumen o aléjate."
    fi
  fi
}

# --- 4. Grabar cada frase ----------------------------------------------------
mapfile -t LINEAS < <(grep -v '^[[:space:]]*$' "$FRASES")
total="${#LINEAS[@]}"
if [ "$total" -eq 0 ]; then
  echo "No hay frases en $FRASES." >&2
  exit 2
fi
if [ "$DRY" != "1" ] && [ "$total" -ne 5 ]; then
  echo "Aviso: $FRASES tiene $total frases (se esperaban 5)." >&2
fi

if [ "$DRY" = "1" ]; then
  echo "Modo DRY: no se graba ni se usa el teléfono; se usan los WAV existentes en $AUDIO."
else
  for ((i = 0; i < total; i++)); do
    n=$((i + 1))
    out="$AUDIO/frase$n.wav"
    while true; do
      echo
      echo "================================================================"
      echo "  FRASE $n de $total"
      echo "================================================================"
      echo
      echo "   ${LINEAS[$i]}"
      echo
      echo "================================================================"
      read -r -p "Enter para empezar a grabar (máx. $MAX_SEG s)… " _
      echo "Grabando… pulsa Enter para detener."
      if ! grabar "$out"; then
        read -r -p "Fallo al grabar. ¿Reintentar? [S/n] " r
        [ "${r,,}" = "n" ] && exit 1
        continue
      fi
      analizar_audio "$out"
      if command -v paplay >/dev/null 2>&1 || command -v aplay >/dev/null 2>&1; then
        read -r -p "¿Escuchar? [s/N] " r
        if [ "${r,,}" = "s" ]; then
          if command -v paplay >/dev/null 2>&1; then paplay "$out"; else aplay -q "$out"; fi
        fi
      fi
      read -r -p "¿Repetir? [s/N] " r
      [ "${r,,}" = "s" ] || break
    done
  done

  # --- 5. Elegir modelos y transcribir en el teléfono ----------------------
  read -r -p "Modelos a probar (tiny,base,small) [tiny,base]: " resp
  resp="${resp:-tiny,base}"
  modelos=""
  IFS=',' read -r -a pedidos <<< "$resp"
  for m in "${pedidos[@]}"; do
    m="$(echo "$m" | tr -d '[:space:]')"
    case "$m" in
      tiny|base|small) modelos="${modelos:+$modelos,}ggml-$m-q5_1.bin" ;;
      *) echo "Modelo desconocido: '$m' (usa tiny, base o small)." >&2; exit 2 ;;
    esac
  done

  echo
  echo "Transcribiendo en el teléfono ($modelos)…"
  BENCH_WAVS='frase*.wav' BENCH_HILOS=4 BENCH_MODELOS="$modelos" \
    bash "$BENCH_SCRIPT" | tee "$TMP/bench.out"
  rc="${PIPESTATUS[0]}"
  if [ "$rc" -ne 0 ]; then
    echo "whisper-bench.sh falló con código $rc; no se puede comparar." >&2
    exit "$rc"
  fi
  RESULTS="$(sed -nE 's/^Resultados guardados en: (.*)$/\1/p' "$TMP/bench.out" | tail -1)"
  if [ -z "$RESULTS" ] || [ ! -f "$RESULTS" ]; then
    RESULTS="$(ls -t "$BENCH_ROOT"/results-*.txt 2>/dev/null | head -1)"
  fi
fi

if [ "$DRY" = "1" ]; then
  RESULTS="$(ls "$BENCH_ROOT"/results-*.txt 2>/dev/null | sort | tail -1)"
  if [ -z "$RESULTS" ]; then
    echo "DRY: no hay results-*.txt en $BENCH_ROOT para comparar." >&2
    exit 2
  fi
fi
if [ -z "${RESULTS:-}" ] || [ ! -f "$RESULTS" ]; then
  echo "No se encontró el archivo de resultados del benchmark." >&2
  exit 2
fi

# --- 6. Comparar y mostrar tabla --------------------------------------------
FECHA="$(date +%Y%m%d-%H%M%S)"
LIVE="$BENCH_ROOT/live-$FECHA.txt"

cat > "$TMP/comparar.py" <<'PY'
import sys, re, unicodedata

frases_path, resultados_path = sys.argv[1], sys.argv[2]

def norm(s):
    s = unicodedata.normalize('NFD', s.lower())
    s = ''.join(c for c in s if unicodedata.category(c) != 'Mn')
    s = re.sub(r'[^a-z0-9 ]+', ' ', s)
    return s.split()

def edit_dist(a, b):
    prev = list(range(len(b) + 1))
    for i, wa in enumerate(a, 1):
        cur = [i]
        for j, wb in enumerate(b, 1):
            cur.append(min(prev[j] + 1, cur[j-1] + 1, prev[j-1] + (wa != wb)))
        prev = cur
    return prev[-1]

frases = [l.rstrip('\n') for l in open(frases_path, encoding='utf-8') if l.strip()]
res = {}
row_re = re.compile(r'^(\S+)\s+(\S+)\s+(\d+)\s+([0-9.]+)\s+(\S+)\s+(\S+)\s+(\S+)\s+(\S+)\s+(\S+)\s+(.*)$')
for l in open(resultados_path, encoding='utf-8'):
    m = row_re.match(l.rstrip('\n'))
    if not m:
        continue
    wav, modelo, hilos, dur, carga, encode, total, rtf, pico, texto = m.groups()
    res.setdefault((wav, modelo), (texto.strip(), total))

out = []
out.append("Tabla de coincidencia (palabras normalizadas: sin tildes, minúsculas, sin puntuación)")
out.append("")
filas = 0
for i, frase in enumerate(frases, 1):
    wav = f"frase{i}.wav"
    puestos = sorted({m for (w, m) in res if w == wav})
    if not puestos:
        continue
    out.append(f"Frase {i}: {frase}")
    out.append(f"{'modelo':<24} {'coincid%':>8} {'WER%':>7} {'tiempo(s)':>10}  transcrito")
    out.append("-" * 100)
    ref = norm(frase)
    for modelo in puestos:
        texto, total = res[(wav, modelo)]
        dist = edit_dist(ref, norm(texto))
        wer = (dist / len(ref) * 100) if ref else 0.0
        coinc = max(0.0, 100.0 - wer)
        try:
            seg = f"{float(total)/1000:.2f}"
        except ValueError:
            seg = "n/d"
        out.append(f"{modelo:<24} {coinc:7.1f}% {wer:6.1f}% {seg:>10}  {texto}")
        filas += 1
    out.append("")
if filas == 0:
    out.append("(sin filas de resultados para las frases grabadas)")
print("\n".join(out))
PY

python3 "$TMP/comparar.py" "$FRASES" "$RESULTS" | tee "$LIVE"
echo
echo "Guardado en: $LIVE"
