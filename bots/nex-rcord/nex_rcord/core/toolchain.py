from __future__ import annotations

import importlib.metadata
import re
import subprocess
from collections.abc import Callable, Mapping
from dataclasses import dataclass
from typing import Final, Literal

from .audio_sources import find_ffmpeg
from .ytdlp import DISABLED_WORDS, child_environment, find_js_runtime

FFMPEG_TIMEOUT: Final = 5.0
VERSION_MAX: Final = 40
FFMPEG_VERSION: Final = re.compile(r"^ffmpeg version (\S+)")
REQUIRED_PACKAGES: Final = ("yt-dlp", "Pillow", "tzdata")
JsState = Literal["active", "disabled", "missing", "unused"]
VersionOf = Callable[[str], "str | None"]
FfmpegVersion = Callable[["str | None"], "str | None"]


@dataclass(frozen=True)
class Toolchain:
    ytdlp: str | None
    pillow: str | None
    tzdata: str | None
    ffmpeg: bool
    ffmpeg_version: str | None
    web_music: bool
    js: JsState
    js_kind: str | None = None

    @property
    def missing_packages(self) -> tuple[str, ...]:
        versions = (self.ytdlp, self.pillow, self.tzdata)
        return tuple(name for name, version in zip(REQUIRED_PACKAGES, versions) if version is None)


def package_version(name: str) -> str | None:
    try:
        return importlib.metadata.version(name)[:VERSION_MAX]
    except importlib.metadata.PackageNotFoundError:
        return None


def ffmpeg_version(program: str | None) -> str | None:
    if program is None:
        return None
    try:
        done = subprocess.run([program, "-version"], stdin=subprocess.DEVNULL, capture_output=True, timeout=FFMPEG_TIMEOUT, check=False, env=child_environment())
    except (OSError, subprocess.SubprocessError):
        return None
    lines = done.stdout.decode("utf-8", "replace").splitlines()
    found = FFMPEG_VERSION.match(lines[0]) if lines else None
    return None if found is None else found.group(1)[:VERSION_MAX]


def js_state(web_music: bool, js_runtime: str | None, js_disabled: bool) -> tuple[JsState, str | None]:
    if not web_music:
        return ("unused", None)
    if js_runtime is not None:
        return ("active", js_runtime.split(":", 1)[0])
    return ("disabled", None) if js_disabled else ("missing", None)


def probe(
    *,
    ffmpeg: str | None,
    web_music: bool,
    js_runtime: str | None,
    js_disabled: bool,
    version_of: VersionOf = package_version,
    ffmpeg_version_of: FfmpegVersion = ffmpeg_version,
) -> Toolchain:
    state, kind = js_state(web_music, js_runtime, js_disabled)
    return Toolchain(
        ytdlp=version_of("yt-dlp"),
        pillow=version_of("Pillow"),
        tzdata=version_of("tzdata"),
        ffmpeg=ffmpeg is not None,
        ffmpeg_version=ffmpeg_version_of(ffmpeg),
        web_music=web_music,
        js=state,
        js_kind=kind,
    )


def probe_environment(environ: Mapping[str, str], *, version_of: VersionOf = package_version, ffmpeg_version_of: FfmpegVersion = ffmpeg_version) -> Toolchain:
    ffmpeg_text = (environ.get("NEX_FFMPEG") or "").strip() or None
    web_text = (environ.get("NEX_YTDLP") or "").strip().lower() or None
    js_text = (environ.get("NEX_YTDLP_JS") or "").strip() or None
    installed = version_of("yt-dlp") is not None
    web_music = installed if web_text is None else web_text not in DISABLED_WORDS and installed
    js_disabled = js_text is not None and js_text.lower() in DISABLED_WORDS
    return probe(
        ffmpeg=find_ffmpeg(ffmpeg_text),
        web_music=web_music,
        js_runtime=find_js_runtime(js_text) if web_music else None,
        js_disabled=js_disabled,
        version_of=version_of,
        ffmpeg_version_of=ffmpeg_version_of,
    )


def report(tools: Toolchain) -> list[str]:
    lines = [
        f"yt-dlp: {tools.ytdlp or 'MISSING (web music is off: install the dependencies of pyproject.toml)'}",
        f"Pillow: {tools.pillow or 'MISSING (Nex cannot draw its cards and will not start)'}",
        f"tzdata: {tools.tzdata or 'MISSING (only UTC and UTC offsets are offered)'}",
    ]
    if tools.ffmpeg:
        lines.append(f"ffmpeg: {tools.ffmpeg_version or 'found, version unreadable'}")
    else:
        lines.append("ffmpeg: MISSING (web music, volume and filters are unavailable: install ffmpeg or set NEX_FFMPEG)")
    if tools.js == "active":
        lines.append(f"javascript runtime: {tools.js_kind}")
    elif tools.js == "disabled":
        lines.append("javascript runtime: disabled by NEX_YTDLP_JS (the Raspberry Pi setting; most YouTube titles still play)")
    elif tools.js == "missing":
        lines.append("javascript runtime: none found (deno, node, bun or quickjs; some YouTube titles may be missing)")
    else:
        lines.append("javascript runtime: unused (web music is off)")
    return lines
