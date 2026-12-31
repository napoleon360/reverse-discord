from __future__ import annotations

import time
from collections import OrderedDict
from collections.abc import Mapping
from dataclasses import dataclass
from typing import Any, Generic, TypeVar, cast

from .constants import ALL_PERMISSIONS, Intents
from .gateway import shard_index
from .models import Channel, Guild, GuildMemberDetail, ReadyPayload, Role, VoiceState
from .permissions import MemberAccess, channel_permissions, layered_overwrites
from .routes import RcordApi

K = TypeVar("K")
V = TypeVar("V")


class LruMap(Generic[K, V]):
    def __init__(self, limit: int) -> None:
        if limit < 1:
            raise ValueError("an LRU map holds at least one entry")
        self.limit = limit
        self._entries: OrderedDict[K, V] = OrderedDict()

    def __len__(self) -> int:
        return len(self._entries)

    def __contains__(self, key: object) -> bool:
        return key in self._entries

    def get(self, key: K) -> V | None:
        value = self._entries.get(key)
        if value is not None:
            self._entries.move_to_end(key)
        return value

    def peek(self, key: K) -> V | None:
        return self._entries.get(key)

    def set(self, key: K, value: V) -> None:
        self._entries[key] = value
        self._entries.move_to_end(key)
        while len(self._entries) > self.limit:
            self._entries.popitem(last=False)

    def delete(self, key: K) -> bool:
        return self._entries.pop(key, None) is not None

    def clear(self) -> None:
        self._entries.clear()

    def values(self) -> list[V]:
        return list(self._entries.values())

    def keys(self) -> list[K]:
        return list(self._entries.keys())


@dataclass
class _CachedMember:
    detail: GuildMemberDetail
    cached_at: float


@dataclass(frozen=True)
class CacheStats:
    guilds: int
    channels: int
    roles: int
    members: int
    hits: int
    misses: int


def _text(data: Mapping[str, Any], key: str) -> str:
    value: object = data.get(key)
    return value if isinstance(value, str) else ""


class BotCache:
    def __init__(
        self,
        api: RcordApi,
        *,
        enabled: bool = True,
        max_guilds: int = 100,
        max_channels: int = 2_000,
        max_roles: int = 2_000,
        max_members: int = 10_000,
        member_ttl: float = 60.0,
    ) -> None:
        self._api = api
        self.enabled = enabled
        self.guilds: LruMap[str, Guild] = LruMap(max_guilds)
        self.channels: LruMap[str, Channel] = LruMap(max_channels)
        self.roles: LruMap[str, Role] = LruMap(max_roles)
        self._members: LruMap[str, _CachedMember] = LruMap(max_members)
        self.voice_states: LruMap[str, VoiceState] = LruMap(max_members)
        self._channel_lists: LruMap[str, bool] = LruMap(max_guilds)
        self._role_lists: LruMap[str, bool] = LruMap(max_guilds)
        self._member_ttl = member_ttl
        self._trust_members = False
        self._hits = 0
        self._misses = 0

    @property
    def stats(self) -> CacheStats:
        return CacheStats(len(self.guilds), len(self.channels), len(self.roles), len(self._members), self._hits, self._misses)

    @property
    def tracks_members(self) -> bool:
        return self._trust_members

    def clear(self) -> None:
        self.guilds.clear()
        self.channels.clear()
        self.roles.clear()
        self._members.clear()
        self.voice_states.clear()
        self._channel_lists.clear()
        self._role_lists.clear()

    def _forget_shard(self, shard_id: int, num_shards: int) -> None:
        guilds = set(self.guilds.keys())
        guilds.update(channel["guild_id"] for channel in self.channels.values())
        guilds.update(role["guild_id"] for role in self.roles.values())
        guilds.update(key.partition(":")[0] for key in (*self._members.keys(), *self.voice_states.keys()))
        for guild_id in guilds:
            if shard_index(guild_id, num_shards) == shard_id:
                self._drop_guild(guild_id)

    def reset(self, ready: ReadyPayload) -> None:
        shard = ready.get("shard")
        if shard is None:
            self.clear()
        else:
            self._forget_shard(shard[0], shard[1])
        application = ready.get("application")
        intents = 0 if application is None else application["intents"]
        self._trust_members = bool(intents & Intents.GUILD_MEMBERS)
        if not self.enabled:
            return
        for guild in ready["guilds"]:
            self.guilds.set(guild["id"], guild)
        for state in ready.get("voice_states", []):
            self._voice(state)
        channels = ready.get("channels")
        if channels is not None:
            for channel in channels:
                self.channels.set(channel["id"], channel)
            for guild in ready["guilds"]:
                self._channel_lists.set(guild["id"], True)

    def _drop_guild(self, guild_id: str) -> None:
        self.guilds.delete(guild_id)
        self._channel_lists.delete(guild_id)
        self._role_lists.delete(guild_id)
        for channel in self.channels.values():
            if channel["guild_id"] == guild_id:
                self.channels.delete(channel["id"])
        for role in self.roles.values():
            if role["guild_id"] == guild_id:
                self.roles.delete(role["id"])
        for key in self._members.keys():
            if key.startswith(f"{guild_id}:"):
                self._members.delete(key)
        for key in self.voice_states.keys():
            if key.startswith(f"{guild_id}:"):
                self.voice_states.delete(key)

    def _voice(self, state: VoiceState) -> None:
        guild_id = state.get("guild_id")
        if not guild_id:
            return
        key = f"{guild_id}:{state['user_id']}"
        if state.get("channel_id") is None:
            self.voice_states.delete(key)
        else:
            self.voice_states.set(key, state)

    def apply(self, event: str, data: object) -> None:
        if not self.enabled or not isinstance(data, Mapping):
            return
        payload = cast("Mapping[str, Any]", data)
        if event == "GUILD_CREATE":
            guild = cast("Guild", payload["guild"])
            self.guilds.set(guild["id"], guild)
            channels = payload.get("channels")
            if isinstance(channels, list):
                for channel in cast("list[Channel]", channels):
                    self.channels.set(channel["id"], channel)
                self._channel_lists.set(guild["id"], True)
            states = payload.get("voice_states")
            if isinstance(states, list):
                for state in cast("list[VoiceState]", states):
                    self._voice(state)
        elif event == "VOICE_STATE_UPDATE":
            self._voice(cast("VoiceState", dict(payload)))
        elif event == "GUILD_UPDATE":
            self.guilds.set(_text(payload, "id"), cast("Guild", payload))
        elif event == "GUILD_DELETE":
            self._drop_guild(_text(payload, "id"))
        elif event in ("CHANNEL_CREATE", "CHANNEL_UPDATE"):
            self.channels.set(_text(payload, "id"), cast("Channel", dict(payload)))
        elif event == "CHANNEL_DELETE":
            removed = _text(payload, "id")
            self.channels.delete(removed)
            for channel in self.channels.values():
                if channel["parent_id"] == removed:
                    detached: Channel = {**channel, "parent_id": None}
                    self.channels.set(channel["id"], detached)
        elif event in ("GUILD_ROLE_CREATE", "GUILD_ROLE_UPDATE"):
            self.roles.set(_text(payload, "id"), cast("Role", dict(payload)))
        elif event == "GUILD_ROLE_DELETE":
            role_id = _text(payload, "role_id")
            guild_id = _text(payload, "guild_id")
            self.roles.delete(role_id)
            for key in self._members.keys():
                cached = self._members.peek(key)
                if cached is not None and key.startswith(f"{guild_id}:") and role_id in cached.detail["role_ids"]:
                    cached.detail = {**cached.detail, "role_ids": [entry for entry in cached.detail["role_ids"] if entry != role_id]}
        elif event == "GUILD_MEMBER_ADD":
            user = payload["user"]
            self._members.set(f"{_text(payload, 'guild_id')}:{user['id']}", _CachedMember({"user": user, "role_ids": []}, time.monotonic()))
        elif event == "GUILD_MEMBER_UPDATE":
            cached = self._members.peek(f"{_text(payload, 'guild_id')}:{_text(payload, 'user_id')}")
            if cached is not None:
                detail: GuildMemberDetail = {"user": cached.detail["user"], "role_ids": list(cast("list[str]", payload.get("role_ids", [])))}
                nick = cached.detail.get("nick")
                if nick is not None:
                    detail["nick"] = nick
                until: object = payload.get("communication_disabled_until")
                if isinstance(until, int):
                    detail["timed_out_until"] = until
                cached.detail = detail
                cached.cached_at = time.monotonic()
        elif event == "GUILD_MEMBER_PROFILE_UPDATE":
            cached = self._members.peek(f"{_text(payload, 'guild_id')}:{_text(payload, 'user_id')}")
            if cached is not None:
                nick: object = payload.get("nick")
                refreshed: GuildMemberDetail = {"user": cached.detail["user"], "role_ids": list(cached.detail["role_ids"])}
                if isinstance(nick, str):
                    refreshed["nick"] = nick
                timed_out = cached.detail.get("timed_out_until")
                if timed_out is not None:
                    refreshed["timed_out_until"] = timed_out
                cached.detail = refreshed
        elif event == "GUILD_MEMBER_REMOVE":
            self._members.delete(f"{_text(payload, 'guild_id')}:{_text(payload, 'user_id')}")
            self.voice_states.delete(f"{_text(payload, 'guild_id')}:{_text(payload, 'user_id')}")
        elif event == "GUILD_BAN_ADD":
            user = cast("Mapping[str, Any]", payload.get("user", {}))
            self._members.delete(f"{_text(payload, 'guild_id')}:{_text(user, 'id')}")

    def get_guild(self, guild_id: str) -> Guild | None:
        return self.guilds.peek(guild_id)

    def get_channel(self, channel_id: str) -> Channel | None:
        return self.channels.peek(channel_id)

    def get_role(self, role_id: str) -> Role | None:
        return self.roles.peek(role_id)

    def get_member(self, guild_id: str, user_id: str) -> GuildMemberDetail | None:
        cached = self._members.peek(f"{guild_id}:{user_id}")
        if cached is None or not self._fresh(cached):
            return None
        return cached.detail

    def _fresh(self, cached: _CachedMember) -> bool:
        return self._trust_members or time.monotonic() - cached.cached_at < self._member_ttl

    async def guild(self, guild_id: str) -> Guild:
        cached = self.guilds.get(guild_id) if self.enabled else None
        if cached is not None:
            self._hits += 1
            return cached
        self._misses += 1
        fetched = await self._api.guild(guild_id)
        if self.enabled:
            self.guilds.set(fetched["id"], fetched)
        return fetched

    async def channel(self, channel_id: str) -> Channel:
        cached = self.channels.get(channel_id) if self.enabled else None
        if cached is not None:
            self._hits += 1
            return cached
        self._misses += 1
        fetched = await self._api.channel(channel_id)
        if self.enabled:
            self.channels.set(fetched["id"], fetched)
        return fetched

    async def guild_channels(self, guild_id: str) -> list[Channel]:
        if self.enabled and guild_id in self._channel_lists:
            self._hits += 1
            listed = [channel for channel in self.channels.values() if channel["guild_id"] == guild_id]
            return sorted(listed, key=lambda channel: channel["position"])
        self._misses += 1
        fetched = await self._api.channels(guild_id)
        if self.enabled:
            for channel in fetched:
                self.channels.set(channel["id"], channel)
            self._channel_lists.set(guild_id, True)
        return fetched

    async def guild_roles(self, guild_id: str) -> list[Role]:
        if self.enabled and guild_id in self._role_lists:
            self._hits += 1
            listed = [role for role in self.roles.values() if role["guild_id"] == guild_id]
            return sorted(listed, key=lambda role: role["position"])
        self._misses += 1
        fetched = await self._api.roles(guild_id)
        if self.enabled:
            for role in fetched:
                self.roles.set(role["id"], role)
            self._role_lists.set(guild_id, True)
        return fetched

    async def role(self, guild_id: str, role_id: str) -> Role | None:
        cached = self.roles.get(role_id) if self.enabled else None
        if cached is not None:
            self._hits += 1
            return cached
        return next((role for role in await self.guild_roles(guild_id) if role["id"] == role_id), None)

    async def member(self, guild_id: str, user_id: str) -> GuildMemberDetail:
        cached = self._members.get(f"{guild_id}:{user_id}") if self.enabled else None
        if cached is not None and self._fresh(cached):
            self._hits += 1
            return cached.detail
        self._misses += 1
        fetched = await self._api.member(guild_id, user_id)
        if self.enabled:
            self._members.set(f"{guild_id}:{user_id}", _CachedMember(fetched, time.monotonic()))
        return fetched

    def voice_state(self, guild_id: str, user_id: str) -> VoiceState | None:
        return self.voice_states.peek(f"{guild_id}:{user_id}")

    def voice_channel_of(self, guild_id: str, user_id: str) -> str | None:
        state = self.voice_state(guild_id, user_id)
        return None if state is None else state.get("channel_id")

    def voice_members(self, channel_id: str) -> list[VoiceState]:
        return [state for state in self.voice_states.values() if state.get("channel_id") == channel_id]

    async def member_channel_permissions(self, channel_id: str, user_id: str) -> int:
        channel = await self.channel(channel_id)
        parent: Channel | None = None
        parent_id = channel.get("parent_id")
        if parent_id:
            try:
                parent = await self.channel(parent_id)
            except Exception:
                parent = None
        base = await self.member_permissions(channel["guild_id"], user_id)
        member = await self.member(channel["guild_id"], user_id)
        inherited = [] if parent is None else list(parent.get("permission_overwrites", []))
        overwrites = layered_overwrites(inherited, list(channel.get("permission_overwrites", [])))
        access = MemberAccess(channel["guild_id"], user_id, list(member["role_ids"]), base)
        return channel_permissions(access, overwrites)

    async def member_permissions(self, guild_id: str, user_id: str) -> int:
        guild = await self.guild(guild_id)
        if guild["owner_id"] == user_id:
            return ALL_PERMISSIONS
        member = await self.member(guild_id, user_id)
        granted = 0
        for role in await self.guild_roles(guild_id):
            if role["id"] == guild_id or role["id"] in member["role_ids"]:
                granted |= role["permissions"]
        return granted
