from __future__ import annotations

import asyncio
import unittest
from collections.abc import AsyncGenerator

from nex_rcord.core.audio_sources import Feed, SourceCut
from nex_rcord.core.waiting import settle, within


class Waiting(unittest.IsolatedAsyncioTestCase):
    async def test_a_cancellation_landing_with_the_result_still_cancels(self) -> None:
        gate: asyncio.Future[int] = asyncio.get_running_loop().create_future()
        reached = False

        async def worker() -> None:
            nonlocal reached
            await within(gate, 5.0)
            reached = True

        task = asyncio.create_task(worker())
        await asyncio.sleep(0)
        gate.set_result(1)
        task.cancel()
        await asyncio.gather(task, return_exceptions=True)
        self.assertTrue(task.cancelled())
        self.assertFalse(reached)

    async def test_a_slow_action_times_out_and_is_cancelled(self) -> None:
        stopped = False

        async def slow() -> None:
            nonlocal stopped
            try:
                await asyncio.sleep(60)
            finally:
                stopped = True

        with self.assertRaises(asyncio.TimeoutError):
            await within(slow(), 0.01)
        self.assertTrue(stopped)

    async def test_a_task_that_swallows_one_cancellation_is_cancelled_again(self) -> None:
        swallowed = 0

        async def stubborn() -> None:
            nonlocal swallowed
            try:
                await asyncio.sleep(60)
            except asyncio.CancelledError:
                swallowed += 1
            await asyncio.sleep(60)

        task = asyncio.create_task(stubborn())
        await asyncio.sleep(0)
        await within(settle(task, 0.02), 5.0)
        self.assertTrue(task.done())
        self.assertEqual(swallowed, 1)
        await settle(None)

    async def test_a_cleanup_longer_than_a_moment_is_left_to_finish(self) -> None:
        cleaned = False

        async def careful() -> None:
            nonlocal cleaned
            try:
                await asyncio.sleep(60)
            finally:
                await asyncio.sleep(0.3)
                cleaned = True

        task = asyncio.create_task(careful())
        await asyncio.sleep(0)
        await within(settle(task), 5.0)
        self.assertTrue(cleaned)
        self.assertTrue(task.cancelled())

    async def test_waiting_without_cancelling_outlasts_a_cancelled_waiter(self) -> None:
        gate = asyncio.Event()

        async def worker() -> None:
            await gate.wait()

        task = asyncio.create_task(worker())
        waiter = asyncio.create_task(settle(task, cancel=False))
        await asyncio.sleep(0)
        waiter.cancel()
        for _ in range(20):
            await asyncio.sleep(0)
        self.assertFalse(waiter.done())
        self.assertFalse(task.done())
        gate.set()
        await within(asyncio.wait({waiter}), 5.0)
        self.assertTrue(waiter.cancelled())
        self.assertTrue(task.done() and not task.cancelled())

    async def test_a_feed_closes_when_its_source_swallowed_the_cancellation(self) -> None:
        async def packets() -> AsyncGenerator[bytes, None]:
            try:
                await asyncio.sleep(60)
            except asyncio.CancelledError:
                pass
            while True:
                yield b"\x00"

        feed = Feed(packets(), paused=lambda: False, on_packet=lambda: None, buffer=2, settle_step=0.02)
        with self.assertRaises(SourceCut):
            await feed.start(0.02)
        await within(feed.close(), 5.0)


if __name__ == "__main__":
    unittest.main()
