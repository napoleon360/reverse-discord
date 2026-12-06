import type { Id } from "./api";

export const EPHEMERALS_PER_CONVERSATION = 50;
export const EPHEMERALS_TOTAL = 200;

type Kept = { id: Id };

type Flagged = { app?: { ephemeral?: boolean } };

export type EphemeralShelf<T extends Kept> = {
  scope: Id | null;
  messages: readonly T[];
};

export type EphemeralBook<T extends Kept> = ReadonlyMap<Id, EphemeralShelf<T>>;

export type EphemeralLimits = {
  perConversation: number;
  total: number;
};

export type MessageWindow = {
  fromStart: boolean;
  toPresent: boolean;
};

const DEFAULT_LIMITS: EphemeralLimits = {
  perConversation: EPHEMERALS_PER_CONVERSATION,
  total: EPHEMERALS_TOTAL,
};

function compareIds(left: Id, right: Id): number {
  if (left.length !== right.length) {
    return left.length - right.length;
  }
  return left < right ? -1 : left > right ? 1 : 0;
}

export function emptyEphemerals<T extends Kept>(): EphemeralBook<T> {
  return new Map<Id, EphemeralShelf<T>>();
}

export function isEphemeral(message: Flagged): boolean {
  return message.app?.ephemeral === true;
}

export function ephemeralCount<T extends Kept>(book: EphemeralBook<T>): number {
  let count = 0;
  for (const shelf of book.values()) {
    count += shelf.messages.length;
  }
  return count;
}

export function keptEphemerals<T extends Kept>(book: EphemeralBook<T>, conversationId: Id): readonly T[] {
  return book.get(conversationId)?.messages ?? [];
}

function sorted<T extends Kept>(messages: readonly T[]): T[] {
  return [...messages].sort((left, right) => compareIds(left.id, right.id));
}

function oldestConversation<T extends Kept>(book: EphemeralBook<T>): Id | null {
  let found: Id | null = null;
  let oldest: Id | null = null;
  for (const [conversationId, shelf] of book) {
    const first = shelf.messages[0];
    if (first !== undefined && (oldest === null || compareIds(first.id, oldest) < 0)) {
      oldest = first.id;
      found = conversationId;
    }
  }
  return found;
}

export function keepEphemeral<T extends Kept>(
  book: EphemeralBook<T>,
  conversationId: Id,
  scope: Id | null,
  message: T,
  limits: EphemeralLimits = DEFAULT_LIMITS,
): EphemeralBook<T> {
  const perConversation = Math.max(1, Math.floor(limits.perConversation));
  const total = Math.max(1, Math.floor(limits.total));
  const next = new Map(book);
  const others = keptEphemerals(book, conversationId).filter((kept) => kept.id !== message.id);
  next.set(conversationId, { scope, messages: sorted([...others, message]).slice(-perConversation) });
  let excess = ephemeralCount(next) - total;
  while (excess > 0) {
    const crowded = oldestConversation(next);
    const shelf = crowded === null ? undefined : next.get(crowded);
    if (crowded === null || shelf === undefined) {
      break;
    }
    if (shelf.messages.length <= 1) {
      next.delete(crowded);
    } else {
      next.set(crowded, { scope: shelf.scope, messages: shelf.messages.slice(1) });
    }
    excess -= 1;
  }
  return next;
}

export function patchEphemeral<T extends Kept>(
  book: EphemeralBook<T>,
  messageId: Id,
  transform: (message: T) => T,
): EphemeralBook<T> {
  for (const [conversationId, shelf] of book) {
    if (shelf.messages.some((kept) => kept.id === messageId)) {
      const next = new Map(book);
      next.set(conversationId, {
        scope: shelf.scope,
        messages: shelf.messages.map((kept) => (kept.id === messageId ? transform(kept) : kept)),
      });
      return next;
    }
  }
  return book;
}

export function dropEphemeral<T extends Kept>(book: EphemeralBook<T>, messageId: Id): EphemeralBook<T> {
  for (const [conversationId, shelf] of book) {
    if (shelf.messages.some((kept) => kept.id === messageId)) {
      const next = new Map(book);
      const messages = shelf.messages.filter((kept) => kept.id !== messageId);
      if (messages.length === 0) {
        next.delete(conversationId);
      } else {
        next.set(conversationId, { scope: shelf.scope, messages });
      }
      return next;
    }
  }
  return book;
}

export function dropEphemeralConversation<T extends Kept>(book: EphemeralBook<T>, conversationId: Id): EphemeralBook<T> {
  if (!book.has(conversationId)) {
    return book;
  }
  const next = new Map(book);
  next.delete(conversationId);
  return next;
}

export function dropEphemeralScope<T extends Kept>(book: EphemeralBook<T>, scope: Id): EphemeralBook<T> {
  const next = new Map<Id, EphemeralShelf<T>>();
  for (const [conversationId, shelf] of book) {
    if (shelf.scope !== scope) {
      next.set(conversationId, shelf);
    }
  }
  return next.size === book.size ? book : next;
}

export function withoutEphemerals<T extends Kept & Flagged>(messages: readonly T[]): T[] {
  return messages.filter((message) => !isEphemeral(message));
}

export function shownEphemerals<T extends Kept & Flagged>(messages: readonly T[]): Set<Id> {
  const shown = new Set<Id>();
  for (const message of messages) {
    if (isEphemeral(message)) {
      shown.add(message.id);
    }
  }
  return shown;
}

export function weaveEphemerals<T extends Kept>(
  listed: readonly T[],
  kept: readonly T[],
  span: MessageWindow,
  shown: ReadonlySet<Id> = new Set<Id>(),
): T[] {
  const result = [...listed];
  if (kept.length === 0) {
    return result;
  }
  const known = new Set(listed.map((message) => message.id));
  const first = listed[0]?.id;
  const last = listed[listed.length - 1]?.id;
  for (const message of sorted(kept)) {
    if (known.has(message.id)) {
      continue;
    }
    const afterStart = span.fromStart || (first !== undefined && compareIds(message.id, first) > 0);
    const beforeEnd = span.toPresent || (last !== undefined && compareIds(message.id, last) < 0);
    if (!shown.has(message.id) && !(afterStart && beforeEnd)) {
      continue;
    }
    let index = result.length;
    while (index > 0) {
      const previous = result[index - 1];
      if (previous === undefined || compareIds(previous.id, message.id) < 0) {
        break;
      }
      index -= 1;
    }
    result.splice(index, 0, message);
  }
  return result;
}
