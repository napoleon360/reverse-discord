from __future__ import annotations

import asyncio
import json
import logging
import urllib.error
import urllib.request
from collections.abc import Mapping
from dataclasses import dataclass
from typing import Any, Protocol, cast
from urllib.parse import urlsplit

from .config import Settings

TEXT_MAX = 4_000
RESPONSE_MAX = 1 << 20
TIMEOUT_SECONDS = 10.0
PROVIDERS: tuple[str, ...] = ("deepl", "libretranslate")
DEEPL_TARGETS = {"fr": "FR", "en": "EN-GB"}
USER_AGENT = "nex-rcord-translation"


def translatable_text(message: Mapping[str, object]) -> str | None:
    if message.get("encrypted") is not None or message.get("spoiler") is True:
        return None
    content = message.get("content")
    if not isinstance(content, str) or not content.strip():
        return None
    return content.strip()


class TranslationUnavailable(Exception):
    pass


@dataclass(frozen=True)
class Translation:
    text: str
    source: str | None
    provider: str


def _post_json(url: str, body: Mapping[str, object], headers: Mapping[str, str], timeout: float) -> Any:
    request = urllib.request.Request(
        url,
        data=json.dumps(body).encode("utf-8"),
        method="POST",
        headers={"Content-Type": "application/json", "Accept": "application/json", "User-Agent": USER_AGENT, **headers},
    )
    try:
        with urllib.request.urlopen(request, timeout=timeout) as response:
            raw: bytes = response.read(RESPONSE_MAX + 1)
    except urllib.error.HTTPError as error:
        raise TranslationUnavailable(f"HTTP {error.code} from {urlsplit(url).hostname}") from error
    except (urllib.error.URLError, TimeoutError, OSError) as error:
        raise TranslationUnavailable(f"{urlsplit(url).hostname} unreachable: {error}") from error
    if len(raw) > RESPONSE_MAX:
        raise TranslationUnavailable("translation response too large")
    try:
        return json.loads(raw.decode("utf-8"))
    except (UnicodeDecodeError, ValueError) as error:
        raise TranslationUnavailable("translation response is not JSON") from error


def _mapping(value: object) -> Mapping[str, Any] | None:
    return cast("Mapping[str, Any]", value) if isinstance(value, Mapping) else None


class Provider(Protocol):
    @property
    def name(self) -> str: ...

    @property
    def host(self) -> str: ...

    def translate(self, text: str, target: str) -> Translation: ...


class DeepL:
    def __init__(self, key: str, base_url: str | None = None, timeout: float = TIMEOUT_SECONDS) -> None:
        self._key = key
        default = "https://api-free.deepl.com" if key.endswith(":fx") else "https://api.deepl.com"
        self._url = (base_url or default).rstrip("/") + "/v2/translate"
        self._timeout = timeout

    @property
    def name(self) -> str:
        return "deepl"

    @property
    def host(self) -> str:
        return urlsplit(self._url).hostname or self._url

    def translate(self, text: str, target: str) -> Translation:
        payload = _mapping(_post_json(self._url, {"text": [text], "target_lang": DEEPL_TARGETS[target]}, {"Authorization": f"DeepL-Auth-Key {self._key}"}, self._timeout))
        translations: object = None if payload is None else payload.get("translations")
        if not isinstance(translations, list) or not translations:
            raise TranslationUnavailable("DeepL answered without translations")
        first = _mapping(cast("list[object]", translations)[0])
        translated: object = None if first is None else first.get("text")
        if first is None or not isinstance(translated, str):
            raise TranslationUnavailable("DeepL answered without text")
        detected: object = first.get("detected_source_language")
        return Translation(translated, detected.lower() if isinstance(detected, str) and detected else None, self.name)


class LibreTranslate:
    def __init__(self, url: str, key: str | None = None, timeout: float = TIMEOUT_SECONDS) -> None:
        self._url = url.rstrip("/") + "/translate"
        self._key = key
        self._timeout = timeout

    @property
    def name(self) -> str:
        return "libretranslate"

    @property
    def host(self) -> str:
        return urlsplit(self._url).hostname or self._url

    def translate(self, text: str, target: str) -> Translation:
        body: dict[str, object] = {"q": text, "source": "auto", "target": target, "format": "text"}
        if self._key:
            body["api_key"] = self._key
        payload = _mapping(_post_json(self._url, body, {}, self._timeout))
        translated: object = None if payload is None else payload.get("translatedText")
        if payload is None or not isinstance(translated, str):
            raise TranslationUnavailable("LibreTranslate answered without translatedText")
        detected = _mapping(payload.get("detectedLanguage"))
        language: object = None if detected is None else detected.get("language")
        return Translation(translated, language if isinstance(language, str) and language else None, self.name)


class TranslationHub:
    def __init__(self, providers: Mapping[str, Provider] | None = None, logger: logging.Logger | None = None) -> None:
        self._providers: dict[str, Provider] = dict(providers or {})
        self._log = logger or logging.getLogger("nex.translate")

    @classmethod
    def from_settings(cls, settings: Settings) -> TranslationHub:
        providers: dict[str, Provider] = {}
        if settings.deepl_key:
            providers["deepl"] = DeepL(settings.deepl_key, settings.deepl_url)
        if settings.libretranslate_url:
            providers["libretranslate"] = LibreTranslate(settings.libretranslate_url, settings.libretranslate_key)
        return cls(providers)

    @property
    def available(self) -> list[str]:
        return [name for name in PROVIDERS if name in self._providers]

    def host(self, name: str) -> str | None:
        provider = self._providers.get(name)
        return None if provider is None else provider.host

    async def translate(self, name: str, text: str, target: str) -> Translation:
        provider = self._providers.get(name)
        if provider is None:
            raise TranslationUnavailable(f"provider {name} is not configured")
        if target not in DEEPL_TARGETS:
            raise TranslationUnavailable(f"unsupported target language {target}")
        try:
            return await asyncio.to_thread(provider.translate, text[:TEXT_MAX], target)
        except TranslationUnavailable as error:
            self._log.warning("translation through %s failed: %s", name, error)
            raise
