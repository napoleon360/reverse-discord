from __future__ import annotations

import re
from collections.abc import Iterable, Mapping, Sequence
from dataclasses import dataclass
from typing import Literal
from urllib.parse import quote

from .models import (
    ApplicationCommand,
    AuditLogPage,
    BulkDeleteResult,
    Channel,
    ChannelKind,
    ChannelOverwrite,
    ChannelPermissions,
    CommandSpec,
    CreateMessage,
    DmChannel,
    DmMessage,
    EditMessage,
    GatewayBot,
    Guild,
    GuildBan,
    GuildCounts,
    MemberActivities,
    GuildMemberDetail,
    GuildMemberProfile,
    Invite,
    InviteInfo,
    JsonObject,
    MemberRoles,
    MemberTimeout,
    MemberUpdate,
    Message,
    OfficialAi,
    OverwriteTarget,
    PermissionOverwrite,
    ReactionSummary,
    ReactionUsers,
    Role,
    RoleStyle,
    Thread,
    User,
    VoiceState,
    Webhook,
    WebhookMessage,
)
from .files import PreparedFile
from .rest import QueryValue, RestClient


@dataclass(frozen=True)
class RouteDescription:
    method: str
    path: str
    helper: str


BOT_ROUTES: tuple[RouteDescription, ...] = (
    RouteDescription("GET", "/users/me", "me"),
    RouteDescription("GET", "/gateway/bot", "gateway_bot"),
    RouteDescription("GET", "/official-bot/ai", "official_ai"),
    RouteDescription("GET", "/guilds", "guilds"),
    RouteDescription("GET", "/guilds/{id}", "guild"),
    RouteDescription("DELETE", "/guilds/{id}/members/me", "leave_guild"),
    RouteDescription("GET", "/guilds/{id}/members", "members"),
    RouteDescription("GET", "/guilds/{id}/counts", "guild_counts"),
    RouteDescription("GET", "/guilds/{id}/members/{user_id}/activities", "member_activities"),
    RouteDescription("GET", "/guilds/{id}/members/{user_id}", "member"),
    RouteDescription("GET", "/guilds/{id}/member-roles", "member_roles"),
    RouteDescription("GET", "/guilds/{id}/channels", "channels"),
    RouteDescription("POST", "/guilds/{id}/channels", "create_channel"),
    RouteDescription("GET", "/channels/{id}", "channel"),
    RouteDescription("PATCH", "/channels/{id}", "edit_channel"),
    RouteDescription("DELETE", "/channels/{id}", "delete_channel"),
    RouteDescription("GET", "/channels/{id}/permissions", "channel_permissions"),
    RouteDescription("PUT", "/channels/{id}/permissions/{target_id}", "set_permissions"),
    RouteDescription("DELETE", "/channels/{id}/permissions/{target_id}", "delete_permissions"),
    RouteDescription("GET", "/channels/{id}/overwrites", "overwrites"),
    RouteDescription("GET", "/guilds/{id}/overwrites", "guild_overwrites"),
    RouteDescription("PUT", "/channels/{id}/overwrites/{target_id}", "set_overwrite"),
    RouteDescription("DELETE", "/channels/{id}/overwrites/{target_id}", "delete_overwrite"),
    RouteDescription("POST", "/channels/{id}/sync-permissions", "sync_permissions"),
    RouteDescription("GET", "/channels/{id}/messages", "messages"),
    RouteDescription("POST", "/channels/{id}/messages", "send_message"),
    RouteDescription("GET", "/channels/{id}/messages/{message_id}", "message"),
    RouteDescription("PATCH", "/channels/{id}/messages/{message_id}", "edit_message"),
    RouteDescription("DELETE", "/channels/{id}/messages/{message_id}", "delete_message"),
    RouteDescription("POST", "/channels/{id}/typing", "typing"),
    RouteDescription("POST", "/channels/{id}/messages/bulk-delete", "bulk_delete"),
    RouteDescription("PUT", "/channels/{id}/messages/{message_id}/reactions/{emoji}", "react"),
    RouteDescription("DELETE", "/channels/{id}/messages/{message_id}/reactions/{emoji}", "unreact"),
    RouteDescription("GET", "/channels/{id}/messages/{message_id}/reactions/{emoji}", "reaction_users"),
    RouteDescription("GET", "/channels/{id}/messages/{message_id}/reactions", "reactions"),
    RouteDescription("DELETE", "/channels/{id}/messages/{message_id}/reactions", "clear_reactions"),
    RouteDescription("GET", "/channels/{id}/pins", "pins"),
    RouteDescription("PUT", "/channels/{id}/pins/{message_id}", "pin"),
    RouteDescription("DELETE", "/channels/{id}/pins/{message_id}", "unpin"),
    RouteDescription("POST", "/channels/{id}/messages/{message_id}/threads", "create_thread"),
    RouteDescription("GET", "/channels/{id}/threads", "threads"),
    RouteDescription("GET", "/threads/{id}", "thread"),
    RouteDescription("PATCH", "/threads/{id}", "edit_thread"),
    RouteDescription("GET", "/threads/{id}/messages", "thread_messages"),
    RouteDescription("POST", "/threads/{id}/messages", "send_thread_message"),
    RouteDescription("POST", "/users/@me/channels", "open_dm"),
    RouteDescription("POST", "/dms/{id}/messages", "send_dm_message"),
    RouteDescription("GET", "/guilds/{id}/roles", "roles"),
    RouteDescription("POST", "/guilds/{id}/roles", "create_role"),
    RouteDescription("PATCH", "/guilds/{id}/roles/{role_id}", "edit_role"),
    RouteDescription("DELETE", "/guilds/{id}/roles/{role_id}", "delete_role"),
    RouteDescription("PUT", "/guilds/{id}/members/{user_id}/roles/{role_id}", "add_role"),
    RouteDescription("DELETE", "/guilds/{id}/members/{user_id}/roles/{role_id}", "remove_role"),
    RouteDescription("DELETE", "/guilds/{id}/members/{user_id}", "kick"),
    RouteDescription("PATCH", "/guilds/{id}/members/{user_id}", "edit_member"),
    RouteDescription("PATCH", "/guilds/{id}/members/{user_id}/nick", "set_nickname"),
    RouteDescription("PATCH", "/guilds/{id}/members/{user_id}/timeout", "timeout"),
    RouteDescription("GET", "/guilds/{id}/timeouts", "timeouts"),
    RouteDescription("GET", "/guilds/{id}/bans", "bans"),
    RouteDescription("PUT", "/guilds/{id}/bans/{user_id}", "ban"),
    RouteDescription("DELETE", "/guilds/{id}/bans/{user_id}", "unban"),
    RouteDescription("PATCH", "/guilds/{id}/voice-states/{user_id}", "moderate_voice"),
    RouteDescription("GET", "/guilds/{id}/audit-logs", "audit_logs"),
    RouteDescription("GET", "/guilds/{id}/webhooks", "webhooks"),
    RouteDescription("POST", "/guilds/{id}/webhooks", "create_webhook"),
    RouteDescription("DELETE", "/webhooks/{id}", "delete_webhook"),
    RouteDescription("POST", "/webhooks/{id}/{token}", "execute_webhook"),
    RouteDescription("GET", "/guilds/{id}/invites", "invites"),
    RouteDescription("POST", "/guilds/{id}/invites", "create_invite"),
    RouteDescription("DELETE", "/guilds/{id}/invites/{code}", "revoke_invite"),
    RouteDescription("GET", "/applications/{id}/commands", "commands"),
    RouteDescription("PUT", "/applications/{id}/commands", "set_commands"),
)


def _segment(value: str) -> str:
    if value in ("", ".", ".."):
        raise ValueError(f"{value!r} cannot be used as a path segment")
    return quote(value, safe="")


_SNOWFLAKE = re.compile(r"\d{1,20}")


def _snowflake(value: str) -> str:
    if not _SNOWFLAKE.fullmatch(value):
        raise ValueError(f"{value!r} is not an rcord identifier")
    return value


def _kept(values: Mapping[str, object]) -> JsonObject:
    return {key: value for key, value in values.items() if value is not None}


class RcordApi:
    def __init__(self, rest: RestClient) -> None:
        self.rest = rest

    async def me(self) -> User:
        return await self.rest.get("/users/me")

    async def gateway_bot(self) -> GatewayBot:
        return await self.rest.get("/gateway/bot")

    async def official_ai(self) -> OfficialAi:
        return await self.rest.get("/official-bot/ai")

    async def guilds(self) -> list[Guild]:
        return await self.rest.get("/guilds")

    async def guild(self, guild_id: str) -> Guild:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}")

    async def leave_guild(self, guild_id: str) -> None:
        await self.rest.delete(f"/guilds/{_segment(guild_id)}/members/me")

    async def members(self, guild_id: str) -> list[User]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/members")

    async def guild_counts(self, guild_id: str) -> GuildCounts:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/counts")

    async def member_activities(self, guild_id: str, user_id: str) -> MemberActivities:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}/activities")

    async def member(self, guild_id: str, user_id: str) -> GuildMemberDetail:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}")

    async def member_roles(self, guild_id: str) -> list[MemberRoles]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/member-roles")

    async def channels(self, guild_id: str) -> list[Channel]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/channels")

    async def create_channel(self, guild_id: str, name: str, kind: ChannelKind = "text", *, parent_id: str | None = None, reason: str | None = None) -> Channel:
        return await self.rest.post(f"/guilds/{_segment(guild_id)}/channels", _kept({"name": name, "kind": kind, "parent_id": parent_id}), reason=reason)

    async def channel(self, channel_id: str) -> Channel:
        return await self.rest.get(f"/channels/{_segment(channel_id)}")

    async def edit_channel(
        self,
        channel_id: str,
        *,
        name: str | None = None,
        position: int | None = None,
        topic: str | None = None,
        slowmode_secs: int | None = None,
        user_limit: int | None = None,
        parent_id: str | None = None,
        detach: bool = False,
        is_temp_voice_generator: bool | None = None,
        is_announcement: bool | None = None,
        voice_encrypted: bool | None = None,
        nsfw: bool | None = None,
        reason: str | None = None,
    ) -> Channel:
        body = _kept(
            {
                "name": name,
                "position": position,
                "topic": topic,
                "slowmode_secs": slowmode_secs,
                "user_limit": user_limit,
                "parent_id": parent_id,
                "is_temp_voice_generator": is_temp_voice_generator,
                "is_announcement": is_announcement,
                "voice_encrypted": voice_encrypted,
                "nsfw": nsfw,
            }
        )
        if detach:
            body["parent_id"] = None
        return await self.rest.patch(f"/channels/{_segment(channel_id)}", body, reason=reason)

    async def delete_channel(self, channel_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/channels/{_segment(channel_id)}", reason=reason)

    async def channel_permissions(self, channel_id: str) -> ChannelPermissions:
        return await self.rest.get(f"/channels/{_segment(channel_id)}/permissions")

    async def set_permissions(
        self, channel_id: str, target_id: str, overwrite_type: Literal[0, 1], *, allow: int = 0, deny: int = 0, reason: str | None = None
    ) -> PermissionOverwrite:
        body = {"type": overwrite_type, "allow": allow, "deny": deny}
        return await self.rest.put(f"/channels/{_segment(channel_id)}/permissions/{_segment(target_id)}", body, reason=reason)

    async def delete_permissions(self, channel_id: str, target_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/channels/{_segment(channel_id)}/permissions/{_segment(target_id)}", reason=reason)

    async def overwrites(self, channel_id: str) -> list[ChannelOverwrite]:
        return await self.rest.get(f"/channels/{_segment(channel_id)}/overwrites")

    async def guild_overwrites(self, guild_id: str) -> list[ChannelOverwrite]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/overwrites")

    async def set_overwrite(
        self, channel_id: str, target_id: str, target_kind: OverwriteTarget, *, allow: int = 0, deny: int = 0, reason: str | None = None
    ) -> ChannelOverwrite:
        return await self.rest.put(
            f"/channels/{_segment(channel_id)}/overwrites/{_segment(target_id)}",
            {"target_kind": target_kind, "allow": allow, "deny": deny},
            reason=reason,
        )

    async def delete_overwrite(self, channel_id: str, target_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/channels/{_segment(channel_id)}/overwrites/{_segment(target_id)}", reason=reason)

    async def sync_permissions(self, channel_id: str, *, reason: str | None = None) -> list[ChannelOverwrite]:
        return await self.rest.post(f"/channels/{_segment(channel_id)}/sync-permissions", reason=reason)

    async def messages(self, channel_id: str, *, around: str | None = None, before: str | None = None, after: str | None = None, limit: int | None = None) -> list[Message]:
        query: dict[str, QueryValue] = {"around": around, "before": before, "after": after, "limit": limit}
        return await self.rest.get(f"/channels/{_segment(channel_id)}/messages", query=query)

    async def send_message(self, channel_id: str, body: CreateMessage, files: Sequence[PreparedFile] = ()) -> Message:
        return await self.rest.post(f"/channels/{_segment(channel_id)}/messages", _kept(body), files=files)

    async def message(self, channel_id: str, message_id: str) -> Message:
        return await self.rest.get(f"/channels/{_segment(channel_id)}/messages/{_segment(message_id)}")

    async def edit_message(self, channel_id: str, message_id: str, body: EditMessage, files: Sequence[PreparedFile] = ()) -> Message:
        return await self.rest.patch(f"/channels/{_segment(channel_id)}/messages/{_segment(message_id)}", _kept(body), files=files)

    async def delete_message(self, channel_id: str, message_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/channels/{_segment(channel_id)}/messages/{_segment(message_id)}", reason=reason)

    async def typing(self, channel_id: str) -> None:
        await self.rest.post(f"/channels/{_segment(channel_id)}/typing")

    async def bulk_delete(self, channel_id: str, message_ids: Iterable[str], *, reason: str | None = None) -> BulkDeleteResult:
        return await self.rest.post(f"/channels/{_segment(channel_id)}/messages/bulk-delete", {"messages": list(message_ids)}, reason=reason)

    def _reaction_path(self, channel_id: str, message_id: str, emoji: str | None) -> str:
        base = f"/channels/{_segment(channel_id)}/messages/{_segment(message_id)}/reactions"
        return base if emoji is None else f"{base}/{_segment(emoji)}"

    async def react(self, channel_id: str, message_id: str, emoji: str) -> list[ReactionSummary]:
        return await self.rest.put(self._reaction_path(channel_id, message_id, emoji))

    async def unreact(self, channel_id: str, message_id: str, emoji: str) -> list[ReactionSummary]:
        return await self.rest.delete(self._reaction_path(channel_id, message_id, emoji))

    async def reaction_users(self, channel_id: str, message_id: str, emoji: str, *, burst: bool = False) -> ReactionUsers:
        return await self.rest.get(self._reaction_path(channel_id, message_id, emoji), query={"burst": True if burst else None})

    async def reactions(self, channel_id: str, message_id: str) -> list[ReactionUsers]:
        return await self.rest.get(self._reaction_path(channel_id, message_id, None))

    async def clear_reactions(self, channel_id: str, message_id: str, *, reason: str | None = None) -> list[ReactionSummary]:
        return await self.rest.delete(self._reaction_path(channel_id, message_id, None), reason=reason)

    async def pins(self, channel_id: str) -> list[Message]:
        return await self.rest.get(f"/channels/{_segment(channel_id)}/pins")

    async def pin(self, channel_id: str, message_id: str, *, reason: str | None = None) -> None:
        await self.rest.put(f"/channels/{_segment(channel_id)}/pins/{_segment(message_id)}", reason=reason)

    async def unpin(self, channel_id: str, message_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/channels/{_segment(channel_id)}/pins/{_segment(message_id)}", reason=reason)

    async def create_thread(self, channel_id: str, message_id: str, name: str) -> Thread:
        return await self.rest.post(f"/channels/{_segment(channel_id)}/messages/{_segment(message_id)}/threads", {"name": name})

    async def threads(self, channel_id: str, *, archived: bool | None = None) -> list[Thread]:
        return await self.rest.get(f"/channels/{_segment(channel_id)}/threads", query={"archived": archived})

    async def thread(self, thread_id: str) -> Thread:
        return await self.rest.get(f"/threads/{_segment(thread_id)}")

    async def edit_thread(self, thread_id: str, *, name: str | None = None, archived: bool | None = None, reason: str | None = None) -> Thread:
        return await self.rest.patch(f"/threads/{_segment(thread_id)}", _kept({"name": name, "archived": archived}), reason=reason)

    async def thread_messages(
        self, thread_id: str, *, around: str | None = None, before: str | None = None, after: str | None = None, limit: int | None = None
    ) -> list[Message]:
        query: dict[str, QueryValue] = {"around": around, "before": before, "after": after, "limit": limit}
        return await self.rest.get(f"/threads/{_segment(thread_id)}/messages", query=query)

    async def send_thread_message(self, thread_id: str, body: CreateMessage, files: Sequence[PreparedFile] = ()) -> Message:
        return await self.rest.post(f"/threads/{_segment(thread_id)}/messages", _kept(body), files=files)

    async def open_dm(self, recipient_id: str) -> DmChannel:
        return await self.rest.post("/users/@me/channels", {"recipient_id": _snowflake(recipient_id)})

    async def send_dm_message(self, dm_id: str, content: str | CreateMessage, files: Sequence[PreparedFile] = ()) -> DmMessage:
        body: CreateMessage = {"content": content} if isinstance(content, str) else content
        return await self.rest.post(f"/dms/{_segment(dm_id)}/messages", _kept(body), files=files)

    async def roles(self, guild_id: str) -> list[Role]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/roles")

    async def create_role(
        self,
        guild_id: str,
        *,
        name: str | None = None,
        color: int | None = None,
        color_secondary: int | None = None,
        style: RoleStyle | None = None,
        hoist: bool | None = None,
        position: int | None = None,
        permissions: int | None = None,
        mentionable: bool | None = None,
        reason: str | None = None,
    ) -> Role:
        body = _kept({"name": name, "color": color, "color_secondary": color_secondary, "style": style, "hoist": hoist, "position": position, "permissions": permissions, "mentionable": mentionable})
        return await self.rest.post(f"/guilds/{_segment(guild_id)}/roles", body, reason=reason)

    async def edit_role(
        self,
        guild_id: str,
        role_id: str,
        *,
        name: str | None = None,
        color: int | None = None,
        color_secondary: int | None = None,
        style: RoleStyle | None = None,
        hoist: bool | None = None,
        position: int | None = None,
        permissions: int | None = None,
        mentionable: bool | None = None,
        reason: str | None = None,
    ) -> Role:
        body = _kept({"name": name, "color": color, "color_secondary": color_secondary, "style": style, "hoist": hoist, "position": position, "permissions": permissions, "mentionable": mentionable})
        return await self.rest.patch(f"/guilds/{_segment(guild_id)}/roles/{_segment(role_id)}", body, reason=reason)

    async def delete_role(self, guild_id: str, role_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/guilds/{_segment(guild_id)}/roles/{_segment(role_id)}", reason=reason)

    async def add_role(self, guild_id: str, user_id: str, role_id: str, *, reason: str | None = None) -> None:
        await self.rest.put(f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}/roles/{_segment(role_id)}", reason=reason)

    async def remove_role(self, guild_id: str, user_id: str, role_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}/roles/{_segment(role_id)}", reason=reason)

    async def kick(self, guild_id: str, user_id: str, reason: str | None = None) -> None:
        body = None if reason is None else {"reason": reason}
        await self.rest.request("DELETE", f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}", body, reason=reason)

    async def edit_member(self, guild_id: str, user_id: str, *, communication_disabled_until: int | None = None, clear_timeout: bool = False, reason: str | None = None) -> MemberUpdate:
        body = _kept({"communication_disabled_until": communication_disabled_until, "reason": reason})
        if clear_timeout:
            body["communication_disabled_until"] = None
        return await self.rest.patch(f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}", body, reason=reason)

    async def set_nickname(self, guild_id: str, user_id: str, nick: str | None, reason: str | None = None) -> GuildMemberProfile:
        body: JsonObject = {"nick": nick}
        if reason is not None:
            body["reason"] = reason
        return await self.rest.patch(f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}/nick", body, reason=reason)

    async def timeout(self, guild_id: str, user_id: str, duration_secs: int | None, reason: str | None = None) -> MemberUpdate:
        body: JsonObject = {"duration_secs": duration_secs}
        if reason is not None:
            body["reason"] = reason
        return await self.rest.patch(f"/guilds/{_segment(guild_id)}/members/{_segment(user_id)}/timeout", body, reason=reason)

    async def timeouts(self, guild_id: str) -> list[MemberTimeout]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/timeouts")

    async def bans(self, guild_id: str) -> list[GuildBan]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/bans")

    async def ban(self, guild_id: str, user_id: str, *, reason: str | None = None, delete_message_seconds: int | None = None) -> GuildBan:
        body = _kept({"reason": reason, "delete_message_seconds": delete_message_seconds})
        return await self.rest.put(f"/guilds/{_segment(guild_id)}/bans/{_segment(user_id)}", body, reason=reason)

    async def unban(self, guild_id: str, user_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/guilds/{_segment(guild_id)}/bans/{_segment(user_id)}", reason=reason)

    async def moderate_voice(
        self,
        guild_id: str,
        user_id: str,
        *,
        server_mute: bool | None = None,
        server_deaf: bool | None = None,
        channel_id: str | None = None,
        disconnect: bool | None = None,
        reason: str | None = None,
    ) -> VoiceState:
        body = _kept({"server_mute": server_mute, "server_deaf": server_deaf, "channel_id": channel_id, "disconnect": disconnect})
        return await self.rest.patch(f"/guilds/{_segment(guild_id)}/voice-states/{_segment(user_id)}", body, reason=reason)

    async def audit_logs(
        self,
        guild_id: str,
        *,
        action_type: str | None = None,
        actor_id: str | None = None,
        user_id: str | None = None,
        target_id: str | None = None,
        before: str | None = None,
        after: str | None = None,
        limit: int | None = None,
    ) -> AuditLogPage:
        query: dict[str, QueryValue] = {
            "action_type": action_type,
            "actor_id": actor_id,
            "user_id": user_id,
            "target_id": target_id,
            "before": before,
            "after": after,
            "limit": limit,
        }
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/audit-logs", query=query)

    async def webhooks(self, guild_id: str) -> list[Webhook]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/webhooks")

    async def create_webhook(self, guild_id: str, channel_id: str, name: str, *, avatar_url: str | None = None, reason: str | None = None) -> Webhook:
        return await self.rest.post(f"/guilds/{_segment(guild_id)}/webhooks", _kept({"channel_id": channel_id, "name": name, "avatar_url": avatar_url}), reason=reason)

    async def delete_webhook(self, webhook_id: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/webhooks/{_segment(webhook_id)}", reason=reason)

    async def execute_webhook(self, webhook_id: str, token: str, body: WebhookMessage) -> Message:
        return await self.rest.post(f"/webhooks/{_segment(webhook_id)}/{_segment(token)}", _kept(body), auth=False)

    async def invites(self, guild_id: str) -> list[InviteInfo]:
        return await self.rest.get(f"/guilds/{_segment(guild_id)}/invites")

    async def create_invite(self, guild_id: str, *, max_uses: int | None = None, ttl_secs: int | None = None, reason: str | None = None) -> Invite:
        return await self.rest.post(f"/guilds/{_segment(guild_id)}/invites", {"max_uses": max_uses, "ttl_secs": ttl_secs}, reason=reason)

    async def revoke_invite(self, guild_id: str, code: str, *, reason: str | None = None) -> None:
        await self.rest.delete(f"/guilds/{_segment(guild_id)}/invites/{_segment(code)}", reason=reason)

    async def commands(self, application_id: str, guild_id: str | None = None) -> list[ApplicationCommand]:
        return await self.rest.get(f"/applications/{_segment(application_id)}/commands", query={"guild_id": guild_id})

    async def set_commands(self, application_id: str, commands: Sequence[CommandSpec], guild_id: str | None = None) -> list[ApplicationCommand]:
        return await self.rest.put(f"/applications/{_segment(application_id)}/commands", list(commands), query={"guild_id": guild_id})
