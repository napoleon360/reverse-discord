from __future__ import annotations

import asyncio
import json
import os
import secrets
import unicodedata
from collections.abc import AsyncIterable, Iterable, Sequence
from dataclasses import dataclass
from pathlib import Path, PurePath
from typing import BinaryIO, cast

from .errors import BuilderError
from .models import AttachmentRef

FILES_PER_MESSAGE = 10
NAME_MAX = 255
DESCRIPTION_MAX = 1_024

FileSource = str | os.PathLike[str] | bytes | bytearray | memoryview | BinaryIO | AsyncIterable[bytes] | Iterable[bytes]

_CONTENT_TYPES = {
    "png": "image/png",
    "jpg": "image/jpeg",
    "jpeg": "image/jpeg",
    "gif": "image/gif",
    "webp": "image/webp",
    "txt": "text/plain",
    "md": "text/markdown",
    "csv": "text/csv",
    "json": "application/json",
    "pdf": "application/pdf",
    "ogg": "audio/ogg",
    "opus": "audio/ogg",
    "mp3": "audio/mpeg",
    "wav": "audio/wav",
    "mp4": "video/mp4",
    "webm": "video/webm",
    "zip": "application/zip",
}


def _control_free(text: str) -> bool:
    return not any(unicodedata.category(char) == "Cc" for char in text)


def check_file_name(name: str) -> str:
    if not name or name.strip() != name or len(name) > NAME_MAX or "/" in name or "\\" in name or not _control_free(name):
        raise BuilderError(f"a file name holds 1 to {NAME_MAX} characters, without a slash, a control character or surrounding spaces, got {name!r}")
    return name


def _check_description(description: str | None) -> str | None:
    if description is None:
        return None
    trimmed = description.strip()
    if not trimmed:
        return None
    if len(trimmed) > DESCRIPTION_MAX or not _control_free(trimmed):
        raise BuilderError(f"a file description (alternative text) holds at most {DESCRIPTION_MAX} printable characters")
    return trimmed


def _content_type(name: str) -> str:
    _, dot, extension = name.rpartition(".")
    return _CONTENT_TYPES.get(extension.lower(), "application/octet-stream") if dot else "application/octet-stream"


def _is_path(source: object) -> bool:
    return isinstance(source, (str, os.PathLike))


async def _bytes_of(source: FileSource) -> bytes:
    if isinstance(source, (str, os.PathLike)):
        return await asyncio.to_thread(Path(source).read_bytes)
    if isinstance(source, (bytes, bytearray, memoryview)):
        return bytes(source)
    if isinstance(source, AsyncIterable):
        chunks: list[bytes] = []
        async for chunk in source:
            chunks.append(bytes(chunk))
        return b"".join(chunks)
    if hasattr(source, "read"):
        reader = cast("BinaryIO", source)
        return await asyncio.to_thread(reader.read)
    return b"".join(bytes(chunk) for chunk in cast("Iterable[bytes]", source))


@dataclass(frozen=True)
class PreparedFile:
    name: str
    data: bytes
    content_type: str
    description: str | None
    spoiler: bool


class AttachmentBuilder:
    def __init__(self, source: FileSource, *, name: str | None = None, description: str | None = None, spoiler: bool = False) -> None:
        self._source = source
        named = name
        if named is None and _is_path(source):
            named = PurePath(cast("str | os.PathLike[str]", source)).name
        if named is None and hasattr(source, "name"):
            candidate: object = getattr(source, "name", None)
            if isinstance(candidate, str):
                named = PurePath(candidate).name
        self._name = None if named is None else check_file_name(named)
        self._description = _check_description(description)
        self._spoiler = spoiler

    @classmethod
    def of(cls, value: FileInput) -> AttachmentBuilder:
        if isinstance(value, AttachmentBuilder):
            return value
        return cls(value)

    @property
    def name(self) -> str:
        if self._name is None:
            raise BuilderError("a file built from bytes or a stream needs a name: pass name='image.png'")
        return self._name

    @property
    def description(self) -> str | None:
        return self._description

    @property
    def spoiler(self) -> bool:
        return self._spoiler

    @property
    def url(self) -> str:
        return f"attachment://{self.name}"

    def set_name(self, name: str) -> AttachmentBuilder:
        self._name = check_file_name(name)
        return self

    def set_description(self, description: str) -> AttachmentBuilder:
        self._description = _check_description(description)
        return self

    def set_spoiler(self, spoiler: bool = True) -> AttachmentBuilder:
        self._spoiler = spoiler
        return self

    async def prepare(self) -> PreparedFile:
        name = self.name
        data = await _bytes_of(self._source)
        if not data:
            raise BuilderError(f"the file {name} is empty")
        return PreparedFile(name, data, _content_type(name), self._description, self._spoiler)


FileInput = AttachmentBuilder | str | os.PathLike[str]


async def prepare_files(inputs: Sequence[FileInput]) -> list[PreparedFile]:
    if len(inputs) > FILES_PER_MESSAGE:
        raise BuilderError(f"a message carries at most {FILES_PER_MESSAGE} files")
    builders = [AttachmentBuilder.of(entry) for entry in inputs]
    names: set[str] = set()
    for builder in builders:
        if builder.name in names:
            raise BuilderError(f"two files are named {builder.name}: attachment:// references need distinct names")
        names.add(builder.name)
    return list(await asyncio.gather(*(builder.prepare() for builder in builders)))


def attachment_refs(files: Sequence[PreparedFile], kept: Sequence[str] = ()) -> list[AttachmentRef]:
    refs: list[AttachmentRef] = [{"id": identifier} for identifier in kept]
    for index, file in enumerate(files):
        ref: AttachmentRef = {"id": index, "filename": file.name}
        if file.description is not None:
            ref["description"] = file.description
        if file.spoiler:
            ref["spoiler"] = True
        refs.append(ref)
    return refs


def _quoted(value: str) -> str:
    return value.replace("\\", "\\\\").replace('"', '\\"').replace("\r", "%0D").replace("\n", "%0A")


def multipart_body(payload: object, files: Sequence[PreparedFile]) -> tuple[bytes, str]:
    boundary = f"rcord-{secrets.token_hex(16)}"
    parts: list[bytes] = []
    parts.append(
        f'--{boundary}\r\nContent-Disposition: form-data; name="payload_json"\r\nContent-Type: application/json\r\n\r\n'.encode() + json.dumps(payload).encode("utf-8") + b"\r\n"
    )
    for index, file in enumerate(files):
        head = f'--{boundary}\r\nContent-Disposition: form-data; name="files[{index}]"; filename="{_quoted(file.name)}"\r\nContent-Type: {file.content_type}\r\n\r\n'
        parts.append(head.encode("utf-8") + file.data + b"\r\n")
    parts.append(f"--{boundary}--\r\n".encode())
    return b"".join(parts), f"multipart/form-data; boundary={boundary}"
