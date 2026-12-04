from __future__ import annotations

import importlib
import importlib.util
import io
import os
from typing import Any, Literal

from .canvas import Canvas, resize
from .codec import PngError, RgbaImage, decode, encode_rgb, inspect

Backend = Literal["auto", "pure", "pillow"]
AVATAR_BYTES_MAX = 2 * 1024 * 1024
PILLOW_PIXELS_MAX = 4096 * 4096
PURE_PIXELS_MAX = 2048 * 2048


def _pillow() -> Any | None:
    if os.environ.get("NEX_PNG_BACKEND", "").strip().lower() == "pure":
        return None
    if importlib.util.find_spec("PIL") is None:
        return None
    return importlib.import_module("PIL.Image")


def pillow_available() -> bool:
    return _pillow() is not None


def active(backend: Backend = "auto") -> Literal["pure", "pillow"]:
    if backend == "pure":
        return "pure"
    module = _pillow()
    if module is None:
        if backend == "pillow":
            raise RuntimeError("Pillow is not installed")
        return "pure"
    return "pillow"


def encode(canvas: Canvas, backend: Backend = "auto") -> bytes:
    if active(backend) == "pure":
        return encode_rgb(canvas.width, canvas.height, canvas.data)
    image_module: Any = _pillow()
    picture: Any = image_module.frombytes("RGB", (canvas.width, canvas.height), bytes(canvas.data))
    buffer = io.BytesIO()
    picture.save(buffer, format="PNG", compress_level=6)
    return buffer.getvalue()


def load_image(data: bytes, width: int, height: int, backend: Backend = "auto", max_bytes: int = AVATAR_BYTES_MAX) -> RgbaImage | None:
    if not data or len(data) > max_bytes or width <= 0 or height <= 0:
        return None
    if active(backend) == "pure":
        try:
            found = inspect(data)
            if found.width * found.height > PURE_PIXELS_MAX:
                return None
            return resize(decode(data), width, height)
        except PngError:
            return None
    image_module: Any = _pillow()
    try:
        opened: Any = image_module.open(io.BytesIO(data))
        if int(opened.width) * int(opened.height) > PILLOW_PIXELS_MAX:
            return None
        opened.draft("RGBA", (width * 2, height * 2))
        converted: Any = opened.convert("RGBA")
        resampling: Any = getattr(image_module, "Resampling", image_module)
        fitted: Any = converted.resize((width, height), resampling.LANCZOS)
        return RgbaImage(width, height, bytes(fitted.tobytes()))
    except (OSError, ValueError, SyntaxError):
        return None


def load_avatar(data: bytes, size: int, backend: Backend = "auto") -> RgbaImage | None:
    return load_image(data, size, size, backend)
