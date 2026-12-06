from __future__ import annotations

import http.client
import ipaddress
import socket
import ssl
from collections.abc import Callable
from dataclasses import dataclass
from urllib.parse import urlsplit

from .errors import InvalidArgument

FETCH_BYTES_MAX = 2 * 1024 * 1024
IMAGE_BYTES_MAX = 5 * 1024 * 1024
HTTPS_PORT = 443
DEFAULT_IMAGE_HOSTS: tuple[str, ...] = (
    "i.imgur.com",
    "images.unsplash.com",
    "upload.wikimedia.org",
    "cdn.discordapp.com",
    "media.discordapp.net",
    "i.ibb.co",
    "raw.githubusercontent.com",
)
FETCH_TIMEOUT = 5.0
URL_MAX = 400
Resolver = Callable[[str, int], list[str]]


@dataclass(frozen=True)
class Target:
    scheme: str
    host: str
    port: int
    path: str


def system_resolver(host: str, port: int) -> list[str]:
    found = socket.getaddrinfo(host, port, type=socket.SOCK_STREAM)
    return list(dict.fromkeys(str(entry[4][0]) for entry in found))


def is_public(address: str) -> bool:
    try:
        parsed = ipaddress.ip_address(address.split("%", 1)[0])
    except ValueError:
        return False
    if isinstance(parsed, ipaddress.IPv6Address) and parsed.ipv4_mapped is not None:
        parsed = parsed.ipv4_mapped
    return parsed.is_global and not (parsed.is_multicast or parsed.is_reserved or parsed.is_loopback or parsed.is_link_local or parsed.is_private or parsed.is_unspecified)


def parse_target(url: str, schemes: tuple[str, ...] = ("http", "https"), max_length: int = URL_MAX) -> Target:
    text = url.strip()
    if not text or len(text) > max_length or any(char.isspace() for char in text):
        raise InvalidArgument("welcome.url_invalid")
    try:
        parts = urlsplit(text)
        port = parts.port
    except ValueError as error:
        raise InvalidArgument("welcome.url_invalid") from error
    if parts.scheme not in schemes or not parts.hostname or parts.username is not None or parts.password is not None:
        raise InvalidArgument("welcome.url_invalid")
    path = parts.path or "/"
    if parts.query:
        path += "?" + parts.query
    return Target(parts.scheme, parts.hostname.lower(), port or (443 if parts.scheme == "https" else 80), path)


def public_addresses(target: Target, resolver: Resolver) -> list[str]:
    try:
        addresses = resolver(target.host, target.port)
    except (OSError, UnicodeError) as error:
        raise InvalidArgument("welcome.url_unreachable") from error
    if not addresses or not all(is_public(address) for address in addresses):
        raise InvalidArgument("welcome.url_private")
    return addresses


def fetch_public(url: str, *, resolver: Resolver = system_resolver, max_bytes: int = FETCH_BYTES_MAX, timeout: float = FETCH_TIMEOUT, schemes: tuple[str, ...] = ("http", "https")) -> bytes | None:
    try:
        target = parse_target(url, schemes)
        address = public_addresses(target, resolver)[0]
    except InvalidArgument:
        return None
    try:
        raw = socket.create_connection((address, target.port), timeout=timeout)
    except OSError:
        return None
    connection = http.client.HTTPConnection(target.host, target.port, timeout=timeout)
    try:
        if target.scheme == "https":
            context = ssl.create_default_context()
            connection.sock = context.wrap_socket(raw, server_hostname=target.host)
        else:
            connection.sock = raw
        default_port = 443 if target.scheme == "https" else 80
        host_header = target.host if target.port == default_port else f"{target.host}:{target.port}"
        connection.request("GET", target.path, headers={"Host": host_header, "User-Agent": "nex-rcord", "Accept": "image/png,image/*;q=0.8"})
        response = connection.getresponse()
        if response.status != 200:
            return None
        declared = response.getheader("Content-Length")
        if declared is not None and declared.isdigit() and int(declared) > max_bytes:
            return None
        data = response.read(max_bytes + 1)
    except (OSError, ssl.SSLError, http.client.HTTPException, ValueError):
        return None
    finally:
        connection.close()
        raw.close()
    return None if len(data) > max_bytes else data


def image_host_allowed(target: Target, hosts: tuple[str, ...]) -> bool:
    return target.port == HTTPS_PORT and target.host in hosts


def check_image_url(url: str, hosts: tuple[str, ...], resolver: Resolver = system_resolver) -> Target:
    text = url.strip()
    if text.lower().startswith("http://"):
        raise InvalidArgument("levels.background_https")
    try:
        target = parse_target(text, ("https",))
    except InvalidArgument as error:
        raise InvalidArgument("levels.background_url") from error
    if not image_host_allowed(target, hosts):
        raise InvalidArgument("levels.background_host", host=target.host, hosts=", ".join(hosts) or "-")
    try:
        public_addresses(target, resolver)
    except InvalidArgument as error:
        raise InvalidArgument("levels.background_private" if error.key == "welcome.url_private" else "levels.background_unreachable") from error
    return target


def fetch_image(url: str) -> bytes | None:
    return fetch_public(url, max_bytes=IMAGE_BYTES_MAX, schemes=("https",))
