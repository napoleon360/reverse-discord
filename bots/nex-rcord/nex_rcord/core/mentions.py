from __future__ import annotations

import re
from collections.abc import Mapping
from dataclasses import dataclass, field

_SENTINEL = chr(0)
_USER_TOKEN = re.compile(r"<@!?(\d{1,20})>")
_ROLE_TOKEN = re.compile(r"<@&(\d{1,20})>")
_BROADCAST = re.compile(r"@(everyone|here)\b")
_UNESCAPED_AT = re.compile(r"(?<!\\)((?:\\\\)*)@")
_PLACEHOLDER = re.compile(_SENTINEL + r"(\d+)" + _SENTINEL)


@dataclass(frozen=True)
class AllowedMentions:
    users: bool = True
    user_ids: frozenset[str] = field(default_factory=frozenset[str])
    role_ids: frozenset[str] = field(default_factory=frozenset[str])
    everyone: bool = False

    @classmethod
    def default(cls) -> AllowedMentions:
        return cls()

    @classmethod
    def nobody(cls) -> AllowedMentions:
        return cls(users=False)

    @classmethod
    def only_users(cls, *user_ids: str) -> AllowedMentions:
        return cls(users=False, user_ids=frozenset(user_ids))

    def with_roles(self, *role_ids: str) -> AllowedMentions:
        return AllowedMentions(self.users, self.user_ids, self.role_ids | frozenset(role_ids), self.everyone)

    def allows_user(self, user_id: str) -> bool:
        return self.users or user_id in self.user_ids


def _escaped(text: str, index: int) -> bool:
    run = 0
    while run < index and text[index - run - 1] == "\\":
        run += 1
    return run % 2 == 1


def neutralize(text: str, allowed: AllowedMentions | None = None, role_names: Mapping[str, str] | None = None, user_names: Mapping[str, str] | None = None) -> str:
    rules = allowed or AllowedMentions.default()
    roles = role_names or {}
    users = user_names or {}
    kept: list[str] = []

    def keep(token: str) -> str:
        kept.append(token)
        return f"{_SENTINEL}{len(kept) - 1}{_SENTINEL}"

    def user(match: re.Match[str]) -> str:
        identifier = match.group(1)
        if rules.allows_user(identifier):
            return keep(match.group(0))
        return "@" + users.get(identifier, "membre")

    def role(match: re.Match[str]) -> str:
        identifier = match.group(1)
        if identifier in rules.role_ids:
            return keep(match.group(0))
        return "@" + roles.get(identifier, "role")

    def broadcast(match: re.Match[str]) -> str:
        return keep(match.group(0)) if rules.everyone and not _escaped(match.string, match.start()) else match.group(0)

    working = text.replace(_SENTINEL, "")
    working = _USER_TOKEN.sub(user, working)
    working = _ROLE_TOKEN.sub(role, working)
    working = _BROADCAST.sub(broadcast, working)
    working = _UNESCAPED_AT.sub(lambda match: match.group(1) + "\\@", working)
    return _PLACEHOLDER.sub(lambda match: kept[int(match.group(1))], working)


def role_tokens(text: str) -> list[str]:
    return _ROLE_TOKEN.findall(text)
