from __future__ import annotations

import functools
import re
from urllib.parse import urlsplit, urlunsplit

from .error_codes import ErrorCodes


class Intents:
    GUILDS = 1 << 0
    GUILD_MEMBERS = 1 << 1
    GUILD_VOICE_STATES = 1 << 7
    GUILD_MESSAGES = 1 << 9
    GUILD_REACTIONS = 1 << 10
    DIRECT_MESSAGES = 1 << 12
    MESSAGE_CONTENT = 1 << 15


DEFAULT_INTENTS = Intents.GUILDS | Intents.GUILD_MESSAGES


class MessageFlags:
    IS_COMPONENTS_V2 = 1 << 15


class Opcode:
    DISPATCH = 0
    HEARTBEAT = 1
    IDENTIFY = 2
    PRESENCE_UPDATE = 3
    VOICE_STATE_UPDATE = 4
    RESUME = 6
    RECONNECT = 7
    INVALID_SESSION = 9
    HELLO = 10
    HEARTBEAT_ACK = 11


class CloseCode:
    RATE_LIMITED = 4008
    HEARTBEAT_TIMEOUT = 4009
    SESSION_REPLACED = 4010
    RECONNECT_BACKOFF = 4013
    TOO_MANY_SESSIONS = 4014
    SHARD_REFUSED = 4015
    SHARD_REPLACED = 4016
    SHARD_CONFLICT = 4017


class Permissions:
    VIEW_CHANNEL = 1 << 0
    SEND_MESSAGES = 1 << 1
    MANAGE_MESSAGES = 1 << 2
    CONNECT = 1 << 3
    SPEAK = 1 << 4
    MUTE_MEMBERS = 1 << 5
    MOVE_MEMBERS = 1 << 6
    MANAGE_CHANNELS = 1 << 7
    MANAGE_GUILD = 1 << 8
    KICK_MEMBERS = 1 << 9
    BAN_MEMBERS = 1 << 10
    ADMINISTRATOR = 1 << 11
    ATTACH_FILES = 1 << 12
    ADD_REACTIONS = 1 << 13
    STREAM = 1 << 14
    MENTION_EVERYONE = 1 << 15
    DEAFEN_MEMBERS = 1 << 16
    MODERATE_MEMBERS = 1 << 17
    VIEW_AUDIT_LOG = 1 << 18
    PRIORITY_SPEAKER = 1 << 19
    MANAGE_WEBHOOKS = 1 << 20
    MANAGE_NICKNAMES = 1 << 21
    MANAGE_ROLES = 1 << 22
    USE_SOUNDBOARD = 1 << 23
    USE_EXTERNAL_APPS = 1 << 24


CHANNEL_SCOPED_PERMISSIONS = (
    Permissions.VIEW_CHANNEL
    | Permissions.SEND_MESSAGES
    | Permissions.MANAGE_MESSAGES
    | Permissions.CONNECT
    | Permissions.SPEAK
    | Permissions.MUTE_MEMBERS
    | Permissions.DEAFEN_MEMBERS
    | Permissions.MOVE_MEMBERS
    | Permissions.ATTACH_FILES
    | Permissions.ADD_REACTIONS
    | Permissions.STREAM
    | Permissions.MENTION_EVERYONE
    | Permissions.PRIORITY_SPEAKER
    | Permissions.MANAGE_ROLES
    | Permissions.USE_SOUNDBOARD
    | Permissions.USE_EXTERNAL_APPS
)


class CommandType:
    CHAT_INPUT = 1
    USER = 2
    MESSAGE = 3


class OverwriteType:
    ROLE = 0
    MEMBER = 1


TIMEOUT_MIN_SECONDS = 10
TIMEOUT_MAX_SECONDS = 2_419_200
TIMEOUT_PRESETS: tuple[int, ...] = (60, 300, 600, 3_600, 86_400, 604_800)
AUDIT_REASON_MAX = 512

def _union(left: int, right: int) -> int:
    return left | right


ALL_PERMISSIONS: int = functools.reduce(_union, (value for name, value in vars(Permissions).items() if name.isupper() and isinstance(value, int)), 0)


def has_permission(granted: int, wanted: int) -> bool:
    if granted & Permissions.ADMINISTRATOR:
        return True
    return granted & wanted == wanted


class RateLimits:
    BOT_REST_REQUESTS = 20
    BOT_REST_WINDOW = 10.0
    GATEWAY_FRAMES_PER_MINUTE = 120
    GATEWAY_SESSIONS_MAX = 2
    IDENTIFY_BURST = 3
    IDENTIFY_WINDOW = 30.0
    INTERACTION_DEADLINE = 5.0
    CONTEXT_MENU_DEADLINE = 3.0
    INTERACTION_TOKEN_TTL = 900.0
    AUTOCOMPLETE_WAIT = 3.0
    FOLLOWUPS_MAX = 10
    PERSONAL_FOLLOWUPS_MAX = 5
    MODAL_TTL = 600.0
    DM_OPENS_PER_MINUTE = 5
    DM_MESSAGES_PER_SECOND = 1
    BOT_FILES_PER_MINUTE = 60


TERMINAL_VOICE_CODES = frozenset(
    {
        ErrorCodes.BOT_VOICE_REFUSED,
        ErrorCodes.BOT_VOICE_CROWDED,
        ErrorCodes.VOICE_CHANNEL_FULL,
        ErrorCodes.TIMED_OUT,
        ErrorCodes.NOT_FOUND,
    }
)


RCORD_EPOCH_MS = 1_767_225_600_000
API_PREFIX = "/api/v1"


def snowflake_time(snowflake: str | int) -> int:
    return (int(snowflake) >> 22) + RCORD_EPOCH_MS


def normalize_base_url(raw: str) -> str:
    trimmed = raw.strip().rstrip("/")
    parts = urlsplit(trimmed)
    if parts.scheme not in ("http", "https") or not parts.netloc:
        raise ValueError(f"base_url must start with http:// or https://, got {raw}")
    if trimmed.endswith(API_PREFIX):
        trimmed = trimmed[: -len(API_PREFIX)]
    return trimmed


_LOOPBACK_V4 = re.compile(r"127(\.\d{1,3}){3}")
_WEBHOOK_TOKEN_PATH = re.compile(r"^(/?webhooks/[^/?#]+/)([^/?#]+)")


def is_loopback_host(host: str | None) -> bool:
    if host is None:
        return False
    lowered = host.lower()
    return lowered in ("localhost", "::1", "[::1]") or lowered.endswith(".localhost") or _LOOPBACK_V4.fullmatch(lowered) is not None


def is_cleartext_remote(url: str) -> bool:
    parts = urlsplit(url)
    return parts.scheme in ("http", "ws") and not is_loopback_host(parts.hostname)


def require_secure_transport(url: str, allow_insecure: bool) -> None:
    if not allow_insecure and is_cleartext_remote(url):
        raise ValueError(f"{urlsplit(url).netloc} is not loopback: a bot token only travels over https:// and wss://, pass allow_insecure=True only on a trusted test network")


def webhook_secret_of(path: str) -> str | None:
    found = _WEBHOOK_TOKEN_PATH.match(path)
    return None if found is None else found.group(2)


def redact_path(path: str) -> str:
    return _WEBHOOK_TOKEN_PATH.sub(r"\1***", path, count=1)


def has_dot_segment(path: str) -> bool:
    route = re.split(r"[?#]", path, maxsplit=1)[0]
    for part in route.split("/"):
        plain = re.sub(r"(?i)%2e", ".", part)
        if plain in (".", ".."):
            return True
    return False


def gateway_url_of(base_url: str) -> str:
    parts = urlsplit(normalize_base_url(base_url))
    scheme = "wss" if parts.scheme == "https" else "ws"
    path = parts.path.rstrip("/") + "/gateway"
    return urlunsplit((scheme, parts.netloc, path, "", ""))


class VoiceLimits:
    FRAME_MS = 20
    PACKET_MAX_BYTES = 1276
    FRAMES_PER_SECOND = 50
    BURST = 10


OPUS_SILENCE = bytes([0xF8, 0xFF, 0xFE])


def _frame_duration_us(config: int) -> int:
    if config <= 11:
        return (10_000, 20_000, 40_000, 60_000)[config % 4]
    if config <= 15:
        return (10_000, 20_000)[config % 2]
    return (2_500, 5_000, 10_000, 20_000)[config % 4]


def opus_packet_duration_us(packet: bytes) -> int | None:
    if not packet:
        return None
    toc = packet[0]
    frame = _frame_duration_us(toc >> 3)
    code = toc & 0b11
    frames = 1
    if code == 1:
        if len(packet) % 2 == 0:
            return None
        frames = 2
    elif code == 2:
        if len(packet) < 2:
            return None
        first = packet[1]
        if first >= 252:
            if len(packet) < 3:
                return None
            length, header = first + 4 * packet[2], 3
        else:
            length, header = first, 2
        if length > 1275 or header + length > len(packet):
            return None
        frames = 2
    elif code == 3:
        if len(packet) < 2:
            return None
        frames = packet[1] & 0b0011_1111
        if frames == 0:
            return None
    total = frame * frames
    return total if total <= 120_000 else None


def is_bot_opus_packet(packet: bytes) -> bool:
    return 1 <= len(packet) <= VoiceLimits.PACKET_MAX_BYTES and opus_packet_duration_us(packet) == 20_000


def voice_url_of(base_url: str, endpoint: str) -> str:
    parts = urlsplit(normalize_base_url(base_url))
    scheme = "wss" if parts.scheme == "https" else "ws"
    path = endpoint if endpoint.startswith("/") else f"/{endpoint}"
    return urlunsplit((scheme, parts.netloc, path, "", ""))
