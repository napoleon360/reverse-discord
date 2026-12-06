from __future__ import annotations

import ipaddress
import logging
import logging.handlers
import re
import sys
from collections.abc import Mapping
from dataclasses import dataclass
from pathlib import Path
from urllib.parse import urlsplit

from .ai import ExternalAi, ExternalAiError, external_from
from .audio_sources import find_ffmpeg
from .safe_fetch import DEFAULT_IMAGE_HOSTS
from .ytdlp import DISABLED_WORDS, DURATION_MAX_SECONDS, find_js_runtime, module_available

LOG_BYTES = 5 * 1024 * 1024
LOG_BACKUPS = 5
LEVELS = ("DEBUG", "INFO", "WARNING", "ERROR")
ENV_FILE = ".env"
ENV_FILE_MAX_BYTES = 64 * 1024
SNOWFLAKE = re.compile(r"^[1-9][0-9]{0,19}$")
HEALTH_HOST = "127.0.0.1"
TOKEN_FILE_MAX_BYTES = 4096
HOST_NAME = re.compile(r"^(?=.{1,253}$)(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.)+[a-z]{2,63}$")


class SettingsError(ValueError):
    pass


def _value(environ: Mapping[str, str], name: str) -> str | None:
    raw = environ.get(name)
    if raw is None:
        return None
    stripped = raw.strip()
    return stripped or None


def read_env_file(path: Path) -> dict[str, str]:
    if not path.is_file():
        return {}
    if path.stat().st_size > ENV_FILE_MAX_BYTES:
        raise SettingsError(f"{path.name} is larger than {ENV_FILE_MAX_BYTES} bytes")
    values: dict[str, str] = {}
    for number, raw in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), start=1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        if line.startswith("export "):
            line = line[len("export ") :].lstrip()
        key, separator, value = line.partition("=")
        key = key.strip()
        if not separator or not key.isidentifier():
            raise SettingsError(f"{path.name}, line {number}: expected NAME=value")
        value = value.strip()
        if len(value) >= 2 and value[0] == value[-1] and value[0] in "\"'":
            value = value[1:-1]
        values[key] = value
    return values


def supervised(environ: Mapping[str, str]) -> bool:
    return (_value(environ, "NEX_SUPERVISED") or "") == "1"


def merged_environment(environ: Mapping[str, str], cwd: Path) -> dict[str, str]:
    present = {key: value for key, value in environ.items() if value.strip()}
    return {**read_env_file(cwd / ENV_FILE), **present}


def read_token_file(path_text: str) -> str:
    path = Path(path_text)
    try:
        if path.stat().st_size > TOKEN_FILE_MAX_BYTES:
            raise SettingsError(f"RCORD_BOT_TOKEN_FILE is larger than {TOKEN_FILE_MAX_BYTES} bytes")
        token = path.read_text(encoding="utf-8-sig").strip()
    except OSError as error:
        raise SettingsError(f"RCORD_BOT_TOKEN_FILE cannot be read: {error.strerror or error}") from error
    if not token:
        raise SettingsError("RCORD_BOT_TOKEN_FILE is empty")
    return token


def read_key_file(name: str, path_text: str) -> str:
    path = Path(path_text)
    try:
        if path.stat().st_size > TOKEN_FILE_MAX_BYTES:
            raise SettingsError(f"{name} is larger than {TOKEN_FILE_MAX_BYTES} bytes")
        key = path.read_text(encoding="utf-8-sig").strip()
    except OSError as error:
        raise SettingsError(f"{name} cannot be read: {error.strerror or error}") from error
    if not key:
        raise SettingsError(f"{name} is empty")
    return key


def external_ai(environ: Mapping[str, str]) -> ExternalAi | None:
    key_file = _value(environ, "NEX_AI_EXTERNAL_KEY_FILE")
    key = _value(environ, "NEX_AI_EXTERNAL_KEY") or (None if key_file is None else read_key_file("NEX_AI_EXTERNAL_KEY_FILE", key_file))
    try:
        return external_from(_value(environ, "NEX_AI_EXTERNAL_URL"), _value(environ, "NEX_AI_EXTERNAL_MODEL"), key)
    except ExternalAiError as error:
        raise SettingsError(str(error)) from error


def _https_or_local(name: str, url: str) -> str:
    parts = urlsplit(url)
    if parts.scheme not in ("https", "http") or not parts.hostname:
        raise SettingsError(f"{name} must be an http(s) URL, got {url!r}")
    if parts.scheme == "http" and parts.hostname not in ("localhost", "127.0.0.1", "::1"):
        raise SettingsError(f"{name} must use https outside this machine, got {url!r}")
    if parts.username or parts.password:
        raise SettingsError(f"{name} must not carry credentials")
    return url.rstrip("/")


def _image_hosts(text: str) -> tuple[str, ...]:
    if text.lower() in ("aucun", "none"):
        return ()
    hosts: list[str] = []
    for raw in text.split(","):
        host = raw.strip().lower().rstrip(".")
        if not host:
            continue
        if not HOST_NAME.fullmatch(host):
            raise SettingsError(f"NEX_XP_IMAGE_HOSTS holds an invalid host name: {raw.strip()!r}")
        hosts.append(host)
    return tuple(dict.fromkeys(hosts))


def _owner_ids(text: str | None) -> frozenset[str]:
    if text is None:
        return frozenset()
    found: list[str] = []
    for raw in re.split(r"[\s,;]+", text):
        if not raw:
            continue
        if not SNOWFLAKE.fullmatch(raw):
            raise SettingsError(f"NEX_OWNER_IDS holds an invalid user id: {raw!r}")
        found.append(raw)
    return frozenset(found)


def _health_host(text: str | None) -> str:
    if text is None:
        return HEALTH_HOST
    if text.lower() == "localhost":
        return "127.0.0.1"
    try:
        return str(ipaddress.ip_address(text))
    except ValueError as error:
        raise SettingsError(f"HEALTHCHECK_HOST must be an IP address such as 127.0.0.1, got {text!r}") from error


def _health_port(text: str | None) -> int | None:
    if text is None:
        return None
    if not text.isdigit() or not 1 <= int(text) <= 65535:
        raise SettingsError("HEALTHCHECK_PORT must be a port number from 1 to 65535")
    return int(text)


@dataclass(frozen=True)
class Settings:
    token: str
    instance_url: str
    data_dir: Path
    log_dir: Path
    log_level: str = "INFO"
    allow_insecure: bool = False
    deepl_key: str | None = None
    deepl_url: str | None = None
    libretranslate_url: str | None = None
    libretranslate_key: str | None = None
    backup_hours: int = 24
    image_hosts: tuple[str, ...] = DEFAULT_IMAGE_HOSTS
    ffmpeg: str | None = None
    music_dir: Path | None = None
    web_music: bool = False
    js_runtime: str | None = None
    js_disabled: bool = False
    music_max_seconds: int = DURATION_MAX_SECONDS
    ai_external: ExternalAi | None = None
    owner_ids: frozenset[str] = frozenset()
    health_host: str = HEALTH_HOST
    health_port: int | None = None
    supervised: bool = False

    @property
    def database(self) -> Path:
        return self.data_dir / "nex.db"

    @property
    def backups(self) -> Path:
        return self.data_dir / "backups"

    @property
    def lock_file(self) -> Path:
        return self.data_dir / "nex.lock"

    @classmethod
    def from_env(cls, environ: Mapping[str, str], cwd: Path | None = None) -> Settings:
        watched = supervised(environ)
        token_file = _value(environ, "RCORD_BOT_TOKEN_FILE")
        if watched:
            token = _value(environ, "RCORD_BOT_TOKEN") or (None if token_file is None else read_token_file(token_file))
            url = _value(environ, "RCORD_URL")
        else:
            token = _value(environ, "NEX_TOKEN") or _value(environ, "RCORD_BOT_TOKEN") or (None if token_file is None else read_token_file(token_file))
            url = _value(environ, "NEX_INSTANCE_URL") or _value(environ, "RCORD_URL")
        if token is None:
            raise SettingsError("NEX_TOKEN (or RCORD_BOT_TOKEN, or RCORD_BOT_TOKEN_FILE) is required: copy the bot token from the rcord Developer Portal")
        if url is None:
            raise SettingsError("NEX_INSTANCE_URL (or RCORD_URL) is required, for example https://chat.example.org")
        base = cwd or Path.cwd()
        data_dir = Path(_value(environ, "NEX_DATA_DIR") or str(base / "data"))
        if not data_dir.is_absolute():
            data_dir = base / data_dir
        log_dir = Path(_value(environ, "NEX_LOG_DIR") or str(base / "logs"))
        if not log_dir.is_absolute():
            log_dir = base / log_dir
        level = (_value(environ, "NEX_LOG_LEVEL") or "INFO").upper()
        if level not in LEVELS:
            raise SettingsError(f"NEX_LOG_LEVEL must be one of {', '.join(LEVELS)}")
        insecure = (_value(environ, "NEX_ALLOW_INSECURE") or "").lower() in ("1", "true", "yes", "oui")
        deepl_url = _value(environ, "NEX_DEEPL_URL")
        libre_url = _value(environ, "NEX_LIBRETRANSLATE_URL")
        hosts_text = _value(environ, "NEX_XP_IMAGE_HOSTS")
        image_hosts = DEFAULT_IMAGE_HOSTS if hosts_text is None else _image_hosts(hosts_text)
        music_text = _value(environ, "NEX_MUSIC_DIR")
        music_dir = Path(music_text) if music_text else data_dir / "musique"
        if not music_dir.is_absolute():
            music_dir = base / music_dir
        ffmpeg_text = _value(environ, "NEX_FFMPEG")
        ffmpeg = find_ffmpeg(ffmpeg_text)
        if ffmpeg_text is not None and ffmpeg is None and ffmpeg_text.lower() not in ("aucun", "none", "off", "0", "non", "no"):
            raise SettingsError("NEX_FFMPEG must name the ffmpeg program, its full path, or aucun to disable it")
        web_text = _value(environ, "NEX_YTDLP")
        web_music = module_available() if web_text is None else web_text.lower() not in DISABLED_WORDS
        if web_music and not module_available():
            raise SettingsError("NEX_YTDLP asks for web music but the yt-dlp module is not installed in this Python: run run-nex.ps1 or pip install yt-dlp")
        js_text = _value(environ, "NEX_YTDLP_JS")
        js_runtime = find_js_runtime(js_text) if web_music else None
        if web_music and js_text is not None and js_runtime is None and js_text.lower() not in DISABLED_WORDS:
            raise SettingsError("NEX_YTDLP_JS must name deno, node, bun or quickjs (or its full path), or aucun to disable it")
        minutes_text = _value(environ, "NEX_MUSIC_MAX_MINUTES") or str(DURATION_MAX_SECONDS // 60)
        if not minutes_text.isdigit() or not 1 <= int(minutes_text) <= 720:
            raise SettingsError("NEX_MUSIC_MAX_MINUTES must be a whole number of minutes from 1 to 720")
        hours_text = _value(environ, "NEX_BACKUP_HOURS") or "24"
        if not hours_text.isdigit() or not 1 <= int(hours_text) <= 168:
            raise SettingsError("NEX_BACKUP_HOURS must be a whole number of hours from 1 to 168")
        return cls(
            token=token,
            instance_url=url.rstrip("/"),
            data_dir=data_dir,
            log_dir=log_dir,
            log_level=level,
            allow_insecure=insecure,
            deepl_key=_value(environ, "NEX_DEEPL_KEY"),
            deepl_url=None if deepl_url is None else _https_or_local("NEX_DEEPL_URL", deepl_url),
            libretranslate_url=None if libre_url is None else _https_or_local("NEX_LIBRETRANSLATE_URL", libre_url),
            libretranslate_key=_value(environ, "NEX_LIBRETRANSLATE_KEY"),
            backup_hours=int(hours_text),
            image_hosts=image_hosts,
            ffmpeg=ffmpeg,
            music_dir=music_dir,
            web_music=web_music,
            js_runtime=js_runtime,
            js_disabled=js_text is not None and js_text.lower() in DISABLED_WORDS,
            ai_external=external_ai(environ),
            music_max_seconds=int(minutes_text) * 60,
            owner_ids=_owner_ids(_value(environ, "NEX_OWNER_IDS")),
            health_host=_health_host(_value(environ, "HEALTHCHECK_HOST")),
            health_port=_health_port(_value(environ, "HEALTHCHECK_PORT")),
            supervised=watched,
        )


class _Redact(logging.Filter):
    def __init__(self, secrets: tuple[str, ...]) -> None:
        super().__init__()
        self._secrets = tuple(secret for secret in secrets if len(secret) >= 6)

    def filter(self, record: logging.LogRecord) -> bool:
        if self._secrets:
            message = record.getMessage()
            hidden = message
            for secret in self._secrets:
                hidden = hidden.replace(secret, "***")
            if hidden != message:
                record.msg = hidden
                record.args = None
        return True


def configure_logging(settings: Settings, *, console: bool = True) -> logging.Logger:
    settings.log_dir.mkdir(parents=True, exist_ok=True)
    root = logging.getLogger("nex")
    root.setLevel(settings.log_level)
    for handler in list(root.handlers):
        root.removeHandler(handler)
        handler.close()
    formatter = logging.Formatter("%(asctime)s %(levelname)s %(name)s: %(message)s")
    redact = _Redact(tuple(secret for secret in (settings.token, settings.deepl_key, settings.libretranslate_key) if secret))
    rotating = logging.handlers.RotatingFileHandler(settings.log_dir / "nex.log", maxBytes=LOG_BYTES, backupCount=LOG_BACKUPS, encoding="utf-8")
    rotating.setFormatter(formatter)
    rotating.addFilter(redact)
    root.addHandler(rotating)
    if console:
        stream = logging.StreamHandler(sys.stderr)
        stream.setFormatter(formatter)
        stream.addFilter(redact)
        root.addHandler(stream)
    sdk = logging.getLogger("rcord_bot")
    sdk.setLevel(settings.log_level)
    for handler in list(sdk.handlers):
        sdk.removeHandler(handler)
    for handler in root.handlers:
        sdk.addHandler(handler)
    sdk.propagate = False
    root.propagate = False
    return root
