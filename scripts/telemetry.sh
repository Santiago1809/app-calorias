#!/usr/bin/env bash
# Gestor manual del recolector de telemetría y su túnel rápido de Cloudflare.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
COLLECTOR="$REPO_ROOT/tools/telemetry-collector/collector.py"
PYTHON="${PYTHON:-python3}"
PORT="${TELEMETRY_PORT:-7878}"

DATA_DIR="${XDG_DATA_HOME:-$HOME/.local/share}/soma-telemetry"
CONFIG_DIR="${XDG_CONFIG_HOME:-$HOME/.config}/soma-telemetry"
STATE_DIR="${XDG_STATE_HOME:-$HOME/.local/state}/soma-telemetry"

TOKEN_FILE="$CONFIG_DIR/token"
PID_FILE="$STATE_DIR/collector.pid"
LOG_FILE="$STATE_DIR/collector.log"
TUNNEL_PID_FILE="$STATE_DIR/tunnel.pid"
TUNNEL_LOG="$STATE_DIR/tunnel.log"
URL_FILE="$STATE_DIR/public_url"
BIN_DIR="$DATA_DIR/bin"
TUNNEL_BIN="$BIN_DIR/cloudflared"
VERSION_FILE="$BIN_DIR/cloudflared.version"

ensure_state_dir() {
  umask 077
  mkdir -p "$STATE_DIR"
  chmod 700 "$STATE_DIR"
}

pid_alive() {
  local file="$1"
  [ -f "$file" ] || return 1
  local pid
  pid="$(cat "$file" 2>/dev/null || true)"
  [[ "$pid" =~ ^[0-9]+$ ]] || return 1
  kill -0 "$pid" 2>/dev/null
}

collector_running() {
  pid_alive "$PID_FILE"
}

tunnel_running() {
  pid_alive "$TUNNEL_PID_FILE"
}

stop_pid_file() {
  local file="$1"
  if ! pid_alive "$file"; then
    rm -f "$file"
    return 1
  fi
  local pid
  pid="$(cat "$file")"
  kill "$pid" 2>/dev/null || true
  for _ in $(seq 1 50); do
    if ! kill -0 "$pid" 2>/dev/null; then
      break
    fi
    sleep 0.1
  done
  if kill -0 "$pid" 2>/dev/null; then
    kill -9 "$pid" 2>/dev/null || true
  fi
  rm -f "$file"
  return 0
}

sanitize_log() {
  local file="$1"
  [ -f "$file" ] || return 0
  sed -E \
    -e 's/AIza[0-9A-Za-z_-]{20,}/[REDACTADO]/g' \
    -e 's/AQ\.[A-Za-z0-9_-]{20,}/[REDACTADO]/g' \
    -e 's/key=[^&[:space:]"]+/[REDACTADO]/g' \
    -e 's/Bearer[[:space:]]+[A-Za-z0-9._-]{16,}/[REDACTADO]/g' \
    "$file" | tail -n 20
}

extract_url_from_log() {
  local file="$1"
  [ -f "$file" ] || return 1
  "$PYTHON" "$COLLECTOR" extract-url "$file" 2>/dev/null || return 1
}

wait_collector_health() {
  local attempts=50
  for _ in $(seq 1 "$attempts"); do
    if curl -fsS --max-time 1 "http://127.0.0.1:$PORT/health" >/dev/null 2>&1; then
      return 0
    fi
    sleep 0.1
  done
  return 1
}

cmd_install_tunnel() {
  local os arch asset
  os="$(uname -s)"
  if [ "$os" != "Linux" ]; then
    echo "Error: install-tunnel solo admite Linux (detectado: $os)." >&2
    return 1
  fi
  case "$(uname -m)" in
    x86_64 | amd64) arch="amd64" ;;
    aarch64 | arm64) arch="arm64" ;;
    *)
      echo "Error: arquitectura no soportada ($(uname -m)); solo amd64 y arm64." >&2
      return 1
      ;;
  esac
  asset="cloudflared-linux-$arch"

  local tmpdir
  tmpdir="$(mktemp -d)"
  # shellcheck disable=SC2064
  trap "rm -rf '$tmpdir'" RETURN

  local api_file="$tmpdir/release.json"
  if ! curl -fsSL --max-time 30 \
    -H "Accept: application/vnd.github+json" \
    -o "$api_file" \
    "https://api.github.com/repos/cloudflare/cloudflared/releases/latest"; then
    echo "Error: no se pudo consultar la API de releases de cloudflared." >&2
    return 1
  fi

  local info url digest tag hex
  info="$("$PYTHON" - "$api_file" "$asset" <<'PY'
import json, sys
with open(sys.argv[1], "r", encoding="utf-8") as handle:
    data = json.load(handle)
asset_name = sys.argv[2]
for asset in data.get("assets", []):
    if asset.get("name") == asset_name:
        print("\t".join([
            asset.get("browser_download_url") or "",
            asset.get("digest") or "",
            data.get("tag_name") or "",
        ]))
        break
PY
)"
  if [ -z "$info" ]; then
    echo "Error: el release no contiene el asset $asset." >&2
    return 1
  fi
  IFS=$'\t' read -r url digest tag <<<"$info"
  if [ -z "$url" ]; then
    echo "Error: el asset $asset no tiene URL de descarga." >&2
    return 1
  fi
  if [[ "$digest" != sha256:* ]]; then
    echo "Error: GitHub no publica un digest sha256 para $asset; se aborta para no instalar sin verificar." >&2
    return 1
  fi
  hex="${digest#sha256:}"
  if [[ ! "$hex" =~ ^[0-9a-fA-F]{64}$ ]]; then
    echo "Error: digest sha256 con formato inválido para $asset." >&2
    return 1
  fi
  hex="$(printf '%s' "$hex" | tr 'A-F' 'a-f')"

  ensure_state_dir
  umask 077
  mkdir -p "$BIN_DIR"
  chmod 700 "$BIN_DIR"

  if [ -x "$TUNNEL_BIN" ]; then
    local current
    current="$(sha256sum "$TUNNEL_BIN" | awk '{print $1}')"
    if [ "$current" = "$hex" ]; then
      printf '%s\n' "$tag" > "$VERSION_FILE"
      chmod 600 "$VERSION_FILE"
      echo "cloudflared $tag ya está instalado y su sha256 coincide con el de GitHub."
      return 0
    fi
  fi

  local downloaded="$tmpdir/cloudflared"
  echo "Descargando cloudflared $tag ($asset)..."
  if ! curl -fsSL --max-time 120 -o "$downloaded" "$url"; then
    echo "Error: falló la descarga de $url." >&2
    return 1
  fi
  local actual
  actual="$(sha256sum "$downloaded" | awk '{print $1}')"
  if [ "$actual" != "$hex" ]; then
    echo "Error: el sha256 descargado ($actual) no coincide con el de GitHub ($hex); no se instala." >&2
    return 1
  fi
  chmod 755 "$downloaded"
  mv -f "$downloaded" "$TUNNEL_BIN"
  chmod 755 "$TUNNEL_BIN"
  printf '%s\n' "$tag" > "$VERSION_FILE"
  chmod 600 "$VERSION_FILE"
  echo "cloudflared $tag instalado en $TUNNEL_BIN (sha256 verificado)."
}

start_collector() {
  if collector_running; then
    echo "El recolector ya está corriendo (PID $(cat "$PID_FILE"))."
    return 0
  fi
  rm -f "$PID_FILE"
  ensure_state_dir
  umask 077
  "$PYTHON" "$COLLECTOR" token >/dev/null
  nohup "$PYTHON" "$COLLECTOR" serve --port "$PORT" >"$LOG_FILE" 2>&1 &
  local pid=$!
  printf '%s\n' "$pid" > "$PID_FILE"
  chmod 600 "$PID_FILE"
  if ! wait_collector_health; then
    if ! kill -0 "$pid" 2>/dev/null; then
      echo "Error: el recolector terminó al arrancar. Últimas líneas del log:" >&2
      sanitize_log "$LOG_FILE" >&2
      rm -f "$PID_FILE"
      return 1
    fi
    echo "Error: el recolector no respondió a tiempo. Últimas líneas del log:" >&2
    sanitize_log "$LOG_FILE" >&2
    stop_pid_file "$PID_FILE" >/dev/null 2>&1 || true
    return 1
  fi
  echo "Recolector iniciado (PID $pid) en http://127.0.0.1:$PORT"
  return 0
}

start_tunnel() {
  if tunnel_running; then
    echo "El túnel ya está corriendo (PID $(cat "$TUNNEL_PID_FILE"))."
    return 0
  fi
  rm -f "$TUNNEL_PID_FILE" "$URL_FILE"
  if [ ! -x "$TUNNEL_BIN" ]; then
    echo "cloudflared no está instalado; ejecutando install-tunnel..."
    cmd_install_tunnel
  fi
  ensure_state_dir
  umask 077
  : > "$TUNNEL_LOG"
  chmod 600 "$TUNNEL_LOG"
  nohup "$TUNNEL_BIN" tunnel --url "http://127.0.0.1:$PORT" --no-autoupdate >>"$TUNNEL_LOG" 2>&1 &
  local pid=$!
  printf '%s\n' "$pid" > "$TUNNEL_PID_FILE"
  chmod 600 "$TUNNEL_PID_FILE"
  local url=""
  for _ in $(seq 1 150); do
    if ! kill -0 "$pid" 2>/dev/null; then
      break
    fi
    url="$(extract_url_from_log "$TUNNEL_LOG" || true)"
    if [ -n "$url" ]; then
      break
    fi
    sleep 0.2
  done
  if [ -z "$url" ] || ! kill -0 "$pid" 2>/dev/null; then
    echo "Error: no se obtuvo la URL pública del túnel en 30 s. Últimas líneas del log (saneadas):" >&2
    sanitize_log "$TUNNEL_LOG" >&2
    stop_pid_file "$TUNNEL_PID_FILE" >/dev/null 2>&1 || true
    rm -f "$URL_FILE"
    return 1
  fi
  printf '%s\n' "$url" > "$URL_FILE"
  chmod 600 "$URL_FILE"
  echo "Túnel iniciado (PID $pid): $url"
  return 0
}

cmd_start() {
  local started_collector=0
  if ! collector_running; then
    started_collector=1
  fi
  start_collector
  if ! start_tunnel; then
    # Si el túnel falla, no dejamos el recolector a medias si lo arrancamos aquí.
    if [ "$started_collector" -eq 1 ] && collector_running; then
      stop_pid_file "$PID_FILE" >/dev/null 2>&1 || true
      echo "Recolector detenido tras el fallo del túnel." >&2
    fi
    return 1
  fi
  echo "Listo. Usa 'scripts/telemetry.sh token' para obtener URL y token."
}

cmd_stop() {
  local stopped=0
  if stop_pid_file "$TUNNEL_PID_FILE"; then
    echo "Túnel detenido."
    stopped=1
  fi
  rm -f "$URL_FILE"
  if stop_pid_file "$PID_FILE"; then
    echo "Recolector detenido."
    stopped=1
  fi
  if [ "$stopped" -eq 0 ]; then
    echo "No hay nada corriendo."
  fi
  return 0
}

cmd_status() {
  if collector_running; then
    echo "Recolector: corriendo (PID $(cat "$PID_FILE"))"
  else
    echo "Recolector: detenido"
  fi
  echo "Dirección local: http://127.0.0.1:$PORT"
  if tunnel_running; then
    echo "Túnel: corriendo (PID $(cat "$TUNNEL_PID_FILE"))"
  else
    echo "Túnel: detenido o caído (no hay reinicio automático)"
  fi
  if [ -f "$URL_FILE" ]; then
    echo "URL pública: $(cat "$URL_FILE")"
  else
    echo "URL pública: (ninguna)"
  fi
  local today count
  today="$(date -u +%Y%m%d)"
  if [ -f "$DATA_DIR/events-$today.jsonl" ]; then
    count="$(wc -l < "$DATA_DIR/events-$today.jsonl" | tr -d ' ')"
  else
    count=0
  fi
  echo "Eventos hoy: $count"
  if collector_running; then
    local health
    health="$(curl -fsS --max-time 2 "http://127.0.0.1:$PORT/health" 2>/dev/null || true)"
    echo "Salud local: ${health:-sin respuesta}"
  fi
  return 0
}

cmd_url() {
  if ! tunnel_running; then
    echo "Error: el túnel no está corriendo." >&2
    return 1
  fi
  if [ ! -s "$URL_FILE" ]; then
    echo "Error: no hay URL pública guardada." >&2
    return 1
  fi
  cat "$URL_FILE"
}

cmd_tail() {
  local n=20 follow=0
  while [ $# -gt 0 ]; do
    case "$1" in
      -f) follow=1 ;;
      *)
        if [[ "$1" =~ ^[0-9]+$ ]]; then
          n="$1"
        else
          echo "Uso: telemetry.sh tail [N] [-f]" >&2
          return 2
        fi
        ;;
    esac
    shift
  done
  local file
  file="$(ls -1t "$DATA_DIR"/events-*.jsonl 2>/dev/null | head -n 1 || true)"
  if [ -z "$file" ] || [ ! -f "$file" ]; then
    echo "No hay eventos todavía."
    return 0
  fi
  if command -v jq >/dev/null 2>&1; then
    if [ "$follow" -eq 1 ]; then
      tail -n "$n" -f "$file" | jq -c --unbuffered .
    else
      tail -n "$n" "$file" | jq -c .
    fi
  else
    if [ "$follow" -eq 1 ]; then
      tail -n "$n" -f "$file"
    else
      tail -n "$n" "$file"
    fi
  fi
}

cmd_token() {
  local token url=""
  token="$("$PYTHON" "$COLLECTOR" token)"
  if tunnel_running && [ -s "$URL_FILE" ]; then
    url="$(cat "$URL_FILE")"
  fi
  echo "AVISO: la URL y el token son secretos. No los compartas ni los publiques (el repositorio y los APK son públicos)."
  echo "Token: $token"
  if [ -n "$url" ]; then
    echo "URL: $url"
  else
    echo "URL: (túnel no iniciado; ejecuta 'scripts/telemetry.sh start')"
  fi
  echo "Pega ambos en la app: Ajustes > Diagnóstico."
}

cmd_prune() {
  "$PYTHON" "$COLLECTOR" prune --data-dir "$DATA_DIR"
}

usage() {
  cat <<'EOF'
Uso: scripts/telemetry.sh <comando>
  start           Arranca recolector y túnel (instala cloudflared si falta)
  stop            Detiene el túnel y el recolector
  status          Estado del recolector, túnel, URL pública y eventos de hoy
  url             Imprime la URL pública vigente
  token           Imprime token y URL (secretos)
  tail [N] [-f]   Muestra los últimos N eventos (por defecto 20) o los sigue
  prune           Borra archivos de eventos con más de 14 días
  install-tunnel  Instala/verifica cloudflared (sha256 de GitHub, sin sudo)
EOF
}

main() {
  local command="${1:-}"
  shift || true
  case "$command" in
    start) cmd_start "$@" ;;
    stop) cmd_stop "$@" ;;
    status) cmd_status "$@" ;;
    url) cmd_url "$@" ;;
    token) cmd_token "$@" ;;
    tail) cmd_tail "$@" ;;
    prune) cmd_prune "$@" ;;
    install-tunnel) cmd_install_tunnel "$@" ;;
    "" | -h | --help | help) usage ;;
    *)
      echo "Comando desconocido: $command" >&2
      usage >&2
      return 2
      ;;
  esac
}

main "$@"
