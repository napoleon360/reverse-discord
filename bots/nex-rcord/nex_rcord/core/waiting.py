from __future__ import annotations

import asyncio
from collections.abc import Awaitable
from typing import Final, TypeVar

T = TypeVar("T")

SETTLE_STEP: Final = 8.0


async def within(action: Awaitable[T], seconds: float) -> T:
    async with asyncio.timeout(seconds):
        return await action


async def settle(task: asyncio.Task[object] | None, step: float = SETTLE_STEP) -> None:
    while task is not None and not task.done():
        task.cancel()
        await asyncio.wait({task}, timeout=step)
