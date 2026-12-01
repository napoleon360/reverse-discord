from __future__ import annotations

import asyncio
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from rcord_bot import (
    RcordApi,
    RcordApiError,
    RcordBot,
    RcordNetworkError,
    RestClient,
    is_cleartext_remote,
    redact_path,
)

SECRET = "w3bh00k-s3cr3t-t0k3n"


class _Recorder(BaseHTTPRequestHandler):
    seen: list[tuple[str, str | None]] = []
    target = ""

    def do_GET(self) -> None:
        _Recorder.seen.append((self.path, self.headers.get("Authorization")))
        if self.path.startswith("/api/v1/hop"):
            self.send_response(302)
            self.send_header("Location", f"{_Recorder.target}/api/v1/landed")
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        body = b"{}"
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: object) -> None:
        return None


class TransportTests(unittest.TestCase):
    def test_a_bot_token_never_travels_in_cleartext_to_a_remote_host(self) -> None:
        with self.assertRaises(ValueError):
            RestClient("http://chat.example.org", "t")
        with self.assertRaises(ValueError):
            RestClient("http://192.168.1.20:8080", "t")
        with self.assertRaises(ValueError):
            RcordBot("t", "http://chat.example.org")
        with self.assertRaises(ValueError):
            RcordBot("t", "https://chat.example.org", gateway_url="ws://chat.example.org/gateway")
        for local in ("http://127.0.0.1:8080", "http://127.8.9.10", "http://localhost:8080", "http://rcord.localhost", "http://[::1]:8080"):
            self.assertFalse(is_cleartext_remote(local), local)
            RestClient(local, "t")
        RestClient("http://192.168.1.20:8080", "t", allow_insecure=True)

    def test_redirects_are_refused_before_the_token_is_replayed(self) -> None:
        _Recorder.seen = []
        server = ThreadingHTTPServer(("127.0.0.1", 0), _Recorder)
        port = server.server_address[1]
        _Recorder.target = f"http://127.0.0.1:{port}"
        worker = threading.Thread(target=server.serve_forever, daemon=True)
        worker.start()
        try:
            rest = RestClient(f"http://127.0.0.1:{port}", "secret", rate_limit=False, max_retries=0)
            with self.assertRaises(RcordApiError) as raised:
                asyncio.run(rest.get("/hop"))
            self.assertEqual(raised.exception.status, 302)
            self.assertEqual(_Recorder.seen, [("/api/v1/hop", "Bot secret")])
        finally:
            server.shutdown()
            server.server_close()
            worker.join(timeout=5)

    def test_webhook_tokens_are_masked_and_dot_segments_refused(self) -> None:
        self.assertEqual(redact_path(f"/webhooks/42/{SECRET}"), "/webhooks/42/***")

        def unreachable(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            raise OSError(f"could not reach {url}")

        api = RcordApi(RestClient("https://chat.example.org", "t", transport=unreachable, rate_limit=False, max_retries=0))
        with self.assertRaises(RcordNetworkError) as failed:
            asyncio.run(api.execute_webhook("42", SECRET, {"content": "hi"}))
        self.assertNotIn(SECRET, str(failed.exception))
        self.assertNotIn(SECRET, failed.exception.path)

        def refusing(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            return 404, {"content-type": "application/json"}, '{"code": 10015, "message": "unknown webhook"}'

        refused = RcordApi(RestClient("https://chat.example.org", "t", transport=refusing, rate_limit=False))
        with self.assertRaises(RcordApiError) as answered:
            asyncio.run(refused.execute_webhook("42", SECRET, {"content": "hi"}))
        self.assertNotIn(SECRET, str(answered.exception.path))

        calls: list[str] = []

        def recording(method: str, url: str, data: bytes | None, headers: dict[str, str], timeout: float) -> tuple[int, dict[str, str], str]:
            calls.append(url)
            return 204, {}, ""

        recorder = RcordApi(RestClient("https://chat.example.org", "t", transport=recording, rate_limit=False))
        with self.assertRaises(ValueError):
            asyncio.run(recorder.remove_role("1", "..", "2"))
        with self.assertRaises(ValueError):
            asyncio.run(recorder.revoke_invite("1", "."))
        with self.assertRaises(ValueError):
            recorder.rest.url("/guilds/1/members/%2E%2e/roles/2")
        self.assertEqual(calls, [])
        asyncio.run(recorder.remove_role("1", "2", "3"))
        self.assertEqual(calls, ["https://chat.example.org/api/v1/guilds/1/members/2/roles/3"])


if __name__ == "__main__":
    unittest.main()
