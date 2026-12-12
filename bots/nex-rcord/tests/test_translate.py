from __future__ import annotations

import json
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any, ClassVar

from nex_rcord.core.translate import DeepL, LibreTranslate, TranslationHub, TranslationUnavailable, translatable_text

from .support import quiet_logger


class FakeTranslator(BaseHTTPRequestHandler):
    seen: ClassVar[list[tuple[str, dict[str, str], dict[str, Any]]]] = []
    mode: ClassVar[str] = "ok"

    def log_message(self, format: str, *args: Any) -> None:
        return None

    def do_POST(self) -> None:
        length = int(self.headers.get("Content-Length") or 0)
        body = json.loads(self.rfile.read(length).decode("utf-8"))
        FakeTranslator.seen.append((self.path, {key.lower(): value for key, value in self.headers.items()}, body))
        if FakeTranslator.mode == "error":
            self.send_response(503)
            self.end_headers()
            return
        if FakeTranslator.mode == "garbage":
            payload = b"<html>maintenance</html>"
        elif self.path == "/v2/translate":
            payload = json.dumps({"translations": [{"detected_source_language": "EN", "text": "Bonjour le monde"}]}).encode("utf-8")
        else:
            payload = json.dumps({"translatedText": "Hello world", "detectedLanguage": {"confidence": 90, "language": "fr"}}).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(payload)))
        self.end_headers()
        self.wfile.write(payload)


class Translation(unittest.IsolatedAsyncioTestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.server = ThreadingHTTPServer(("127.0.0.1", 0), FakeTranslator)
        cls.thread = threading.Thread(target=cls.server.serve_forever, daemon=True)
        cls.thread.start()
        cls.base = f"http://127.0.0.1:{cls.server.server_address[1]}"

    @classmethod
    def tearDownClass(cls) -> None:
        cls.server.shutdown()
        cls.server.server_close()
        cls.thread.join(5)

    def setUp(self) -> None:
        FakeTranslator.seen.clear()
        FakeTranslator.mode = "ok"
        self.hub = TranslationHub({"deepl": DeepL("cle-secrete:fx", self.base), "libretranslate": LibreTranslate(self.base + "/", "cle-libre")}, quiet_logger())

    async def test_deepl_success(self) -> None:
        result = await self.hub.translate("deepl", "Hello world", "fr")
        self.assertEqual((result.text, result.source, result.provider), ("Bonjour le monde", "en", "deepl"))
        path, headers, body = FakeTranslator.seen[0]
        self.assertEqual(path, "/v2/translate")
        self.assertEqual(headers["authorization"], "DeepL-Auth-Key cle-secrete:fx")
        self.assertEqual(body, {"text": ["Hello world"], "target_lang": "FR"})

    async def test_libretranslate_success(self) -> None:
        result = await self.hub.translate("libretranslate", "Bonjour le monde", "en")
        self.assertEqual((result.text, result.source, result.provider), ("Hello world", "fr", "libretranslate"))
        path, _headers, body = FakeTranslator.seen[0]
        self.assertEqual(path, "/translate")
        self.assertEqual(body, {"q": "Bonjour le monde", "source": "auto", "target": "en", "format": "text", "api_key": "cle-libre"})

    async def test_errors_become_unavailable(self) -> None:
        for mode in ("error", "garbage"):
            FakeTranslator.mode = mode
            for provider in ("deepl", "libretranslate"):
                with self.assertRaises(TranslationUnavailable, msg=f"{provider} {mode}"):
                    await self.hub.translate(provider, "texte", "en")

    async def test_unreachable_service(self) -> None:
        hub = TranslationHub({"libretranslate": LibreTranslate("http://127.0.0.1:9", timeout=2)}, quiet_logger())
        with self.assertRaises(TranslationUnavailable):
            await hub.translate("libretranslate", "texte", "fr")

    async def test_absent_provider_and_language(self) -> None:
        empty = TranslationHub()
        self.assertEqual(empty.available, [])
        with self.assertRaises(TranslationUnavailable):
            await empty.translate("deepl", "texte", "fr")
        with self.assertRaises(TranslationUnavailable):
            await self.hub.translate("deepl", "texte", "de")
        self.assertEqual(FakeTranslator.seen, [])

    async def test_long_text_is_cut(self) -> None:
        await self.hub.translate("libretranslate", "a" * 10_000, "fr")
        self.assertEqual(len(FakeTranslator.seen[0][2]["q"]), 4000)

    def test_secret_conversations_and_empty_messages_are_never_translated(self) -> None:
        self.assertIsNone(translatable_text({"content": "", "encrypted": {"ciphertext": "abc", "nonce": "def", "sender_key_id": "1"}}))
        self.assertIsNone(translatable_text({"content": "texte en clair glissé", "encrypted": {"ciphertext": "abc"}}))
        self.assertIsNone(translatable_text({"content": "   "}))
        self.assertIsNone(translatable_text({}))
        self.assertEqual(translatable_text({"content": "  Bonjour  "}), "Bonjour")
        self.assertIsNone(translatable_text({"content": "le héros meurt", "spoiler": True}))
        self.assertIsNone(translatable_text({"content": "", "forwarded": {"content": "le héros meurt", "spoiler": True}}))
        self.assertEqual(translatable_text({"content": "Bonjour", "spoiler": "oui"}), "Bonjour")

    def test_hosts_and_free_endpoint(self) -> None:
        self.assertEqual(self.hub.available, ["deepl", "libretranslate"])
        self.assertEqual(self.hub.host("libretranslate"), "127.0.0.1")
        self.assertEqual(DeepL("abc:fx").host, "api-free.deepl.com")
        self.assertEqual(DeepL("abc").host, "api.deepl.com")


if __name__ == "__main__":
    unittest.main()
