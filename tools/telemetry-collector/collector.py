#!/usr/bin/env python3
"""Recolector local de telemetría de Soma (solo librería estándar).

Escucha únicamente en las direcciones indicadas (Tailscale y 127.0.0.1 por
defecto), nunca en 0.0.0.0 ni ::. Guarda eventos JSONL por día con permisos
0600 y redacta secretos como segunda barrera antes de escribir.
"""

import argparse
import hmac
import ipaddress
import json
import os
import re
import secrets
import sys
import threading
import time
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit

MAX_BODY_BYTES = 1024 * 1024
MAX_EVENTS_PER_REQUEST = 200
MAX_STRING_LENGTH = 100_000
DEFAULT_PORT = 7878
DEFAULT_MAX_BYTES = 500 * 1024 * 1024
RETENTION_DAYS = 14
AUTH_DELAY_SECONDS = 0.1
AUTH_MAX_FAILURES = 5
AUTH_FAILURE_WINDOW = 60.0
AUTH_BLOCK_SECONDS = 900.0
RATE_LIMIT_PER_MINUTE = 30
READ_TIMEOUT_SECONDS = 10.0
ALLOWED_BINDS = {"127.0.0.1", "::1"}
LOOPBACK_PEERS = {"127.0.0.1", "::1"}

TUNNEL_URL_RE = re.compile(r"https://[a-z0-9-]+\.trycloudflare\.com")
TRYCLOUDFLARE_HOST_RE = re.compile(r"^[a-z0-9-]+\.trycloudflare\.com$")

SECRET_RE = re.compile(
    r"AIza[0-9A-Za-z_-]{20,}"
    r"|AQ\.[A-Za-z0-9_-]{20,}"
    r"|key=[^&\s\"]+"
    r"|Bearer\s+[A-Za-z0-9._-]{16,}"
)

FILE_RE = re.compile(r"^events-(\d{8})\.jsonl$")


def default_data_dir():
    base = os.environ.get("XDG_DATA_HOME") or os.path.join(
        os.path.expanduser("~"), ".local", "share"
    )
    return os.path.join(base, "soma-telemetry")


def default_token_file():
    base = os.environ.get("XDG_CONFIG_HOME") or os.path.join(
        os.path.expanduser("~"), ".config"
    )
    return os.path.join(base, "soma-telemetry", "token")


def ensure_token(token_file):
    """Devuelve el token guardado o lo genera la primera vez (0600)."""
    try:
        with open(token_file, "r", encoding="utf-8") as handle:
            token = handle.read().strip()
        if token:
            return token
    except FileNotFoundError:
        pass
    directory = os.path.dirname(token_file) or "."
    os.makedirs(directory, mode=0o700, exist_ok=True)
    os.chmod(directory, 0o700)
    token = secrets.token_urlsafe(32)
    fd = os.open(token_file, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
    try:
        os.fchmod(fd, 0o600)
        os.write(fd, (token + "\n").encode("ascii"))
    finally:
        os.close(fd)
    return token


def redact_string(value):
    value = SECRET_RE.sub("[REDACTADO]", value)
    if len(value) > MAX_STRING_LENGTH:
        value = value[:MAX_STRING_LENGTH]
    return value


def redact_value(value):
    if isinstance(value, str):
        return redact_string(value)
    if isinstance(value, dict):
        result = {}
        for key, item in value.items():
            new_key = redact_string(key) if isinstance(key, str) else key
            result[new_key] = redact_value(item)
        return result
    if isinstance(value, list):
        return [redact_value(item) for item in value]
    return value


def validate_bind(address):
    clean = (address or "").strip()
    if clean in ("0.0.0.0", "::", "[::]", "::0", "0:0:0:0:0:0:0:0", "*"):
        raise ValueError(
            f"dirección de escucha prohibida: {address!r} (nunca 0.0.0.0 ni ::)"
        )
    if clean not in ALLOWED_BINDS:
        raise ValueError(
            f"dirección de escucha no permitida: {address!r} "
            "(solo 127.0.0.1 o ::1)"
        )
    return clean


def resolve_binds(cli_binds):
    if cli_binds:
        binds = []
        for entry in cli_binds:
            for part in entry.split(","):
                if part.strip():
                    clean = validate_bind(part)
                    if clean not in binds:
                        binds.append(clean)
        if not binds:
            raise ValueError("no se indicó ninguna dirección de escucha")
        return binds
    return ["127.0.0.1"]


def host_allowed(host):
    if not host:
        return False
    value = host.strip().lower()
    if ":" in value:
        name, _, port = value.rpartition(":")
        if not port.isdigit():
            return False
    else:
        name = value
    if name in ("127.0.0.1", "localhost"):
        return True
    return bool(TRYCLOUDFLARE_HOST_RE.match(name))


def resolve_client_ip(peer_ip, forwarded_header):
    """Usa CF-Connecting-IP solo si la conexión viene del túnel local."""
    if peer_ip in LOOPBACK_PEERS and forwarded_header:
        candidate = forwarded_header.strip()
        try:
            ipaddress.ip_address(candidate)
            return candidate
        except ValueError:
            pass
    return peer_ip


def extract_tunnel_url(text):
    matches = TUNNEL_URL_RE.findall(text or "")
    return matches[-1] if matches else None


def validate_event(event):
    if not isinstance(event, dict):
        return "el evento debe ser un objeto JSON"
    event_id = event.get("id")
    if not isinstance(event_id, str) or not event_id or len(event_id) > 64:
        return "id inválido"
    ts = event.get("ts")
    if isinstance(ts, bool) or not isinstance(ts, (str, int, float)):
        return "ts inválido"
    kind = event.get("kind")
    if not isinstance(kind, str) or not kind or len(kind) > 40:
        return "kind inválido"
    return None


class AuthFailureLimiter:
    """Bloquea una IP tras demasiados fallos de autenticación."""

    def __init__(
        self,
        max_failures=10,
        window=60.0,
        block=300.0,
        monotonic=time.monotonic,
    ):
        self.max_failures = max_failures
        self.window = window
        self.block = block
        self.monotonic = monotonic
        self.lock = threading.Lock()
        self.failures = {}
        self.blocked_until = {}

    def is_blocked(self, ip):
        now = self.monotonic()
        with self.lock:
            until = self.blocked_until.get(ip)
            if until is None:
                return False
            if now < until:
                return True
            del self.blocked_until[ip]
            return False

    def record_failure(self, ip):
        now = self.monotonic()
        with self.lock:
            times = [t for t in self.failures.get(ip, []) if now - t < self.window]
            times.append(now)
            if len(times) >= self.max_failures:
                self.blocked_until[ip] = now + self.block
                self.failures.pop(ip, None)
            else:
                self.failures[ip] = times


class RateLimiter:
    """Límite de tasa simple por ventana deslizante para peticiones autenticadas."""

    def __init__(self, limit=120, window=60.0, monotonic=time.monotonic):
        self.limit = limit
        self.window = window
        self.monotonic = monotonic
        self.lock = threading.Lock()
        self.hits = {}

    def allow(self, ip):
        now = self.monotonic()
        with self.lock:
            times = [t for t in self.hits.get(ip, []) if now - t < self.window]
            if len(times) >= self.limit:
                self.hits[ip] = times
                return False
            times.append(now)
            self.hits[ip] = times
            return True


class SizeLimitExceeded(Exception):
    pass


class Collector:
    """Estado compartido: token, archivos por día, ids vistos y límites."""

    def __init__(
        self,
        data_dir=None,
        token_file=None,
        max_bytes=DEFAULT_MAX_BYTES,
        clock=None,
        monotonic=None,
        read_timeout=READ_TIMEOUT_SECONDS,
    ):
        self.data_dir = data_dir or default_data_dir()
        self.token_file = token_file or default_token_file()
        self.max_bytes = max_bytes
        self.read_timeout = read_timeout
        self.clock = clock or (lambda: datetime.now(timezone.utc))
        self.monotonic = monotonic or time.monotonic
        self.token = ensure_token(self.token_file)
        os.makedirs(self.data_dir, mode=0o700, exist_ok=True)
        os.chmod(self.data_dir, 0o700)
        self._lock = threading.Lock()
        self._day = None
        self._seen = set()
        self.auth_limiter = AuthFailureLimiter(
            max_failures=AUTH_MAX_FAILURES,
            window=AUTH_FAILURE_WINDOW,
            block=AUTH_BLOCK_SECONDS,
            monotonic=self.monotonic,
        )
        self.rate_limiter = RateLimiter(
            limit=RATE_LIMIT_PER_MINUTE,
            window=60.0,
            monotonic=self.monotonic,
        )
        self.prune()
        with self._lock:
            self._load_day_locked(self._day_for(self.clock()))

    def _day_for(self, moment):
        return moment.strftime("%Y%m%d")

    def _file_for(self, day):
        return os.path.join(self.data_dir, f"events-{day}.jsonl")

    def _load_day_locked(self, day):
        self._day = day
        seen = set()
        path = self._file_for(day)
        try:
            with open(path, "r", encoding="utf-8") as handle:
                for line in handle:
                    line = line.strip()
                    if not line:
                        continue
                    try:
                        record = json.loads(line)
                    except ValueError:
                        continue
                    if isinstance(record, dict) and isinstance(record.get("id"), str):
                        seen.add(record["id"])
        except FileNotFoundError:
            pass
        self._seen = seen

    def _total_size_locked(self):
        total = 0
        try:
            entries = os.listdir(self.data_dir)
        except FileNotFoundError:
            return 0
        for name in entries:
            if FILE_RE.match(name):
                try:
                    total += os.path.getsize(os.path.join(self.data_dir, name))
                except OSError:
                    continue
        return total

    def prune(self):
        """Elimina archivos con más de 14 días."""
        today = self.clock()
        now = today.astimezone(timezone.utc) if today.tzinfo else today.replace(
            tzinfo=timezone.utc
        )
        removed = 0
        try:
            entries = os.listdir(self.data_dir)
        except FileNotFoundError:
            return 0
        for name in entries:
            match = FILE_RE.match(name)
            if not match:
                continue
            try:
                day = datetime.strptime(match.group(1), "%Y%m%d").replace(
                    tzinfo=timezone.utc
                )
            except ValueError:
                continue
            if now - day > timedelta(days=RETENTION_DAYS):
                try:
                    os.unlink(os.path.join(self.data_dir, name))
                    removed += 1
                except OSError:
                    continue
        return removed

    def store_events(self, events, client_ip):
        moment = self.clock()
        day = self._day_for(moment)
        received_at = moment.astimezone(timezone.utc).isoformat() if moment.tzinfo else moment.isoformat()
        with self._lock:
            if day != self._day:
                self._load_day_locked(day)
            fresh = []
            duplicates = 0
            pending_ids = set()
            for event in events:
                event_id = event["id"]
                if event_id in self._seen or event_id in pending_ids:
                    duplicates += 1
                    continue
                pending_ids.add(event_id)
                record = dict(event)
                record["received_at"] = received_at
                record["client_ip"] = client_ip
                fresh.append(redact_value(record))
            if fresh:
                payload = "".join(
                    json.dumps(record, ensure_ascii=False, separators=(",", ":")) + "\n"
                    for record in fresh
                ).encode("utf-8")
                if self._total_size_locked() + len(payload) > self.max_bytes:
                    raise SizeLimitExceeded()
                path = self._file_for(day)
                fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_APPEND, 0o600)
                try:
                    os.fchmod(fd, 0o600)
                    view = memoryview(payload)
                    while view:
                        written = os.write(fd, view)
                        view = view[written:]
                    os.fsync(fd)
                finally:
                    os.close(fd)
                self._seen.update(pending_ids)
            return len(fresh), duplicates


class CollectorHTTPServer(ThreadingHTTPServer):
    daemon_threads = True
    allow_reuse_address = True
    request_queue_size = 128

    def __init__(self, address, collector):
        self.collector = collector
        super().__init__(address, Handler)


class Handler(BaseHTTPRequestHandler):
    server_version = "telemetry-collector"
    sys_version = ""
    protocol_version = "HTTP/1.0"

    def setup(self):
        self._peer_ip = self.client_address[0] if self.client_address else ""
        self._request_ip = self._peer_ip
        super().setup()
        try:
            self.connection.settimeout(self.server.collector.read_timeout)
        except OSError:
            pass

    def version_string(self):
        return self.server_version

    def log_message(self, format, *args):
        # Silenciar el log por defecto: solo registramos la línea propia.
        return

    def _log(self, status, nbytes):
        path = urlsplit(self.path).path if self.path else ""
        message = (
            f"{datetime.now(timezone.utc).isoformat()} {self._request_ip} "
            f"{self.command} {path} {status} {nbytes}\n"
        )
        try:
            sys.stderr.write(message)
            sys.stderr.flush()
        except Exception:
            pass

    def _respond(self, status, body=b"", content_type="application/json"):
        try:
            self.send_response(status)
            if body:
                self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(len(body)))
            self.end_headers()
            if body:
                self.wfile.write(body)
        except (BrokenPipeError, OSError):
            pass
        self._log(status, len(body))

    def _respond_json(self, status, payload):
        body = json.dumps(payload, ensure_ascii=False).encode("utf-8")
        self._respond(status, body, "application/json")

    def _method_not_allowed(self):
        self._respond_json(405, {"error": "método no permitido"})

    def _client_ip(self):
        return resolve_client_ip(
            self._peer_ip, self.headers.get("CF-Connecting-IP")
        )

    def _host_ok(self):
        if host_allowed(self.headers.get("Host", "")):
            return True
        self._request_ip = self._client_ip()
        self._respond_json(421, {"error": "host no permitido"})
        return False

    def _reject_unauthorized(self):
        """Respuesta indistinguible para no autorizado y ruta inexistente."""
        collector = self.server.collector
        ip = self._request_ip
        if collector.auth_limiter.is_blocked(ip):
            self._respond_json(429, {"error": "demasiados intentos"})
            return
        collector.auth_limiter.record_failure(ip)
        time.sleep(AUTH_DELAY_SECONDS)
        self._respond(401)

    def do_GET(self):
        if not self._host_ok():
            return
        self._request_ip = self._client_ip()
        path = urlsplit(self.path).path
        if path == "/health":
            self._respond_json(200, {"ok": True})
        elif path == "/v1/events":
            self._method_not_allowed()
        else:
            self._reject_unauthorized()

    def do_POST(self):
        if not self._host_ok():
            return
        self._request_ip = self._client_ip()
        path = urlsplit(self.path).path
        if path == "/health":
            self._method_not_allowed()
            return
        if path != "/v1/events":
            self._reject_unauthorized()
            return
        self._handle_events()

    def do_PUT(self):
        self._reject_other_method()

    def do_PATCH(self):
        self._reject_other_method()

    def do_DELETE(self):
        self._reject_other_method()

    def do_OPTIONS(self):
        self._reject_other_method()

    def do_HEAD(self):
        self._reject_other_method()

    def _reject_other_method(self):
        if not self._host_ok():
            return
        self._request_ip = self._client_ip()
        path = urlsplit(self.path).path
        if path in ("/health", "/v1/events"):
            self._method_not_allowed()
        else:
            self._reject_unauthorized()

    def _read_exact(self, length):
        deadline = time.monotonic() + self.server.collector.read_timeout
        chunks = []
        remaining = length
        while remaining > 0:
            left = deadline - time.monotonic()
            if left <= 0:
                raise TimeoutError()
            self.connection.settimeout(left)
            chunk = self.rfile.read1(min(remaining, 65536))
            if not chunk:
                break
            chunks.append(chunk)
            remaining -= len(chunk)
        return b"".join(chunks)

    def _handle_events(self):
        collector = self.server.collector
        ip = self._request_ip
        if collector.auth_limiter.is_blocked(ip):
            self._respond_json(429, {"error": "demasiados intentos"})
            return
        header = self.headers.get("Authorization")
        expected = "Bearer " + collector.token
        if not header or not hmac.compare_digest(
            header.encode("utf-8"), expected.encode("utf-8")
        ):
            self._reject_unauthorized()
            return
        if not collector.rate_limiter.allow(ip):
            self._respond_json(429, {"error": "límite de tasa excedido"})
            return
        content_type = (
            self.headers.get("Content-Type", "").split(";")[0].strip().lower()
        )
        if content_type != "application/json":
            self._respond_json(400, {"error": "Content-Type debe ser application/json"})
            return
        raw_length = self.headers.get("Content-Length")
        try:
            content_length = int(raw_length)
        except (TypeError, ValueError):
            self._respond_json(400, {"error": "Content-Length inválido"})
            return
        if content_length < 0:
            self._respond_json(400, {"error": "Content-Length inválido"})
            return
        if content_length > MAX_BODY_BYTES:
            if content_length <= MAX_BODY_BYTES + 65536:
                try:
                    self._read_exact(content_length)
                except (TimeoutError, OSError):
                    pass
            else:
                self.close_connection = True
            self._respond_json(413, {"error": "cuerpo demasiado grande"})
            return
        try:
            raw_body = self._read_exact(content_length)
        except (TimeoutError, OSError):
            self.close_connection = True
            self._log(408, 0)
            return
        if len(raw_body) != content_length:
            self._respond_json(400, {"error": "cuerpo incompleto"})
            return
        try:
            payload = json.loads(raw_body.decode("utf-8"))
        except (UnicodeDecodeError, ValueError):
            self._respond_json(400, {"error": "JSON inválido"})
            return
        if isinstance(payload, dict) and "events" in payload:
            events = payload["events"]
            if not isinstance(events, list):
                self._respond_json(400, {"error": "events debe ser una lista"})
                return
            if not events:
                self._respond_json(400, {"error": "events vacío"})
                return
            if len(events) > MAX_EVENTS_PER_REQUEST:
                self._respond_json(
                    400, {"error": "demasiados eventos en una petición"}
                )
                return
        else:
            events = [payload]
        for event in events:
            error = validate_event(event)
            if error:
                self._respond_json(400, {"error": error})
                return
        try:
            accepted, duplicates = collector.store_events(events, ip)
        except SizeLimitExceeded:
            sys.stderr.write(
                f"{datetime.now(timezone.utc).isoformat()} aviso: tope de "
                "almacenamiento alcanzado; petición rechazada (507)\n"
            )
            sys.stderr.flush()
            self._respond_json(507, {"error": "almacenamiento lleno"})
            return
        self._respond_json(
            200, {"accepted": accepted, "duplicates": duplicates}
        )


def build_server(bind, port, collector):
    return CollectorHTTPServer((validate_bind(bind), port), collector)


def cmd_serve(args):
    try:
        binds = resolve_binds(args.bind)
    except ValueError as error:
        print(f"Error: {error}", file=sys.stderr)
        return 2
    collector = Collector(
        data_dir=args.data_dir or default_data_dir(),
        token_file=args.token_file or default_token_file(),
        max_bytes=args.max_mb * 1024 * 1024,
    )
    servers = []
    try:
        for bind in binds:
            server = build_server(bind, args.port, collector)
            servers.append(server)
            address, port = server.server_address[:2]
            print(f"Escuchando en http://{address}:{port}", file=sys.stderr)
    except OSError as error:
        for server in servers:
            server.server_close()
        print(f"Error al abrir el puerto: {error}", file=sys.stderr)
        return 1
    for server in servers:
        threading.Thread(
            target=server.serve_forever, kwargs={"poll_interval": 0.2}, daemon=True
        ).start()
    try:
        while True:
            time.sleep(0.5)
    except KeyboardInterrupt:
        pass
    finally:
        for server in servers:
            server.shutdown()
            server.server_close()
    return 0


def cmd_prune(args):
    data_dir = args.data_dir or default_data_dir()
    if not os.path.isdir(data_dir):
        print("No hay carpeta de datos; nada que limpiar.")
        return 0
    collector = Collector.__new__(Collector)
    collector.data_dir = data_dir
    collector.clock = lambda: datetime.now(timezone.utc)
    removed = Collector.prune(collector)
    print(f"Archivos eliminados: {removed}")
    return 0


def cmd_token(args):
    print(ensure_token(args.token_file or default_token_file()))
    return 0


def cmd_addresses(args):
    try:
        binds = resolve_binds(args.bind)
    except ValueError as error:
        print(f"Error: {error}", file=sys.stderr)
        return 2
    for bind in binds:
        print(bind)
    return 0


def cmd_extract_url(args):
    path = args.file
    try:
        if not path or path == "-":
            text = sys.stdin.read()
        else:
            with open(path, "r", encoding="utf-8", errors="replace") as handle:
                text = handle.read()
    except OSError as error:
        print(f"Error al leer el log: {error}", file=sys.stderr)
        return 2
    url = extract_tunnel_url(text)
    if not url:
        return 1
    print(url)
    return 0


def main(argv=None):
    parser = argparse.ArgumentParser(description="Recolector local de telemetría")
    parser.add_argument(
        "command",
        nargs="?",
        default="serve",
        choices=["serve", "prune", "token", "addresses", "extract-url"],
    )
    parser.add_argument("--bind", action="append", default=None)
    parser.add_argument("--port", type=int, default=DEFAULT_PORT)
    parser.add_argument("--data-dir", default=None)
    parser.add_argument("--token-file", default=None)
    parser.add_argument("--max-mb", type=int, default=500)
    parser.add_argument("file", nargs="?", default=None)
    args = parser.parse_args(argv)
    if args.command == "serve":
        return cmd_serve(args)
    if args.command == "prune":
        return cmd_prune(args)
    if args.command == "token":
        return cmd_token(args)
    if args.command == "addresses":
        return cmd_addresses(args)
    if args.command == "extract-url":
        return cmd_extract_url(args)
    return 2


if __name__ == "__main__":
    sys.exit(main())
