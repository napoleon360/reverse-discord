from __future__ import annotations

from collections.abc import Awaitable, Callable, Iterator
from typing import Generic, Protocol, TypeVar

CORE = "core"

Rank = Callable[[str], int]
Restore = Callable[[], None]
CloseJob = Callable[[], Awaitable[None]]

T = TypeVar("T")
K = TypeVar("K")
V = TypeVar("V")


class Scoped(Protocol):
    owner: str

    def forget(self, owner: str) -> Restore: ...

    def reorder(self, rank: Rank) -> None: ...


def rank_in(order: tuple[str, ...]) -> Rank:
    def rank(owner: str) -> int:
        return order.index(owner) if owner in order else -1

    return rank


class OwnedList(Generic[T]):
    def __init__(self) -> None:
        self._items: list[tuple[str, T]] = []

    def add(self, owner: str, item: T) -> None:
        self._items.append((owner, item))

    def __iter__(self) -> Iterator[T]:
        return iter([item for _, item in self._items])

    def __len__(self) -> int:
        return len(self._items)

    def owned_by(self, owner: str) -> list[T]:
        return [item for holder, item in self._items if holder == owner]

    def forget(self, owner: str) -> Restore:
        removed = [entry for entry in self._items if entry[0] == owner]
        self._items = [entry for entry in self._items if entry[0] != owner]

        def restore() -> None:
            self._items.extend(removed)

        return restore

    def reorder(self, rank: Rank) -> None:
        self._items.sort(key=lambda entry: rank(entry[0]))


class OwnedMap(Generic[K, V]):
    def __init__(self) -> None:
        self._items: dict[K, tuple[str, V]] = {}

    def put(self, owner: str, key: K, value: V) -> None:
        self._items[key] = (owner, value)

    def get(self, key: K) -> V | None:
        found = self._items.get(key)
        return None if found is None else found[1]

    def __contains__(self, key: object) -> bool:
        return key in self._items

    def __len__(self) -> int:
        return len(self._items)

    def keys(self) -> list[K]:
        return list(self._items)

    def values(self) -> list[V]:
        return [value for _, value in self._items.values()]

    def owner_of(self, key: K) -> str | None:
        found = self._items.get(key)
        return None if found is None else found[0]

    def forget(self, owner: str) -> Restore:
        removed = {key: entry for key, entry in self._items.items() if entry[0] == owner}
        for key in removed:
            del self._items[key]

        def restore() -> None:
            self._items.update(removed)

        return restore

    def reorder(self, rank: Rank) -> None:
        self._items = dict(sorted(self._items.items(), key=lambda pair: rank(pair[1][0])))


class Closers:
    def __init__(self) -> None:
        self.owner = CORE
        self._jobs: OwnedList[CloseJob] = OwnedList()

    def append(self, job: CloseJob) -> None:
        self._jobs.add(self.owner, job)

    def __iter__(self) -> Iterator[CloseJob]:
        return iter(self._jobs)

    def __len__(self) -> int:
        return len(self._jobs)

    def owned_by(self, owner: str) -> list[CloseJob]:
        return self._jobs.owned_by(owner)

    def forget(self, owner: str) -> Restore:
        return self._jobs.forget(owner)

    def reorder(self, rank: Rank) -> None:
        self._jobs.reorder(rank)
