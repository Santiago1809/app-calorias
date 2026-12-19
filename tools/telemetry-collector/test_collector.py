#!/usr/bin/env python3
"""Pruebas (unittest) del recolector de telemetría, sin red externa."""

import http.client
import json
import os
import shutil
import socket
import stat
import sys
import tempfile
import threading
import time
import unittest
from datetime import datetime, timedelta, timezone

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import collector  # noqa: E402


class FakeClock:
    def __init__(self, moment):
        self.moment = moment

    def __call__(self):
        return self.moment

    def advance(self, **kwargs):
        self.moment = self.moment + timedelta(**kwargs)


def make_event(event_id="ev-1", ts="2026-01-15T12:00:00Z", kind="test", **extra):
    event = {"id": event_id, "ts": ts, "kind": kind}
    event.update(extra)
    return event


class TelemetryTestCase(unittest.TestCase):
    max_bytes = collector.DEFAULT_MAX_BYTES
    read_timeout = 2.0

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="telemetry-test-")
        self.data_dir = os.path.join(self.tmp, "data")
        self.config_dir = os.path.join(self.tmp, "config")
        self.token_file = os.path.join(self.config_dir, "soma-telemetry", "token")
        self.clock = FakeClock(datetime(2026, 1, 15, 12, 0, tzinfo=timezone.utc))
        self.servers = []
        self.collector = None
        self.start_server()

    def tearDown(self):
        self.stop_servers()
        shutil.rmtree(self.tmp, ignore_errors=True)

    def stop_servers(self):
        for server in self.servers:
            try:
                server.shutdown()
                server.server_close()
            except Exception:
                pass
        self.servers = []
        for thread in getattr(self, "threads", []):
            thread.join(timeout=2)
        self.threads = []

    def start_server(self, max_bytes=None, read_timeout=None):
        self.collector = collector.Collector(
            data_dir=self.data_dir,
            token_file=self.token_file,
            max_bytes=self.max_bytes if max_bytes is None else max_bytes,
            clock=self.clock,
            read_timeout=self.read_timeout if read_timeout is None else read_timeout,
        )
        self.server = collector.build_server("127.0.0.1", 0, self.collector)
        self.port = self.server.server_address[1]
        self.servers.append(self.server)
        if not hasattr(self, "threads"):
            self.threads = []
        thread = threading.Thread(
            target=self.server.serve_forever, kwargs={"poll_interval": 0.05}, daemon=True
        )
        thread.start()
        self.threads.append(thread)
        self.token = self.collector.token
        return self.server

    def request(
        self,
        method,
        path,
        body=None,
        headers=None,
        token="__default__",
        host=None,
        timeout=10,
    ):
        connection = http.client.HTTPConnection("127.0.0.1", self.port, timeout=timeout)
        request_headers = {
            "Host": host if host is not None else f"127.0.0.1:{self.port}"
        }
        if headers:
            request_headers.update(headers)
        if token == "__default__":
            request_headers["Authorization"] = "Bearer " + self.token
        elif token is not None:
            request_headers["Authorization"] = token
        if body is not None and not isinstance(body, (bytes, bytearray)):
            body = json.dumps(body).encode("utf-8")
        try:
            connection.request(method, path, body=body, headers=request_headers)
            response = connection.getresponse()
            data = response.read()
            status = response.status
            response_headers = dict(response.getheaders())
        finally:
            connection.close()
        return status, data, response_headers

    def post_events(self, body, token="__default__", headers=None, host=None):
        merged = {"Content-Type": "application/json"}
        if headers:
            merged.update(headers)
        return self.request(
            "POST", "/v1/events", body=body, headers=merged, token=token, host=host
        )

    def json_body(self, response):
        status, data, _ = response
        return status, json.loads(data.decode("utf-8")) if data else None

    def stored_events(self, day="20260115"):
        path = os.path.join(self.data_dir, f"events-{day}.jsonl")
        if not os.path.exists(path):
            return []
        with open(path, "r", encoding="utf-8") as handle:
            return [json.loads(line) for line in handle if line.strip()]


class HealthAndRoutingTests(TelemetryTestCase):
    def test_health_ok_and_minimal(self):
        status, data, headers = self.request("GET", "/health", token=None)
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(data), {"ok": True})
        self.assertNotIn(b"version", data.lower())
        self.assertNotIn(b"v1/events", data)
        self.assertEqual(headers.get("Server"), "telemetry-collector")

    def test_known_route_wrong_method_405(self):
        self.assertEqual(self.request("GET", "/v1/events")[0], 405)
        self.assertEqual(self.request("POST", "/health", body=b"")[0], 405)
        for method in ("PUT", "PATCH", "DELETE", "OPTIONS", "HEAD"):
            self.assertEqual(self.request(method, "/v1/events", body=b"")[0], 405)
            self.assertEqual(self.request(method, "/health")[0], 405)

    def test_unknown_route_indistinguishable_from_unauthorized(self):
        headers_a = {"CF-Connecting-IP": "203.0.113.11"}
        unknown_get = self.request("GET", "/no-existe", token=None, headers=headers_a)
        headers_b = {"CF-Connecting-IP": "203.0.113.12"}
        unauthorized = self.post_events(
            make_event(), token="Bearer token-malo", headers=headers_b
        )
        self.assertEqual(unknown_get[0], unauthorized[0])
        self.assertEqual(unknown_get[0], 401)
        self.assertEqual(unknown_get[1], unauthorized[1])
        self.assertEqual(unknown_get[1], b"")
        self.assertEqual(unknown_get[2].get("Content-Type"), unauthorized[2].get("Content-Type"))
        headers_c = {"CF-Connecting-IP": "203.0.113.13"}
        unknown_post = self.request(
            "POST", "/otra-cosa", body=b"{}", token=None, headers=headers_c
        )
        self.assertEqual(unknown_post[0], 401)
        self.assertEqual(unknown_post[1], b"")
        headers_d = {"CF-Connecting-IP": "203.0.113.14"}
        unknown_put = self.request("PUT", "/otra-cosa", body=b"", headers=headers_d)
        self.assertEqual(unknown_put[0], 401)

    def test_invalid_host_rejected_421(self):
        for host in (
            "evil.example.com",
            "trycloudflare.com",
            "evil.trycloudflare.com.evil.com",
            "127.0.0.1.evil.com",
            "",
        ):
            status, _, _ = self.request("GET", "/health", token=None, host=host)
            self.assertEqual(status, 421, host)
            status, _, _ = self.post_events(make_event(), host=host)
            self.assertEqual(status, 421, host)
        self.assertEqual(self.stored_events(), [])

    def test_allowed_hosts(self):
        for host in (
            f"127.0.0.1:{self.port}",
            f"localhost:{self.port}",
            "abc-def-123.trycloudflare.com",
            "abc.trycloudflare.com:443",
        ):
            status, _, _ = self.request("GET", "/health", token=None, host=host)
            self.assertEqual(status, 200, host)


class AuthAndLimitsTests(TelemetryTestCase):
    def test_auth_valid_absent_wrong_spaces_case(self):
        # Valores inválidos usan IPs distintas para no agotar el bloqueo.
        cases = [
            (None, None),
            ("Bearer token-incorrecto", "198.51.100.1"),
            ("Bearer " + self.token + " ", "198.51.100.2"),
            ("Bearer  " + self.token, "198.51.100.3"),
            ("Bearer " + self.token.upper(), "198.51.100.4"),
            ("Bearer " + self.token[:-1], "198.51.100.5"),
            (self.token, "198.51.100.6"),
        ]
        for token, ip in cases:
            headers = {"CF-Connecting-IP": ip} if ip else None
            status, data, _ = self.post_events(
                make_event(), token=token, headers=headers
            )
            self.assertEqual(status, 401, token)
            self.assertEqual(data, b"")
        status, data, _ = self.post_events(make_event())
        self.assertEqual(status, 200)
        self.assertEqual(json.loads(data), {"accepted": 1, "duplicates": 0})

    def test_401_uniform_and_delayed(self):
        results = []
        for index, token in enumerate((None, "Bearer malo")):
            headers = {"CF-Connecting-IP": f"192.0.2.{index + 1}"}
            started = time.monotonic()
            status, data, response_headers = self.post_events(
                make_event(), token=token, headers=headers
            )
            elapsed = time.monotonic() - started
            results.append((status, data, response_headers.get("Content-Type"), elapsed))
        self.assertEqual(results[0][0], results[1][0])
        self.assertEqual(results[0][1], results[1][1])
        self.assertEqual(results[0][2], results[1][2])
        self.assertGreaterEqual(results[0][3], 0.09)
        self.assertGreaterEqual(results[1][3], 0.09)

    def test_failed_attempts_block_ip(self):
        ip = "203.0.113.20"
        headers = {"CF-Connecting-IP": ip}
        for _ in range(collector.AUTH_MAX_FAILURES):
            status, _, _ = self.post_events(
                make_event(), token="Bearer malo", headers=headers
            )
            self.assertEqual(status, 401)
        status, data, _ = self.post_events(make_event(), headers=headers)
        self.assertEqual(status, 429)
        self.assertIn(b"demasiados", data)
        # Otra IP no queda bloqueada.
        status, _, _ = self.post_events(
            make_event("ev-otra"), headers={"CF-Connecting-IP": "203.0.113.21"}
        )
        self.assertEqual(status, 200)

    def test_block_expires_after_15_minutes(self):
        fake_now = [1000.0]
        self.collector.auth_limiter.monotonic = lambda: fake_now[0]
        for _ in range(collector.AUTH_MAX_FAILURES):
            self.collector.auth_limiter.record_failure("203.0.113.30")
        self.assertTrue(self.collector.auth_limiter.is_blocked("203.0.113.30"))
        fake_now[0] += 899.0
        self.assertTrue(self.collector.auth_limiter.is_blocked("203.0.113.30"))
        fake_now[0] += 2.0
        self.assertFalse(self.collector.auth_limiter.is_blocked("203.0.113.30"))

    def test_failures_outside_window_do_not_block(self):
        fake_now = [1000.0]
        self.collector.auth_limiter.monotonic = lambda: fake_now[0]
        for _ in range(collector.AUTH_MAX_FAILURES - 1):
            self.collector.auth_limiter.record_failure("203.0.113.31")
        fake_now[0] += 61.0
        self.collector.auth_limiter.record_failure("203.0.113.31")
        self.assertFalse(self.collector.auth_limiter.is_blocked("203.0.113.31"))

    def test_rate_limit_authenticated_requests(self):
        ip = "198.51.100.50"
        headers = {"CF-Connecting-IP": ip}
        for index in range(collector.RATE_LIMIT_PER_MINUTE):
            status, _, _ = self.post_events(
                make_event(f"rate-{index}"), headers=headers
            )
            self.assertEqual(status, 200, index)
        status, _, _ = self.post_events(make_event("rate-extra"), headers=headers)
        self.assertEqual(status, 429)
        # Otra IP sigue permitida.
        status, _, _ = self.post_events(
            make_event("rate-other"), headers={"CF-Connecting-IP": "198.51.100.51"}
        )
        self.assertEqual(status, 200)

    def test_cf_connecting_ip_trusted_only_from_loopback(self):
        self.assertEqual(
            collector.resolve_client_ip("127.0.0.1", "203.0.113.40"),
            "203.0.113.40",
        )
        self.assertEqual(
            collector.resolve_client_ip("::1", "203.0.113.40"),
            "203.0.113.40",
        )
        self.assertEqual(
            collector.resolve_client_ip("10.0.0.5", "203.0.113.40"),
            "10.0.0.5",
        )
        self.assertEqual(
            collector.resolve_client_ip("127.0.0.1", "no-es-ip"),
            "127.0.0.1",
        )
        self.assertEqual(
            collector.resolve_client_ip("127.0.0.1", None),
            "127.0.0.1",
        )

    def test_cf_connecting_ip_used_for_storage_and_blocking(self):
        status, _, _ = self.post_events(
            make_event("cf-1"), headers={"CF-Connecting-IP": "203.0.113.41"}
        )
        self.assertEqual(status, 200)
        stored = self.stored_events()
        self.assertEqual(stored[0]["client_ip"], "203.0.113.41")
        ip_headers = {"CF-Connecting-IP": "203.0.113.42"}
        for _ in range(collector.AUTH_MAX_FAILURES):
            self.post_events(
                make_event("bad"), token="Bearer malo", headers=ip_headers
            )
        status, _, _ = self.post_events(make_event("bad-2"), headers=ip_headers)
        self.assertEqual(status, 429)


class PayloadValidationTests(TelemetryTestCase):
    def test_single_event_and_batch(self):
        status, body = self.json_body(self.post_events(make_event("uno")))
        self.assertEqual(status, 200)
        self.assertEqual(body, {"accepted": 1, "duplicates": 0})
        batch = {"events": [make_event("dos"), make_event("tres")]}
        status, body = self.json_body(self.post_events(batch))
        self.assertEqual(status, 200)
        self.assertEqual(body, {"accepted": 2, "duplicates": 0})
        stored = self.stored_events()
        self.assertEqual([e["id"] for e in stored], ["uno", "dos", "tres"])
        self.assertTrue(all("received_at" in e for e in stored))
        self.assertTrue(all(e["client_ip"] == "127.0.0.1" for e in stored))

    def test_duplicate_ids_single_batch_and_across_requests(self):
        batch = {"events": [make_event("dup"), make_event("dup"), make_event("otro")]}
        status, body = self.json_body(self.post_events(batch))
        self.assertEqual(status, 200)
        self.assertEqual(body, {"accepted": 2, "duplicates": 1})
        status, body = self.json_body(self.post_events(make_event("dup")))
        self.assertEqual(body, {"accepted": 0, "duplicates": 1})
        self.assertEqual(len(self.stored_events()), 2)

    def test_list_empty_and_limits(self):
        status, _, _ = self.post_events({"events": []})
        self.assertEqual(status, 400)
        status, _, _ = self.post_events({"events": "no-lista"})
        self.assertEqual(status, 400)
        status, _, _ = self.post_events({"events": [make_event(f"e{i}") for i in range(200)]})
        self.assertEqual(status, 200)
        status, _, _ = self.post_events({"events": [make_event(f"x{i}") for i in range(201)]})
        self.assertEqual(status, 400)
        self.assertEqual(len(self.stored_events()), 200)

    def test_invalid_json_and_non_objects(self):
        cases = [
            b"{no es json",
            b"[]",
            b"[1, 2]",
            b'"texto"',
            b"123",
            b"null",
            b"{}",
            json.dumps({"id": "x"}).encode(),
            json.dumps({"id": "x", "ts": "2026-01-01", "kind": ""}).encode(),
            json.dumps({"id": "", "ts": 1, "kind": "k"}).encode(),
            json.dumps({"id": "a" * 65, "ts": 1, "kind": "k"}).encode(),
            json.dumps({"id": "x", "ts": 1, "kind": "k" * 41}).encode(),
            json.dumps({"id": "x", "ts": True, "kind": "k"}).encode(),
            json.dumps({"id": "x", "ts": None, "kind": "k"}).encode(),
            json.dumps(
                {"events": [make_event("ok"), {"id": "mal", "ts": 1}]}
            ).encode(),
        ]
        for payload in cases:
            status, _, _ = self.post_events(payload)
            self.assertEqual(status, 400, payload)
        self.assertEqual(self.stored_events(), [])
        # Un evento válido con campo extra se acepta; límites exactos también.
        status, _, _ = self.post_events(
            {"id": "x", "ts": 1700000000, "kind": "k", "extra": "ok"}
        )
        self.assertEqual(status, 200)
        status, _, _ = self.post_events(
            {"id": "b" * 64, "ts": "1700000000", "kind": "k" * 40}
        )
        self.assertEqual(status, 200)

    def test_broken_json_does_not_store(self):
        status, _, _ = self.post_events(b"{")
        self.assertEqual(status, 400)
        self.assertEqual(self.stored_events(), [])

    def test_content_type_required(self):
        body = json.dumps(make_event()).encode()
        headers = {"Content-Type": "text/plain"}
        status, _, _ = self.request("POST", "/v1/events", body=body, headers=headers)
        self.assertEqual(status, 400)
        status, _, _ = self.request("POST", "/v1/events", body=body, headers={})
        self.assertEqual(status, 400)
        headers = {"Content-Type": "application/json; charset=utf-8"}
        status, _, _ = self.request("POST", "/v1/events", body=body, headers=headers)
        self.assertEqual(status, 200)

    def test_body_over_1mib_rejected(self):
        payload = b'{"id":"x","ts":1,"kind":"k","pad":"' + b"a" * (1024 * 1024)
        self.assertGreater(len(payload), 1024 * 1024)
        body = payload + b'"}'
        status, _, _ = self.post_events(body)
        self.assertEqual(status, 413)
        self.assertEqual(self.stored_events(), [])

    def test_redaction_patterns_nested_and_lists(self):
        google_key = "AIza" + "Sy" + "A" * 30
        oauth_token = "AQ." + "b" * 25
        url = "https://api.test/v1?key=SECRETO12345&x=1"
        bearer = "Bearer abcdefghijklmnop1234567890"
        event = make_event(
            "redact",
            nested={
                "key": google_key,
                "list": [oauth_token, {"url": url}, [bearer, "normal"]],
            },
            text=f"prefijo {google_key} sufijo {url}",
            header=bearer,
        )
        status, _ = self.json_body(self.post_events(event))
        self.assertEqual(status, 200)
        stored = self.stored_events()[0]
        serialized = json.dumps(stored)
        for secret in (google_key, oauth_token, "SECRETO12345", "abcdefghijklmnop1234567890"):
            self.assertNotIn(secret, serialized)
        self.assertIn("[REDACTADO]", serialized)
        self.assertEqual(stored["nested"]["key"], "[REDACTADO]")
        self.assertEqual(stored["nested"]["list"][0], "[REDACTADO]")
        self.assertEqual(stored["nested"]["list"][1]["url"], "https://api.test/v1?[REDACTADO]&x=1")
        self.assertEqual(stored["nested"]["list"][2][0], "[REDACTADO]")
        self.assertEqual(stored["nested"]["list"][2][1], "normal")
        self.assertIn("[REDACTADO]", stored["text"])
        self.assertEqual(stored["header"], "[REDACTADO]")

    def test_giant_strings_truncated(self):
        big = "x" * 150000
        event = make_event("grande", data=big, nested={"lista": [big]})
        status, _ = self.json_body(self.post_events(event))
        self.assertEqual(status, 200)
        stored = self.stored_events()[0]
        self.assertEqual(len(stored["data"]), 100000)
        self.assertEqual(len(stored["nested"]["lista"][0]), 100000)

    def test_ids_reconstructed_on_restart(self):
        self.assertEqual(self.post_events(make_event("persistente"))[0], 200)
        self.stop_servers()
        self.start_server()
        status, body = self.json_body(self.post_events(make_event("persistente")))
        self.assertEqual(status, 200)
        self.assertEqual(body, {"accepted": 0, "duplicates": 1})
        status, body = self.json_body(self.post_events(make_event("nuevo")))
        self.assertEqual(body, {"accepted": 1, "duplicates": 0})

    def test_day_rotation(self):
        self.assertEqual(self.post_events(make_event("mismo-id"))[0], 200)
        self.clock.advance(days=1)
        status, body = self.json_body(self.post_events(make_event("mismo-id")))
        self.assertEqual(status, 200)
        self.assertEqual(body, {"accepted": 1, "duplicates": 0})
        self.assertEqual(len(self.stored_events("20260115")), 1)
        self.assertEqual(len(self.stored_events("20260116")), 1)
        self.assertNotEqual(
            self.stored_events("20260115")[0]["received_at"],
            self.stored_events("20260116")[0]["received_at"],
        )

    def test_size_limit_returns_507_and_stores_nothing(self):
        self.stop_servers()
        self.start_server(max_bytes=20)
        status, data, _ = self.post_events(make_event("demasiado-grande"))
        self.assertEqual(status, 507)
        self.assertEqual(self.stored_events(), [])
        self.stop_servers()
        self.start_server(max_bytes=100000)
        status, _, _ = self.post_events(make_event("cabe"))
        self.assertEqual(status, 200)
        size_after_first = os.path.getsize(
            os.path.join(self.data_dir, "events-20260115.jsonl")
        )
        # Este evento no cabe en el presupuesto restante.
        self.stop_servers()
        self.start_server(max_bytes=size_after_first + 10)
        status, _, _ = self.post_events(make_event("no-cabe"))
        self.assertEqual(status, 507)
        self.assertEqual(len(self.stored_events()), 1)

    def test_prune_removes_only_old_files(self):
        old_path = os.path.join(self.data_dir, "events-20251231.jsonl")
        recent_path = os.path.join(self.data_dir, "events-20260114.jsonl")
        with open(old_path, "w", encoding="utf-8") as handle:
            handle.write(json.dumps(make_event("viejo")) + "\n")
        with open(recent_path, "w", encoding="utf-8") as handle:
            handle.write(json.dumps(make_event("reciente")) + "\n")
        removed = self.collector.prune()
        self.assertEqual(removed, 1)
        self.assertFalse(os.path.exists(old_path))
        self.assertTrue(os.path.exists(recent_path))

    def test_tool_installed_permissions(self):
        self.assertEqual(self.post_events(make_event("permisos"))[0], 200)
        self.assertEqual(stat.S_IMODE(os.stat(self.data_dir).st_mode), 0o700)
        self.assertEqual(
            stat.S_IMODE(os.stat(os.path.dirname(self.token_file)).st_mode), 0o700
        )
        self.assertEqual(stat.S_IMODE(os.stat(self.token_file).st_mode), 0o600)
        self.assertEqual(
            stat.S_IMODE(
                os.stat(os.path.join(self.data_dir, "events-20260115.jsonl")).st_mode
            ),
            0o600,
        )
        self.assertTrue(self.token)
        self.assertEqual(
            collector.ensure_token(self.token_file), self.token
        )


class BindAndNetworkTests(TelemetryTestCase):
    def test_bind_rejects_wildcard_and_non_loopback(self):
        for address in ("0.0.0.0", "::", "[::]", "192.168.1.10", "10.0.0.1", "*", ""):
            with self.assertRaises(ValueError, msg=address):
                collector.validate_bind(address)
            with self.assertRaises(ValueError, msg=address):
                collector.build_server(address, 0, self.collector)
        self.assertEqual(collector.validate_bind("127.0.0.1"), "127.0.0.1")
        self.assertEqual(collector.validate_bind("::1"), "::1")
        self.assertEqual(collector.resolve_binds(None), ["127.0.0.1"])
        self.assertEqual(
            collector.resolve_binds(["127.0.0.1"]), ["127.0.0.1"]
        )

    def test_cli_rejects_wildcard_bind(self):
        code = collector.main(["serve", "--bind", "0.0.0.0", "--port", "1"])
        self.assertEqual(code, 2)

    def test_slowloris_cut_off(self):
        self.stop_servers()
        self.start_server(read_timeout=0.35)
        sock = socket.create_connection(("127.0.0.1", self.port), timeout=3)
        try:
            headers = (
                f"POST /v1/events HTTP/1.0\r\n"
                f"Host: 127.0.0.1:{self.port}\r\n"
                f"Authorization: Bearer {self.token}\r\n"
                f"Content-Type: application/json\r\n"
                f"Content-Length: 500\r\n\r\n"
            ).encode("utf-8")
            sock.sendall(headers + b"{")
            started = time.monotonic()
            sock.settimeout(3)
            data = sock.recv(4096)
            elapsed = time.monotonic() - started
        finally:
            sock.close()
        self.assertLess(elapsed, 2.5)
        self.assertTrue(data == b"" or b"408" in data)
        self.assertEqual(self.stored_events(), [])

    def test_slow_trickle_cut_off(self):
        self.stop_servers()
        self.start_server(read_timeout=0.35)
        sock = socket.create_connection(("127.0.0.1", self.port), timeout=3)
        try:
            headers = (
                f"POST /v1/events HTTP/1.0\r\n"
                f"Host: 127.0.0.1:{self.port}\r\n"
                f"Authorization: Bearer {self.token}\r\n"
                f"Content-Type: application/json\r\n"
                f"Content-Length: 200\r\n\r\n"
            ).encode("utf-8")
            sock.sendall(headers + b"{")
            started = time.monotonic()
            sock.settimeout(0.2)
            closed = False
            for _ in range(6):
                time.sleep(0.12)
                try:
                    sock.sendall(b" ")
                except OSError:
                    closed = True
                    break
                try:
                    data = sock.recv(4096, socket.MSG_PEEK)
                    if data == b"":
                        closed = True
                        break
                except socket.timeout:
                    pass
            elapsed = time.monotonic() - started
        finally:
            sock.close()
        self.assertTrue(closed or elapsed < 1.5)
        self.assertLess(elapsed, 2.5)
        self.assertEqual(self.stored_events(), [])


class ConcurrencyTests(TelemetryTestCase):
    def test_50_threads_writing_concurrently(self):
        results = []
        lock = threading.Lock()
        barrier = threading.Barrier(50)

        def worker(index):
            try:
                barrier.wait(timeout=5)
                batch = {
                    "events": [
                        make_event(f"th-{index}-{j}", kind="concurrencia")
                        for j in range(4)
                    ]
                }
                status, _, _ = self.post_events(
                    batch,
                    headers={"CF-Connecting-IP": f"10.20.0.{index + 1}"},
                )
                with lock:
                    results.append(status)
            except Exception as error:  # pragma: no cover - se reporta abajo
                with lock:
                    results.append(repr(error))

        threads = [
            threading.Thread(target=worker, args=(index,)) for index in range(50)
        ]
        for thread in threads:
            thread.start()
        for thread in threads:
            thread.join(timeout=20)
        self.assertEqual(len(results), 50)
        self.assertTrue(all(status == 200 for status in results), results)
        path = os.path.join(self.data_dir, "events-20260115.jsonl")
        with open(path, "r", encoding="utf-8") as handle:
            lines = handle.read().splitlines()
        self.assertEqual(len(lines), 200)
        ids = set()
        for line in lines:
            record = json.loads(line)
            self.assertIn("id", record)
            ids.add(record["id"])
        self.assertEqual(len(ids), 200)


class TunnelUrlExtractionTests(unittest.TestCase):
    def test_plain_cloudflared_log(self):
        log = (
            "2024-01-01T10:00:00Z INF Thank you for trying Cloudflare Tunnel.\n"
            "2024-01-01T10:00:01Z INF |  https://foo-bar-baz.trycloudflare.com  |\n"
        )
        self.assertEqual(
            collector.extract_tunnel_url(log),
            "https://foo-bar-baz.trycloudflare.com",
        )

    def test_json_and_ansi_noisy_log(self):
        log = (
            '\x1b[32mINF\x1b[0m Requesting new quick Tunnel on trycloudflare.com...\n'
            '{"level":"info","msg":"Your quick Tunnel has been created! Visit it at '
            'https://random-words-123.trycloudflare.com"}\n'
        )
        self.assertEqual(
            collector.extract_tunnel_url(log),
            "https://random-words-123.trycloudflare.com",
        )

    def test_other_formats_and_multiple_urls(self):
        log = (
            "https://first-url.trycloudflare.com\n"
            "time=... level=info msg=\"https://second-url-99.trycloudflare.com\"\n"
            "https://not-trycloudflare.com\n"
        )
        self.assertEqual(
            collector.extract_tunnel_url(log),
            "https://second-url-99.trycloudflare.com",
        )

    def test_no_url_returns_none(self):
        self.assertIsNone(collector.extract_tunnel_url(""))
        self.assertIsNone(
            collector.extract_tunnel_url("INF iniciando...\nhttps://example.com\n")
        )
        self.assertIsNone(collector.extract_tunnel_url(None))


if __name__ == "__main__":
    unittest.main()
