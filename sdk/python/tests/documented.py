from __future__ import annotations

import asyncio
import contextlib
import io
import json
import shutil
import subprocess
import textwrap
import time
from collections.abc import Awaitable, Callable
from pathlib import Path
from typing import Any, cast

import rcord_bot

DEV_DOCS = Path(__file__).resolve().parents[3] / "apps" / "desktop" / "ui" / "src" / "lib" / "devDocs.ts"
NODE = shutil.which("node")


def documented_examples() -> dict[str, str]:
    script = "const docs = await import(process.argv[1]); const out = {}; for (const example of docs.SDK_EXAMPLES) { out[example.id] = example.python; } console.log(JSON.stringify(out));"
    completed = subprocess.run([str(NODE), "--input-type=module", "-e", script, DEV_DOCS.as_uri()], capture_output=True, timeout=60)
    if completed.returncode != 0:
        raise AssertionError(completed.stderr.decode("utf-8", errors="replace"))
    return cast("dict[str, str]", json.loads(completed.stdout))


async def run_example(code: str, context: dict[str, object]) -> list[str]:
    namespace: dict[str, Any] = {name: getattr(rcord_bot, name) for name in rcord_bot.__all__}
    namespace.update({"asyncio": asyncio, "time": time})
    namespace.update(context)
    source = f"async def documented({', '.join(context)}):\n" + textwrap.indent(code, "    ") + "\n"
    exec(compile(source, "<documented example>", "exec"), namespace)
    example = cast("Callable[..., Awaitable[object]]", namespace["documented"])
    buffer = io.StringIO()
    with contextlib.redirect_stdout(buffer):
        await example(**context)
    return [line for line in buffer.getvalue().splitlines() if line]
