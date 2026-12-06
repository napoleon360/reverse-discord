from __future__ import annotations

import asyncio
from collections.abc import Awaitable
from typing import Final, TypeVar

T = TypeVar("T")

SETTLE_STEP: Final = 8.0


async def within(action: Awaitable[T], seconds: float) -> T:
    async with asyncio.timeout(seconds):
        return await action


async def settle(task: asyncio.Task[object] | None, step: float = SETTLE_STEP, *, cancel: bool = True) -> None:
    loop = asyncio.get_running_loop()
    interrupted: asyncio.CancelledError | None = None
    due = loop.time()
    while task is not None and not task.done():
        if cancel and loop.time() >= due:
            task.cancel()
            due = loop.time() + step
        try:
            await asyncio.wait({task}, timeout=max(0.0, due - loop.time()) if cancel else None)
        except asyncio.CancelledError as error:
            interrupted = error
    if interrupted is not None:
        raise interrupted
