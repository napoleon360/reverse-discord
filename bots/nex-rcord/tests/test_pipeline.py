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
    pipeline.add_xp("xp", recorder.observer("xp", "xp" in failing))
    pipeline.add_custom_commands("custom", recorder.consumer("custom", custom_consumes, "custom" in failing))
    pipeline.add_observer("observer", recorder.observer("observer", "observer" in failing))
    pipeline.add_filter("automod", recorder.filter("automod", Verdict.BLOCK if block else Verdict.ALLOW, "automod" in failing))
    return pipeline


class PipelineOrder(unittest.TestCase):
    def test_stages_are_declared_in_the_required_order(self) -> None:
        self.assertEqual(STAGES, ("ignore", "automod", "observers", "custom_commands", "xp"))

    def test_stages_run_in_order_whatever_the_registration_order(self) -> None:
        recorder = Recorder()
        outcomes = asyncio.run(build(recorder).process(message()))
        self.assertEqual(recorder.calls, ["automod", "observer", "custom", "xp"])
        self.assertEqual([outcome.stage for outcome in outcomes], ["automod", "observers", "custom_commands", "xp"])
        self.assertEqual(outcomes[-1].status, "ok")

    def test_bots_webhooks_and_direct_messages_are_ignored(self) -> None:
        for ignored in (message(author_bot=True), message(guild_id=None), message(app={"webhook_id": "9"}), message(app={"application_id": "9"})):
            recorder = Recorder()
            outcomes = asyncio.run(build(recorder).process(ignored))
            self.assertEqual(recorder.calls, [])
            self.assertEqual(outcomes[0].status, "ignored")
        self.assertFalse(is_ignored(message()))

    def test_what_a_personal_application_wrote_goes_through_the_filters_as_its_launcher_and_nowhere_else(self) -> None:
        seen: list[Message] = []

        async def screen(said: Message) -> Verdict:
            seen.append(said)
            return Verdict.ALLOW

        def answer(**changes: object) -> Message:
            app = {
                "application_id": "9",
                "interaction": {"id": "7", "name": "note", "user_id": "5", "personal": True},
                "embeds": [{"title": "titre", "url": "https://fiche.test", "fields": [{"name": "nom", "value": "valeur"}], "footer": {"text": "pied"}}],
                "components": [{"components": [{"type": "button", "label": "ouvrir", "url": "https://bouton.test", "custom_id": "secret"}]}],
            }
            return message(author_bot=True, app=app, **changes)

        recorder = Recorder()
        pipeline = build(recorder)
        pipeline.add_filter("captcha", recorder.filter("captcha", Verdict.BLOCK))
        pipeline.add_filter("screen", screen)
        outcomes = asyncio.run(pipeline.process(answer()))
        self.assertEqual(recorder.calls, ["automod"])
        self.assertEqual([outcome.stage for outcome in outcomes], ["automod", "automod"])
        self.assertEqual(seen[0]["author_id"], "5")
        self.assertNotIn("author_bot", seen[0])
        self.assertEqual(seen[0]["content"].split("\n"), ["bonjour", "titre", "https://fiche.test", "nom", "valeur", "pied", "ouvrir", "https://bouton.test"])
        self.assertEqual(asyncio.run(pipeline.process(answer(guild_id=None)))[0].status, "ignored")
        self.assertEqual(asyncio.run(build(Recorder(), block=True).process(answer()))[-1].status, "blocked")
        self.assertEqual(len(asyncio.run(build(Recorder()).process(message(app=None)))), 4)

    def test_the_filters_also_read_the_layout_of_a_personal_application(self) -> None:
        seen: list[Message] = []

        async def screen(said: Message) -> Verdict:
            seen.append(said)
            return Verdict.ALLOW

        texts = [{"type": "text_display", "content": "bonjour"}]
        gallery = {"type": "media_gallery", "items": [{"media": {"url": "attachment://plan.png"}, "description": "un plan"}, {"media": {"url": "/api/v1/app-media/ab?sig=1"}, "description": "attachment://interdit"}]}
        button = {"type": "button", "style": "link", "label": "ouvrir", "url": "https://bouton.test"}
        app = {
            "application_id": "9",
            "interaction": {"id": "7", "name": "note", "user_id": "5", "personal": True},
            "layout": [{"type": "container", "components": [gallery, {"type": "section", "components": texts, "accessory": button}]}],
        }
        pipeline = build(Recorder())
        pipeline.add_filter("screen", screen)
        asyncio.run(pipeline.process(message(author_bot=True, flags=32768, app=app)))
        self.assertEqual(seen[0]["author_id"], "5")
        self.assertEqual(seen[0]["content"].split("\n"), ["bonjour", "un plan", "attachment://interdit", "ouvrir", "https://bouton.test"])

    def test_an_automod_block_stops_the_chain(self) -> None:
        recorder = Recorder()
        outcomes = asyncio.run(build(recorder, block=True).process(message()))
        self.assertEqual(recorder.calls, ["automod"])
        self.assertEqual(outcomes[-1].status, "blocked")

    def test_a_custom_command_still_lets_xp_count_the_message(self) -> None:
        recorder = Recorder()
        outcomes = asyncio.run(build(recorder, custom_consumes=True).process(message()))
        self.assertEqual(recorder.calls, ["automod", "observer", "custom", "xp"])
        self.assertEqual([outcome.status for outcome in outcomes][-2:], ["consumed", "ok"])

    def test_a_failing_stage_never_breaks_the_next_ones(self) -> None:
        for broken in ("automod", "observer", "custom", "xp"):
            recorder = Recorder()
            outcomes = asyncio.run(build(recorder, failing=frozenset({broken})).process(message()))
            self.assertEqual(recorder.calls, ["automod", "observer", "custom", "xp"], broken)
            self.assertEqual([outcome.status for outcome in outcomes].count("error"), 1, broken)
            self.assertEqual(len(outcomes), 4, broken)

    def test_registered_lists_every_hook(self) -> None:
        registered = build(Recorder()).registered
        self.assertEqual(registered["automod"], ["automod"])
        self.assertEqual(registered["xp"], ["xp"])
        self.assertEqual(set(registered), {"automod", "observers", "custom_commands", "xp"})


if __name__ == "__main__":
    unittest.main()
