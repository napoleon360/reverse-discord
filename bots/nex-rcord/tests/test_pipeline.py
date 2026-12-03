from __future__ import annotations

import asyncio
import logging
import unittest
from typing import cast

from rcord_bot.models import Message

from nex_rcord.core.pipeline import STAGES, MessagePipeline, Verdict, is_ignored


def message(**extra: object) -> Message:
    base: dict[str, object] = {"id": "1", "channel_id": "2", "guild_id": "3", "author_id": "4", "content": "bonjour"}
    base.update(extra)
    return cast("Message", base)


class Recorder:
    def __init__(self) -> None:
        self.calls: list[str] = []

    def filter(self, name: str, verdict: Verdict, fail: bool = False):
        async def stage(_message: Message) -> Verdict:
            self.calls.append(name)
            if fail:
                raise RuntimeError(f"{name} exploded")
            return verdict

        return stage

    def observer(self, name: str, fail: bool = False):
        async def stage(_message: Message) -> None:
            self.calls.append(name)
            if fail:
                raise RuntimeError(f"{name} exploded")

        return stage

    def consumer(self, name: str, consumes: bool, fail: bool = False):
        async def stage(_message: Message) -> bool:
            self.calls.append(name)
            if fail:
                raise RuntimeError(f"{name} exploded")
            return consumes

        return stage


def quiet() -> logging.Logger:
    logger = logging.getLogger("nex.test.pipeline")
    logger.disabled = True
    return logger


def build(recorder: Recorder, *, block: bool = False, custom_consumes: bool = False, failing: frozenset[str] = frozenset()) -> MessagePipeline:
    pipeline = MessagePipeline(quiet())
    pipeline.add_prefix("prefix", recorder.consumer("prefix", True, "prefix" in failing))
    pipeline.add_xp("xp", recorder.observer("xp", "xp" in failing))
    pipeline.add_custom_commands("custom", recorder.consumer("custom", custom_consumes, "custom" in failing))
    pipeline.add_observer("observer", recorder.observer("observer", "observer" in failing))
    pipeline.add_filter("automod", recorder.filter("automod", Verdict.BLOCK if block else Verdict.ALLOW, "automod" in failing))
    return pipeline


class PipelineOrder(unittest.TestCase):
    def test_stages_are_declared_in_the_required_order(self) -> None:
        self.assertEqual(STAGES, ("ignore", "automod", "observers", "custom_commands", "xp", "prefix"))

    def test_stages_run_in_order_whatever_the_registration_order(self) -> None:
        recorder = Recorder()
        outcomes = asyncio.run(build(recorder).process(message()))
        self.assertEqual(recorder.calls, ["automod", "observer", "custom", "xp", "prefix"])
        self.assertEqual([outcome.stage for outcome in outcomes], ["automod", "observers", "custom_commands", "xp", "prefix"])
        self.assertEqual(outcomes[-1].status, "consumed")

    def test_bots_webhooks_and_direct_messages_are_ignored(self) -> None:
        for ignored in (message(author_bot=True), message(guild_id=None), message(app={"webhook_id": "9"}), message(app={"application_id": "9"})):
            recorder = Recorder()
            outcomes = asyncio.run(build(recorder).process(ignored))
            self.assertEqual(recorder.calls, [])
            self.assertEqual(outcomes[0].status, "ignored")
        self.assertFalse(is_ignored(message()))

    def test_an_automod_block_stops_the_chain(self) -> None:
        recorder = Recorder()
        outcomes = asyncio.run(build(recorder, block=True).process(message()))
        self.assertEqual(recorder.calls, ["automod"])
        self.assertEqual(outcomes[-1].status, "blocked")

    def test_a_custom_command_consumes_the_prefix_stage_but_not_xp(self) -> None:
        recorder = Recorder()
        outcomes = asyncio.run(build(recorder, custom_consumes=True).process(message()))
        self.assertEqual(recorder.calls, ["automod", "observer", "custom", "xp"])
        self.assertEqual(outcomes[-1].status, "skipped")

    def test_a_failing_stage_never_breaks_the_next_ones(self) -> None:
        for broken in ("automod", "observer", "custom", "xp"):
            recorder = Recorder()
            outcomes = asyncio.run(build(recorder, failing=frozenset({broken})).process(message()))
            self.assertEqual(recorder.calls, ["automod", "observer", "custom", "xp", "prefix"], broken)
            self.assertEqual([outcome.status for outcome in outcomes].count("error"), 1, broken)
            self.assertEqual(outcomes[-1].status, "consumed", broken)

    def test_registered_lists_every_hook(self) -> None:
        registered = build(Recorder()).registered
        self.assertEqual(registered["automod"], ["automod"])
        self.assertEqual(registered["prefix"], ["prefix"])


if __name__ == "__main__":
    unittest.main()
