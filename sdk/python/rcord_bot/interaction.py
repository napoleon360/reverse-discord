from __future__ import annotations

import asyncio
import copy
import time
from collections.abc import Callable, Iterable, Mapping, Sequence
from typing import Any, Literal, cast
from urllib.parse import quote

from .builders import EmbedInput, LayoutInput, ModalBuilder, message_body
from .constants import RateLimits
from .errors import BuilderError, InteractionExpiredError, NotFoundError, ephemeral_files_refusal
from .files import FileInput, PreparedFile, attachment_refs, prepare_files
from .models import (
    Attachment,
    AttachmentRef,
    CommandChoice,
    IntegrationType,
    InteractionContext,
    InteractionKind,
    InteractionPayload,
    JsonObject,
    Message,
    ModalSpec,
    ResolvedData,
    ResolvedMember,
    ResolvedOption,
    TargetMember,
    User,
)
from .rest import RestClient

InteractionState = Literal["pending", "replied", "deferred", "updated", "modal", "autocompleted"]
Clock = Callable[[], float]
KeptAttachment = str | Attachment

DEFAULT_MARGIN = 1.0
EXPIRY_SLACK = 5.0


def _branching(option: ResolvedOption) -> bool:
    return option.get("type") in ("subcommand", "subcommand_group")


async def message_parts(
    files: Sequence[FileInput] | None,
    attachments: Sequence[KeptAttachment] | None,
    *,
    edit: bool = False,
) -> tuple[list[PreparedFile], list[AttachmentRef] | None]:
    prepared = await prepare_files(list(files or []))
    if edit and attachments is None:
        if any(file.description is not None or file.spoiler for file in prepared):
            raise BuilderError(
                "when editing a message, list the attachments to keep with attachments= (an empty list removes them all) so that new files can carry a description or a spoiler flag"
            )
        return prepared, None
    kept = [entry if isinstance(entry, str) else entry["id"] for entry in (attachments or [])]
    refs = attachment_refs(prepared, kept) if prepared or attachments is not None else None
    return prepared, refs


class Interaction:
    def __init__(
        self,
        payload: InteractionPayload,
        rest: RestClient,
        *,
        clock: Clock | None = None,
        on_auto_defer_error: Callable[[BaseException], None] | None = None,
    ) -> None:
        self.id: str = payload["id"]
        self.token: str = payload["token"]
        self.application_id: str = payload["application_id"]
        self.guild_id: str = payload.get("guild_id", "")
        self.context: InteractionContext = payload.get("context", "guild")
        self.dm_id: str | None = payload.get("dm_id")
        self.integration_type: IntegrationType = payload.get("integration_type", "guild_install")
        self.locale: str | None = payload.get("locale")
        self.channel_id: str = payload["channel_id"]
        self.user: User = payload["user"]
        self.data: JsonObject = payload["data"]
        self.message: Message | None = payload.get("message")
        self.app_permissions: int = int(payload.get("app_permissions", 0))
        self._clock: Clock = clock or time.monotonic
        self.received_at = self._clock()
        self._rest = rest
        self._state: InteractionState = "pending"
        self._original_edited = False
        self._ephemeral = False
        self._auto_handle: asyncio.TimerHandle | None = None
        self._auto_deferred = False
        self._in_flight: asyncio.Future[Any] | None = None
        self._on_auto_defer_error = on_auto_defer_error
        self._tasks: set[asyncio.Task[Any]] = set()

    @property
    def in_dm(self) -> bool:
        return self.context == "bot_dm"

    @property
    def in_private_channel(self) -> bool:
        return self.context == "private_channel"

    @property
    def is_personal(self) -> bool:
        return self.integration_type == "user_install"

    @property
    def kind(self) -> InteractionKind:
        return cast("InteractionKind", self.data.get("type"))

    @property
    def is_command(self) -> bool:
        return self.kind == "command"

    @property
    def is_user_command(self) -> bool:
        return self.kind == "user_command"

    @property
    def is_message_command(self) -> bool:
        return self.kind == "message_command"

    @property
    def is_context_menu(self) -> bool:
        return self.kind in ("user_command", "message_command")

    @property
    def is_component(self) -> bool:
        return self.kind == "component"

    @property
    def is_button(self) -> bool:
        return self.kind == "component" and self.data.get("component_type") == "button"

    @property
    def is_select_menu(self) -> bool:
        return self.kind == "component" and self.data.get("component_type") != "button"

    @property
    def is_modal_submit(self) -> bool:
        return self.kind == "modal_submit"

    @property
    def is_autocomplete(self) -> bool:
        return self.kind == "autocomplete"

    @property
    def command_type(self) -> int | None:
        return {"command": 1, "autocomplete": 1, "user_command": 2, "message_command": 3}.get(self.kind)

    @property
    def state(self) -> InteractionState:
        return self._state

    @property
    def answered(self) -> bool:
        return self._state != "pending"

    @property
    def deferred(self) -> bool:
        return self._state == "deferred"

    @property
    def auto_deferred(self) -> bool:
        return self._auto_deferred

    @property
    def command_name(self) -> str | None:
        name: object = self.data.get("name")
        return name if self.command_type is not None and isinstance(name, str) else None

    @property
    def custom_id(self) -> str | None:
        custom_id: object = self.data.get("custom_id")
        return custom_id if (self.is_component or self.is_modal_submit) and isinstance(custom_id, str) else None

    @property
    def custom_id_parts(self) -> list[str]:
        return (self.custom_id or "").split(":")

    @property
    def values(self) -> list[str]:
        values: object = self.data.get("values", [])
        return [str(entry) for entry in cast("list[object]", values)] if self.is_component and isinstance(values, list) else []

    @property
    def user_name(self) -> str:
        return self.user.get("display_name") or self.user["username"]

    @property
    def _resolved(self) -> ResolvedData:
        resolved: object = self.data.get("resolved", {})
        return cast("ResolvedData", resolved) if self.is_context_menu and isinstance(resolved, dict) else {}

    @property
    def target_id(self) -> str | None:
        target: object = self.data.get("target_id")
        return target if self.is_context_menu and isinstance(target, str) else None

    @property
    def target_message(self) -> Message | None:
        target = self.target_id
        if not self.is_message_command or target is None:
            return None
        return self._resolved.get("messages", {}).get(target)

    @property
    def target_user(self) -> User | None:
        target = self.target_id
        if target is None:
            return None
        if self.is_user_command:
            return self._resolved.get("users", {}).get(target)
        message = self.target_message
        return None if message is None else self._resolved.get("users", {}).get(message["author_id"])

    @property
    def target_member(self) -> TargetMember | None:
        target = self.target_id
        user = self.target_user
        if not self.is_user_command or target is None or user is None:
            return None
        member: ResolvedMember | None = self._resolved.get("members", {}).get(target)
        if member is None:
            return None
        combined: TargetMember = {"user": user, "role_ids": list(member["role_ids"]), "permissions": member["permissions"]}
        if "nick" in member:
            combined["nick"] = member["nick"]
        if "timed_out_until" in member:
            combined["timed_out_until"] = member["timed_out_until"]
        return combined

    @property
    def deadline(self) -> float:
        if self.is_context_menu:
            return RateLimits.CONTEXT_MENU_DEADLINE
        return RateLimits.AUTOCOMPLETE_WAIT if self.is_autocomplete else RateLimits.INTERACTION_DEADLINE

    @property
    def respond_by(self) -> float:
        return self.received_at + self.deadline

    @property
    def token_expires_at(self) -> float:
        return self.received_at + RateLimits.INTERACTION_TOKEN_TTL

    @property
    def expires_in(self) -> float:
        limit = self.token_expires_at if self.answered else self.respond_by
        return max(0.0, limit - self._clock())

    @property
    def expired(self) -> bool:
        return self._clock() > (self.token_expires_at if self.answered else self.respond_by)

    def _options(self) -> list[ResolvedOption]:
        if not (self.is_command or self.is_autocomplete):
            return []
        return cast("list[ResolvedOption]", self.data.get("options", []))

    def _leaves(self) -> list[ResolvedOption]:
        options = self._options()
        while len(options) == 1 and _branching(options[0]):
            options = options[0].get("options", [])
        return options

    @property
    def subcommand(self) -> list[str]:
        path: list[str] = []
        options = self._options()
        while len(options) == 1 and _branching(options[0]):
            path.append(options[0]["name"])
            options = options[0].get("options", [])
        return path

    @property
    def options(self) -> list[ResolvedOption]:
        return copy.deepcopy(self._leaves())

    def option(self, name: str) -> str | int | float | bool | None:
        for option in self._leaves():
            if option["name"] == name:
                return option.get("value")
        return None

    def get_string(self, name: str) -> str | None:
        value = self.option(name)
        return value if isinstance(value, str) else None

    def get_integer(self, name: str) -> int | None:
        value = self.option(name)
        return value if isinstance(value, int) and not isinstance(value, bool) else None

    def get_number(self, name: str) -> float | None:
        value = self.option(name)
        return float(value) if isinstance(value, (int, float)) and not isinstance(value, bool) else None

    def get_boolean(self, name: str) -> bool | None:
        value = self.option(name)
        return value if isinstance(value, bool) else None

    def get_user_id(self, name: str) -> str | None:
        return self.get_string(name)

    def get_channel_id(self, name: str) -> str | None:
        return self.get_string(name)

    def get_role_id(self, name: str) -> str | None:
        return self.get_string(name)

    def require_string(self, name: str) -> str:
        value = self.get_string(name)
        if value is None:
            raise KeyError(f"the option {name} is missing")
        return value

    @property
    def focused(self) -> tuple[str, str] | None:
        for option in self._leaves():
            if option.get("focused"):
                value = option.get("value")
                return option["name"], "" if value is None else str(value)
        return None

    def _fields(self) -> list[Mapping[str, str]]:
        if not self.is_modal_submit:
            return []
        return cast("list[Mapping[str, str]]", self.data.get("fields", []))

    def field(self, custom_id: str) -> str | None:
        for entry in self._fields():
            if entry["custom_id"] == custom_id:
                return entry["value"]
        return None

    def require_field(self, custom_id: str) -> str:
        value = self.field(custom_id)
        if value is None:
            raise KeyError(f"the modal field {custom_id} is missing")
        return value

    @property
    def fields(self) -> dict[str, str]:
        return {entry["custom_id"]: entry["value"] for entry in self._fields()}

    def auto_defer(self, *, ephemeral: bool = False, margin: float = DEFAULT_MARGIN) -> Interaction:
        if self._state != "pending" or self.is_autocomplete:
            return self
        self._cancel_auto_defer()
        wait = max(0.0, self.respond_by - margin - self._clock())
        self._auto_handle = asyncio.get_running_loop().call_later(wait, self._fire_auto_defer, ephemeral)
        return self

    def _fire_auto_defer(self, ephemeral: bool) -> None:
        self._auto_handle = None
        if self._state != "pending":
            return
        self._auto_deferred = True

        async def run() -> None:
            try:
                await self.defer(ephemeral=ephemeral)
            except Exception as error:
                self._auto_deferred = False
                if self._on_auto_defer_error is not None:
                    self._on_auto_defer_error(error)

        task = asyncio.get_running_loop().create_task(run())
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    def _cancel_auto_defer(self) -> None:
        if self._auto_handle is not None:
            self._auto_handle.cancel()
            self._auto_handle = None

    def _path(self, rest: str) -> str:
        return f"/interactions/{self.id}/{quote(self.token, safe='')}/{rest}"

    def _age(self) -> float:
        return self._clock() - self.received_at

    def _require_token(self) -> None:
        if self._clock() > self.token_expires_at:
            raise InteractionExpiredError(self.id, "token", self._age(), RateLimits.INTERACTION_TOKEN_TTL)

    def _token_failure(self, error: NotFoundError, always: bool) -> Exception:
        if always or self._age() > RateLimits.INTERACTION_TOKEN_TTL - EXPIRY_SLACK:
            return InteractionExpiredError(self.id, "token", self._age(), RateLimits.INTERACTION_TOKEN_TTL)
        return error

    async def _callback(self, body: JsonObject, next_state: InteractionState, files: Sequence[PreparedFile] = ()) -> Any:
        if self._state != "pending":
            raise RuntimeError(f"interaction {self.id} has already been answered")
        self._cancel_auto_defer()
        if self._clock() > self.respond_by:
            raise InteractionExpiredError(self.id, "response", self._age(), self.deadline)
        self._state = next_state
        loop = asyncio.get_running_loop()
        flight: asyncio.Future[Any] = loop.create_future()
        self._in_flight = flight
        try:
            return await self._rest.post(self._path("callback"), body, auth=False, priority=True, retries=1, files=files)
        except NotFoundError as error:
            self._state = "pending"
            expired = InteractionExpiredError(self.id, "response", self._age(), self.deadline)
            raise expired from error
        except Exception:
            self._state = "pending"
            raise
        finally:
            if not flight.done():
                flight.set_result(None)

    async def _after_auto_defer(self) -> bool:
        if not self._auto_deferred:
            return False
        if self._in_flight is not None:
            await self._in_flight
        return self._state == "deferred"

    async def _complete_auto_defer(
        self,
        content: str,
        embeds: Iterable[EmbedInput] | None,
        components: Iterable[LayoutInput] | None,
        files: Sequence[FileInput] | None,
        ephemeral: bool,
    ) -> Message:
        if ephemeral == self._ephemeral and not self._original_edited:
            return await self.edit_reply(content, embeds=embeds, components=components, files=files)
        sent = await self.follow_up(content, embeds=embeds, components=components, files=files, ephemeral=ephemeral)
        if not self._original_edited:
            try:
                await self.delete_reply()
            except Exception:
                pass
        return sent

    async def reply(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
    ) -> Message:
        if await self._after_auto_defer():
            return await self._complete_auto_defer(content, embeds, components, files, False)
        prepared, refs = await message_parts(files, None)
        data = message_body(content, embeds, components)
        if refs is not None:
            data["attachments"] = refs
        return await self._callback({"type": "channel_message", "data": data}, "replied", prepared)

    async def reply_ephemeral(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
    ) -> Message:
        if files:
            raise ephemeral_files_refusal("reply_ephemeral")
        if await self._after_auto_defer():
            return await self._complete_auto_defer(content, embeds, components, None, True)
        data = {**message_body(content, embeds, components), "ephemeral": True}
        self._ephemeral = True
        try:
            return await self._callback({"type": "channel_message", "data": data}, "replied")
        except Exception:
            self._ephemeral = False
            raise

    async def update(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
        attachments: Sequence[KeptAttachment] | None = None,
    ) -> Message:
        if self.message is None and not self.is_modal_submit:
            raise RuntimeError("only a component or a modal opened from a message can update it")
        prepared, refs = await message_parts(files, attachments, edit=True)
        data = message_body(content, embeds, components)
        if refs is not None:
            data["attachments"] = refs
        return await self._callback({"type": "update_message", "data": data}, "updated", prepared)

    async def defer(self, *, ephemeral: bool = False) -> Message:
        data: JsonObject = {"ephemeral": True} if ephemeral else {}
        self._ephemeral = ephemeral
        try:
            return await self._callback({"type": "deferred_channel_message", "data": data}, "deferred")
        except Exception:
            self._ephemeral = False
            raise

    async def defer_update(self) -> Any:
        return await self._callback({"type": "deferred_update_message"}, "updated")

    async def show_modal(self, modal: ModalBuilder | ModalSpec) -> Any:
        if self.is_modal_submit:
            raise RuntimeError("a modal submission cannot open another modal")
        if self.is_autocomplete:
            raise RuntimeError("an autocomplete interaction answers with choices only")
        data = modal.to_dict() if isinstance(modal, ModalBuilder) else modal
        return await self._callback({"type": "modal", "data": data}, "modal")

    async def autocomplete(self, choices: Sequence[CommandChoice]) -> Any:
        if not self.is_autocomplete:
            raise RuntimeError("only an autocomplete interaction answers with choices")
        return await self._callback({"type": "autocomplete_result", "data": {"choices": list(choices)[:25]}}, "autocompleted")

    async def respond(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
        ephemeral: bool = False,
    ) -> Message:
        if self._state == "pending" and not self._auto_deferred:
            if ephemeral:
                return await self.reply_ephemeral(content, embeds=embeds, components=components, files=files)
            return await self.reply(content, embeds=embeds, components=components, files=files)
        if await self._after_auto_defer():
            return await self._complete_auto_defer(content, embeds, components, files, ephemeral)
        if self._state == "pending":
            if ephemeral:
                return await self.reply_ephemeral(content, embeds=embeds, components=components, files=files)
            return await self.reply(content, embeds=embeds, components=components, files=files)
        if self._state == "deferred" and not self._original_edited:
            return await self.edit_reply(content, embeds=embeds, components=components, files=files)
        return await self.follow_up(content, embeds=embeds, components=components, files=files, ephemeral=ephemeral)

    async def edit_reply(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
        attachments: Sequence[KeptAttachment] | None = None,
    ) -> Message:
        if self._ephemeral and files:
            raise ephemeral_files_refusal("edit_reply on an ephemeral response")
        self._require_token()
        prepared, refs = await message_parts(files, attachments, edit=True)
        body = message_body(content, embeds, components)
        if refs is not None:
            body["attachments"] = refs
        try:
            edited: Message = await self._rest.patch(self._path("messages/@original"), body, auth=False, files=prepared)
        except NotFoundError as error:
            failure = self._token_failure(error, False)
            if failure is error:
                raise
            raise failure from error
        self._original_edited = True
        return edited

    async def delete_reply(self) -> Any:
        self._require_token()
        try:
            return await self._rest.delete(self._path("messages/@original"), auth=False)
        except NotFoundError as error:
            failure = self._token_failure(error, False)
            if failure is error:
                raise
            raise failure from error

    async def follow_up(
        self,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
        ephemeral: bool = False,
    ) -> Message:
        if ephemeral and files:
            raise ephemeral_files_refusal("an ephemeral follow_up")
        self._require_token()
        prepared, refs = await message_parts(files, None)
        body = message_body(content, embeds, components)
        if ephemeral:
            body["ephemeral"] = True
        if refs is not None:
            body["attachments"] = refs
        try:
            return await self._rest.post(self._path("followups"), body, auth=False, files=prepared)
        except NotFoundError as error:
            failure = self._token_failure(error, True)
            if failure is error:
                raise
            raise failure from error

    async def edit_follow_up(
        self,
        message_id: str,
        content: str = "",
        *,
        embeds: Iterable[EmbedInput] | None = None,
        components: Iterable[LayoutInput] | None = None,
        files: Sequence[FileInput] | None = None,
        attachments: Sequence[KeptAttachment] | None = None,
    ) -> Message:
        self._require_token()
        prepared, refs = await message_parts(files, attachments, edit=True)
        body = message_body(content, embeds, components)
        if refs is not None:
            body["attachments"] = refs
        try:
            return await self._rest.patch(self._path(f"messages/{message_id}"), body, auth=False, files=prepared)
        except NotFoundError as error:
            failure = self._token_failure(error, False)
            if failure is error:
                raise
            raise failure from error

    async def delete_follow_up(self, message_id: str) -> Any:
        self._require_token()
        try:
            return await self._rest.delete(self._path(f"messages/{message_id}"), auth=False)
        except NotFoundError as error:
            failure = self._token_failure(error, False)
            if failure is error:
                raise
            raise failure from error
