import type { Id } from "./api";

export type SealedRooms = { entered: Id[]; seen: Id[] };

export const ENTERED_MAX = 200;
export const SEEN_MAX = 200;

const ID = /^\d{1,20}$/;

export function roomsKey(userId: Id): string {
  return `rcord.sealed.v1:${userId}`;
}

function ids(value: unknown, max: number): Id[] {
  if (!Array.isArray(value)) {
    return [];
  }
  const kept = value.filter((entry): entry is Id => typeof entry === "string" && ID.test(entry));
  return [...new Set(kept)].slice(-max);
}

export function parseRooms(raw: string | null): SealedRooms {
  try {
    const parsed = JSON.parse(raw ?? "null") as Partial<Record<keyof SealedRooms, unknown>> | null;
    return { entered: ids(parsed?.entered, ENTERED_MAX), seen: ids(parsed?.seen, SEEN_MAX) };
  } catch {
    return { entered: [], seen: [] };
  }
}

export function withEntered(rooms: SealedRooms, roomId: Id): SealedRooms {
  return {
    entered: [...rooms.entered.filter((entry) => entry !== roomId), roomId].slice(-ENTERED_MAX),
    seen: rooms.seen.filter((entry) => entry !== roomId),
  };
}

export function withSeen(rooms: SealedRooms, roomIds: readonly Id[]): SealedRooms {
  const announced = roomIds.filter((roomId) => !rooms.entered.includes(roomId));
  if (announced.every((roomId) => rooms.seen.includes(roomId))) {
    return rooms;
  }
  const kept = rooms.seen.filter((entry) => !announced.includes(entry));
  return { entered: rooms.entered, seen: [...kept, ...announced].slice(-SEEN_MAX) };
}

export function without(rooms: SealedRooms, roomId: Id): SealedRooms {
  return {
    entered: rooms.entered.filter((entry) => entry !== roomId),
    seen: rooms.seen.filter((entry) => entry !== roomId),
  };
}

function load(userId: Id): SealedRooms {
  try {
    return parseRooms(localStorage.getItem(roomsKey(userId)));
  } catch {
    return { entered: [], seen: [] };
  }
}

function change(userId: Id, turn: (rooms: SealedRooms) => SealedRooms): void {
  const before = load(userId);
  const next = turn(before);
  if (next === before || JSON.stringify(next) === JSON.stringify(before)) {
    return;
  }
  try {
    localStorage.setItem(roomsKey(userId), JSON.stringify(next));
  } catch {
    return;
  }
}

export function knownSealed(userId: Id, roomId: Id): boolean {
  const { entered, seen } = load(userId);
  return entered.includes(roomId) || seen.includes(roomId);
}

export function noteEntered(userId: Id, roomId: Id): void {
  change(userId, (rooms) => withEntered(rooms, roomId));
}

export function noteSeen(userId: Id, roomIds: readonly Id[]): void {
  change(userId, (rooms) => withSeen(rooms, roomIds));
}

export function forgetRoom(userId: Id, roomId: Id): void {
  change(userId, (rooms) => without(rooms, roomId));
}

export function forgetRooms(userId: Id): void {
  try {
    localStorage.removeItem(roomsKey(userId));
  } catch {
    return;
  }
}
