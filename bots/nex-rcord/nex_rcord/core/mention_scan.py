from __future__ import annotations

import ipaddress
import re
import unicodedata
from array import array
from dataclasses import dataclass, field
from typing import Final

MAX_DEPTH: Final = 6
ESCAPABLE: Final = frozenset(ord(char) for char in "\\*_~|`>@<#[]-")
LABEL_MAX: Final = 256
LINK_MAX: Final = 2048
STAMP_DIGITS_MAX: Final = 13
STAMP_LIMIT: Final = 8_640_000_000_000
TOKEN_DIGITS_MAX: Final = 20
EMOJI_NAME_MIN: Final = 2
EMOJI_NAME_MAX: Final = 32
URL_STOPS: Final = frozenset(ord(char) for char in "<>\"'`|")
URL_TRAILING: Final = frozenset(ord(char) for char in ".,;:!?'\")]")
AUTHORITY_ENDS: Final = frozenset(ord(char) for char in "/\\?#")
STAMP_STYLES: Final = frozenset(ord(char) for char in "tTdDfFR")
DELIMITER_MARKS: Final = frozenset(ord(char) for char in "*_~|")
SPACES: Final = frozenset([*range(0x09, 0x0E), 0x20, 0xA0, 0x1680, *range(0x2000, 0x200B), 0x2028, 0x2029, 0x202F, 0x205F, 0x3000, 0xFEFF])
FORBIDDEN_HOST: Final = frozenset(" #/:<>?@[\\]^|%\x7f")
SCHEME: Final = re.compile(r"^([A-Za-z][A-Za-z0-9+.-]*):")
IPV4_PART: Final = re.compile(r"^(0[xX][0-9a-fA-F]*|0[0-7]*|[1-9][0-9]*)$")
NUMERIC_LABEL: Final = re.compile(r"^(0[xX][0-9a-fA-F]*|[0-9]+)$")
DELIMITERS: Final = (("**", False), ("__", False), ("~~", False), ("||", False), ("*", True), ("_", True))
STAR_ITALIC: Final = ("*", True)

TEXT: Final = "text"
STAR_TEXT: Final = "star"
ITALIC: Final = "italic"
OTHER: Final = "other"


def _units(text: str) -> list[int]:
    return list(array("H", text.encode("utf-16-le")))


def _text(units: list[int]) -> str:
    return array("H", units).tobytes().decode("utf-16-le", "replace")


def _at(source: list[int], index: int) -> int | None:
    return source[index] if 0 <= index < len(source) else None


def _letter_or_number(char: str) -> bool:
    return unicodedata.category(char)[0] in "LN"


def _is_word(value: int | None) -> bool:
    if value is None or 0xD800 <= value < 0xE000:
        return False
    char = chr(value)
    return char == "_" or _letter_or_number(char)


def _is_space(value: int | None) -> bool:
    return value is not None and value in SPACES


def _is_digit(value: int | None) -> bool:
    return value is not None and ord("0") <= value <= ord("9")


def _word_code_point(source: list[int], index: int) -> bool:
    first = _at(source, index)
    if first is None:
        return False
    second = _at(source, index + 1)
    if 0xD800 <= first < 0xDC00 and second is not None and 0xDC00 <= second < 0xE000:
        char = chr(0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00))
    elif 0xD800 <= first < 0xE000:
        return False
    else:
        char = chr(first)
    return char == "_" or _letter_or_number(char)


def _starts(source: list[int], index: int, prefix: str) -> bool:
    if index < 0 or index + len(prefix) > len(source):
        return False
    return all(source[index + offset] == ord(char) for offset, char in enumerate(prefix))


def _index_of(source: list[int], mark: str, start: int) -> int | None:
    target = _units(mark)
    size = len(target)
    index = max(start, 0)
    while index + size <= len(source):
        if source[index : index + size] == target:
            return index
        index += 1
    return None


def _ipv4(host: str) -> bool:
    parts = host.split(".")
    if parts[-1] == "" and len(parts) > 1:
        parts = parts[:-1]
    if len(parts) > 4 or any(not IPV4_PART.match(part) for part in parts):
        return False
    numbers: list[int] = []
    for part in parts:
        if part.lower().startswith("0x"):
            numbers.append(int(part[2:] or "0", 16))
        elif len(part) > 1 and part.startswith("0"):
            numbers.append(int(part, 8))
        else:
            numbers.append(int(part))
    if any(number > 255 for number in numbers[:-1]):
        return False
    return numbers[-1] < 256 ** (5 - len(numbers))


def _percent_decoded(host: str) -> bytes:
    out = bytearray()
    index = 0
    while index < len(host):
        pair = host[index + 1 : index + 3]
        if host[index] == "%" and len(pair) == 2 and all(char in "0123456789abcdefABCDEF" for char in pair):
            out.append(int(pair, 16))
            index += 3
            continue
        out.extend(host[index].encode("utf-8"))
        index += 1
    return bytes(out)


def _domain(host: str) -> bool:
    try:
        decoded = _percent_decoded(host).decode("utf-8")
    except UnicodeDecodeError:
        return False
    if decoded.isascii():
        ascii_host = decoded.lower()
    else:
        try:
            ascii_host = decoded.encode("idna").decode("ascii").lower()
        except UnicodeError:
            return False
    if not ascii_host or any(char in FORBIDDEN_HOST or ord(char) < 0x20 for char in ascii_host):
        return False
    labels = ascii_host.split(".")
    for label in labels:
        if label.startswith("xn--"):
            try:
                label[4:].encode("ascii").decode("punycode")
            except UnicodeError:
                return False
    last = labels[-2] if labels[-1] == "" and len(labels) > 1 else labels[-1]
    if NUMERIC_LABEL.match(last):
        return _ipv4(ascii_host)
    return True


def valid_http_url(raw: str) -> bool:
    text = raw.strip("".join(chr(value) for value in range(0x21)))
    text = re.sub(r"[\t\n\r]", "", text)
    scheme = SCHEME.match(text)
    if scheme is None or scheme.group(1).lower() not in ("http", "https"):
        return False
    rest = text[scheme.end() :].lstrip("/\\")
    end = next((index for index, char in enumerate(rest) if char in "/\\?#"), len(rest))
    authority = rest[:end]
    host_port = authority.rsplit("@", 1)[-1] if "@" in authority else authority
    if host_port.startswith("["):
        close = host_port.find("]")
        if close == -1:
            return False
        inner = host_port[1:close]
        if "%" in inner:
            return False
        try:
            ipaddress.IPv6Address(inner)
        except ValueError:
            return False
        port = host_port[close + 1 :]
        if port and not port.startswith(":"):
            return False
        port = port[1:]
        host = None
    else:
        host, _, port = host_port.partition(":")
    if port and (not port.isascii() or not port.isdigit() or int(port) > 65535):
        return False
    if host is None:
        return True
    return host != "" and _domain(host)


def _safe_http(source: list[int]) -> bool:
    trimmed = _text(source).strip("".join(chr(value) for value in SPACES))
    return trimmed != "" and valid_http_url(trimmed)


@dataclass
class _Memo:
    known: dict[int, int | None] = field(default_factory=dict[int, int | None])
    run: tuple[int, int, int, list[int]] | None = None


@dataclass
class _Outline:
    first: str | None = None
    last: str | None = None

    def push(self, node: str) -> None:
        if self.first is None:
            self.first = node
        self.last = node


@dataclass(frozen=True)
class _Part:
    units: list[int]
    record: bool

    def slice(self, start: int, end: int, record: bool) -> _Part:
        return _Part(self.units[start:end], record)


@dataclass
class _Inline:
    found: list[str]

    def note(self, part: _Part, label: str) -> None:
        if part.record:
            self.found.append(label)

    def index_of(self, source: list[int], mark: str, start: int) -> int | None:
        return _index_of(source, mark, start)

    def blank(self, source: list[int], start: int, end: int) -> bool:
        return all(_is_space(source[index]) for index in range(start, end))

    def parse(self, part: _Part, depth: int) -> _Outline:
        memo = _Memo()
        outline = _Outline()
        buffered: str | None = None
        index = 0
        source = part.units
        while index < len(source):
            current = source[index]
            following = _at(source, index + 1)
            if current == ord("\\") and following is not None and following in ESCAPABLE:
                buffered = buffered or (STAR_TEXT if following == ord("*") else TEXT)
                index += 2
                continue
            matched = self.match_at(part, index, depth, memo)
            if matched is None:
                buffered = buffered or (STAR_TEXT if current == ord("*") else TEXT)
                index += 1
                continue
            if buffered is not None:
                outline.push(buffered)
                buffered = None
            outline.push(matched[0])
            index = matched[1]
        if buffered is not None:
            outline.push(buffered)
        return outline

    def match_at(self, part: _Part, index: int, depth: int, memo: _Memo) -> tuple[str, int] | None:
        current = part.units[index]
        if current == ord("`"):
            close = self.index_of(part.units, "`", index + 1)
            return None if close is None or close <= index + 1 else (OTHER, close + 1)
        if current == ord("h"):
            return self.match_link(part.units, index, memo)
        if current == ord("<"):
            return self.match_token(part, index)
        if current == ord("["):
            return self.match_masked(part.units, index)
        if current == ord("@"):
            return self.match_broadcast(part, index)
        if depth < MAX_DEPTH and current in DELIMITER_MARKS:
            return self.match_delimiter(part, index, depth, memo)
        return None

    def url_end(self, source: list[int], index: int, memo: _Memo) -> int:
        if memo.run is not None and memo.run[0] < index < memo.run[1]:
            start, tail, closers, balance = memo.run
            unbalanced = 0 if closers == 0 else balance[tail - start] - balance[index - start]
            return tail + min(closers, max(unbalanced, 0))
        end = index
        while end < len(source) and not _is_space(source[end]) and source[end] not in URL_STOPS:
            end += 1
        tail = end
        while tail > index and source[tail - 1] in URL_TRAILING:
            tail -= 1
        closers = 0
        while tail + closers < end and source[tail + closers] == ord(")"):
            closers += 1
        balance = [0]
        if closers > 0:
            for position in range(index, tail):
                step = 1 if source[position] == ord("(") else -1 if source[position] == ord(")") else 0
                balance.append(balance[-1] + step)
        memo.run = (index, tail, closers, balance)
        unbalanced = 0 if closers == 0 else balance[tail - index]
        return tail + min(closers, max(unbalanced, 0))

    def link_href(self, text: list[int]) -> bool:
        slashes = self.index_of(text, "//", 0)
        if slashes is None:
            return False
        start = slashes + 2
        while start < len(text) and text[start] in (ord("/"), ord("\\")):
            start += 1
        end = start
        while end < len(text) and text[end] not in AUTHORITY_ENDS:
            end += 1
        authority = text[:end]
        control_tail = bool(authority) and authority[-1] <= 0x1F
        if end < len(text) and not control_tail and not _safe_http(authority):
            return False
        return _safe_http(text)

    def match_link(self, source: list[int], index: int, memo: _Memo) -> tuple[str, int] | None:
        if _is_word(_at(source, index - 1)):
            return None
        head = 8 if _starts(source, index, "https://") else 7 if _starts(source, index, "http://") else 0
        first = _at(source, index + head)
        if head == 0 or first is None or _is_space(first) or first in URL_STOPS:
            return None
        end = self.url_end(source, index, memo)
        return (OTHER, end) if self.link_href(source[index:end]) else None

    def run_until(self, source: list[int], start: int, maximum: int, stops: frozenset[int], spaces: bool) -> int | None:
        index = start
        while index < len(source) and source[index] not in stops and not (spaces and _is_space(source[index])):
            if index - start >= maximum:
                return None
            index += 1
        return index

    def match_masked(self, source: list[int], index: int) -> tuple[str, int] | None:
        label_end = self.run_until(source, index + 1, LABEL_MAX, frozenset(_units("[]\n")), False)
        if label_end is None or label_end == index + 1 or _at(source, label_end) != ord("]"):
            return None
        if not _starts(source, label_end + 1, "(https://"):
            return None
        url_start = label_end + 2
        run_start = url_start + len("https://")
        url_end = self.run_until(source, run_start, LINK_MAX, frozenset(_units("()<>")), True)
        if url_end is None or url_end == run_start or _at(source, url_end) != ord(")"):
            return None
        if all(_is_space(value) for value in source[index + 1 : label_end]):
            return None
        return (OTHER, url_end + 1) if _safe_http(source[url_start:url_end]) else None

    def match_bracketed(self, source: list[int], index: int) -> tuple[str, int] | None:
        head = 8 if _starts(source, index + 1, "https://") else 7 if _starts(source, index + 1, "http://") else 0
        if head == 0:
            return None
        run_start = index + 1 + head
        end = self.run_until(source, run_start, LINK_MAX, frozenset(_units("<>")), True)
        if end is None or end == run_start or _at(source, end) != ord(">"):
            return None
        return (OTHER, end + 1) if _safe_http(source[index + 1 : end]) else None

    def digits(self, source: list[int], start: int, maximum: int) -> int | None:
        index = start
        while _is_digit(_at(source, index)):
            index += 1
        return index if start < index <= start + maximum else None

    def match_stamp(self, source: list[int], index: int) -> tuple[str, int] | None:
        if not _starts(source, index, "<t:"):
            return None
        signed = _at(source, index + 3) == ord("-")
        digits_start = index + 3 + int(signed)
        digits_end = self.digits(source, digits_start, STAMP_DIGITS_MAX)
        if digits_end is None:
            return None
        end = digits_end
        style = _at(source, end + 1)
        if _at(source, end) == ord(":") and style is not None and style in STAMP_STYLES:
            end += 2
        if _at(source, end) != ord(">"):
            return None
        value = int(_text(source[digits_start:digits_end]))
        return (OTHER, end + 1) if value <= STAMP_LIMIT else None

    def match_emoji(self, source: list[int], index: int) -> tuple[str, int] | None:
        animated = _at(source, index + 1) == ord("a")
        colon = index + 1 + int(animated)
        if _at(source, colon) != ord(":"):
            return None
        name_end = colon + 1
        while True:
            value = _at(source, name_end)
            if value is None or not (value < 128 and (chr(value).isalnum() or value == ord("_"))):
                break
            name_end += 1
        if not EMOJI_NAME_MIN <= name_end - colon - 1 <= EMOJI_NAME_MAX or _at(source, name_end) != ord(":"):
            return None
        digits_end = self.digits(source, name_end + 1, TOKEN_DIGITS_MAX)
        return (OTHER, digits_end + 1) if digits_end is not None and _at(source, digits_end) == ord(">") else None

    def match_token(self, part: _Part, index: int) -> tuple[str, int] | None:
        source = part.units
        following = _at(source, index + 1)
        if following == ord("t"):
            return self.match_stamp(source, index)
        if following == ord("h"):
            return self.match_bracketed(source, index)
        emoji = self.match_emoji(source, index)
        if emoji is not None:
            return emoji
        for prefix, kind in (("<@", "u"), ("<@&", "r"), ("<#", "c")):
            if not _starts(source, index, prefix):
                continue
            digits_end = self.digits(source, index + len(prefix), TOKEN_DIGITS_MAX)
            if digits_end is not None and _at(source, digits_end) == ord(">"):
                self.note(part, f"{kind}:{_text(source[index + len(prefix) : digits_end])}")
                return (OTHER, digits_end + 1)
        return None

    def match_broadcast(self, part: _Part, index: int) -> tuple[str, int] | None:
        source = part.units
        if _is_word(_at(source, index - 1)):
            return None
        for keyword in ("everyone", "here"):
            mark = "@" + keyword
            if _starts(source, index, mark):
                if _word_code_point(source, index + len(mark)):
                    return None
                self.note(part, keyword)
                return (OTHER, index + len(mark))
        return None

    def valid_span(self, source: list[int], start: int, close: int, mark: str, italic: bool) -> bool:
        if close <= start:
            return False
        if not italic:
            return not self.blank(source, start, close)
        if _is_space(source[start]) or _is_space(source[close - 1]):
            return False
        if mark == "_":
            return not _is_word(_at(source, start - 2)) and not _is_word(_at(source, close + 1))
        return True

    def trial(self, part: _Part, start: int, end: int, depth: int) -> _Outline:
        return self.parse(part.slice(start, end, False), depth + 1)

    def bold_close(self, part: _Part, start: int, depth: int, memo: _Memo, floor: int) -> int | None:
        key = start * 2 + depth - floor
        if key in memo.known:
            return memo.known[key]
        close = self.index_of(part.units, "**", start)
        if close is not None and _at(part.units, close + 2) == ord("*") and _at(part.units, close + 3) != ord("*") and depth + 1 < MAX_DEPTH:
            if self.trial(part, start, close + 1, depth).last == ITALIC:
                close += 1
        memo.known[key] = close
        return close

    def bold_chain(self, part: _Part, start: int, depth: int, memo: _Memo) -> int | None:
        walked: list[int] = []
        found: int | None = None
        cursor = start
        while True:
            key = -1 - cursor
            if key in memo.known:
                found = memo.known[key]
                break
            walked.append(key)
            if not _starts(part.units, cursor, "**"):
                found = cursor
                break
            close = self.bold_close(part, cursor + 2, depth + 1, memo, depth)
            following = None if close is None or self.blank(part.units, cursor + 2, close) else self.index_of(part.units, "*", close + 2)
            if following is None:
                break
            cursor = following
        for key in walked:
            memo.known[key] = found
        return found

    def italic_close(self, part: _Part, start: int, depth: int, memo: _Memo) -> int | None:
        naive = self.index_of(part.units, "*", start)
        if naive is None or _at(part.units, naive + 1) != ord("*") or self.valid_span(part.units, start, naive, "*", True):
            return naive
        chained = self.bold_chain(part, naive, depth, memo)
        return naive if chained is None else chained

    def wrapped(self, part: _Part, mark: str, italic: bool, start: int, close: int, depth: int) -> tuple[str, int]:
        self.parse(part.slice(start, close, part.record), depth + 1)
        return (ITALIC if italic else OTHER, close + len(mark))

    def match_delimiter(self, part: _Part, index: int, depth: int, memo: _Memo) -> tuple[str, int] | None:
        source = part.units
        for mark, italic in DELIMITERS:
            if not _starts(source, index, mark):
                continue
            start = index + len(mark)
            if mark == "**":
                close = self.bold_close(part, start, depth, memo, depth)
            elif (mark, italic) == STAR_ITALIC:
                close = self.italic_close(part, start, depth, memo)
            else:
                close = self.index_of(source, mark, start)
            if close is None or not self.valid_span(source, start, close, mark, italic):
                continue
            if mark == "**" and _at(source, start) == ord("*") and self.trial(part, start, close, depth).first == STAR_TEXT:
                wider_close = self.italic_close(part, index + 1, depth, memo)
                if wider_close is not None and wider_close + 1 > close + 2 and self.valid_span(source, index + 1, wider_close, "*", True):
                    return self.wrapped(part, "*", True, index + 1, wider_close, depth)
            return self.wrapped(part, mark, italic, start, close, depth)
        return None


def _rest_ok(line: list[int]) -> bool:
    return 0x2028 not in line and 0x2029 not in line and any(not _is_space(value) for value in line)


def _inline(inline: _Inline, lines: list[list[int]]) -> None:
    block: list[int] = []
    for position, line in enumerate(lines):
        if position > 0:
            block.append(ord("\n"))
        block.extend(line)
    if all(_is_space(value) for value in block):
        return
    inline.parse(_Part(block, True), 0)


def _text_blocks(inline: _Inline, segment: list[int]) -> None:
    newline = ord("\n")
    start, end = 0, len(segment)
    while start < end and segment[start] == newline:
        start += 1
    while end > start and segment[end - 1] == newline:
        end -= 1
    lines: list[list[int]] = []
    current: list[int] = []
    for value in segment[start:end]:
        if value == newline:
            lines.append(current)
            current = []
        else:
            current.append(value)
    lines.append(current)
    pending: list[list[int]] = []
    quote = False
    for line in lines:
        hashes = 0
        while hashes < len(line) and line[hashes] == ord("#"):
            hashes += 1
        heading = 1 <= hashes <= 3 and _at(line, hashes) == ord(" ") and _rest_ok(line[hashes + 1 :])
        subtext = not heading and _starts(line, 0, "-# ") and _rest_ok(line[3:])
        if heading or subtext:
            _inline(inline, pending)
            pending = []
            quote = False
            _inline(inline, [line[hashes + 1 :] if heading else line[3:]])
            continue
        quoted = [] if line == [ord(">")] else line[2:] if _starts(line, 0, "> ") else None
        if (quoted is not None) != quote:
            _inline(inline, pending)
            pending = []
            quote = quoted is not None
        pending.append(line if quoted is None else quoted)
    _inline(inline, pending)


def live_mentions(content: str) -> list[str]:
    units = _units(content.replace("\r\n", "\n").replace("\r", "\n"))
    inline = _Inline([])
    cursor = 0
    while True:
        opening = _index_of(units, "```", cursor)
        closing = None if opening is None else _index_of(units, "```", opening + 3)
        if opening is None or closing is None:
            break
        if opening > cursor:
            _text_blocks(inline, units[cursor:opening])
        cursor = closing + 3
    if cursor < len(units):
        _text_blocks(inline, units[cursor:])
    return inline.found
