import type { Id } from "./api";
import { recall, remember } from "./look";

export type OutboxTarget = { kind: "channel"; id: Id; guildId: Id | null } | { kind: "dm"; id: Id };

export type OutboxStatus = "waiting" | "sending" | "failed";

export type OutboxItem = {
  key: string;
  target: OutboxTarget;
  body: string;
  text: string;
  replyId: Id | null;
  attachmentIds: Id[];
  silent: boolean;
  ttlSecs: number | null;
  ping?: boolean;
  publicWeb?: boolean;
  anchor: Id | null;
  uncertain: boolean;
  status: OutboxStatus;
  error: string | null;
  createdAt: number;
  triedAt?: number;
};

const STORAGE_PREFIX = "rcord.outbox";
const DECIMAL_ID = /^\d{1,20}$/;
const KEY_PATTERN = /^[A-Za-z0-9-]{1,64}$/;
const MAX_ITEMS = 200;
const SETTLE_MS = 4_000;
const TURN_MS = 20_000;
const TURN_CHECK_MS = 120;

let counter = 0;

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
}

function id(value: unknown): Id | null {
  return typeof value === "string" && DECIMAL_ID.test(value) ? value : null;
}

export function outboxStorageKey(baseUrl: string, userId: Id): string {
  return `${STORAGE_PREFIX}:${baseUrl}:${userId}`;
}

export function newOutboxKey(): string {
  counter += 1;
  if (typeof crypto !== "undefined" && typeof crypto.randomUUID === "function") {
    return crypto.randomUUID();
  }
  return `${Date.now().toString(36)}-${counter.toString(36)}-${Math.random().toString(36).slice(2, 10)}`;
}

function readTarget(value: unknown): OutboxTarget | null {
  const payload = record(value);
  const target = id(payload?.id);
  if (payload === null || target === null) {
    return null;
  }
  if (payload.kind === "dm") {
    return { kind: "dm", id: target };
  }
  if (payload.kind === "channel") {
    return { kind: "channel", id: target, guildId: id(payload.guildId) };
  }
  return null;
}

function readItem(value: unknown, live: boolean): OutboxItem | null {
  const payload = record(value);
  if (payload === null) {
    return null;
  }
  const target = readTarget(payload.target);
  const key = payload.key;
  if (
    target === null ||
    typeof key !== "string" ||
    !KEY_PATTERN.test(key) ||
    typeof payload.body !== "string" ||
    typeof payload.text !== "string"
  ) {
    return null;
  }
  const attachments = Array.isArray(payload.attachmentIds)
    ? payload.attachmentIds.flatMap((entry) => {
        const parsed = id(entry);
        return parsed === null ? [] : [parsed];
      })
    : [];
  const failed = payload.status === "failed";
  const sending = live && payload.status === "sending";
  return {
    key,
    target,
    body: payload.body,
    text: payload.text,
    replyId: id(payload.replyId),
    attachmentIds: attachments,
    silent: payload.silent === true,
    ping: payload.ping === true,
    publicWeb: payload.publicWeb === true,
    ttlSecs: typeof payload.ttlSecs === "number" && payload.ttlSecs > 0 ? payload.ttlSecs : null,
    anchor: id(payload.anchor),
    uncertain: payload.uncertain === true || payload.status === "sending",
    status: failed ? "failed" : sending ? "sending" : "waiting",
    error: failed && typeof payload.error === "string" ? payload.error : null,
    createdAt: typeof payload.createdAt === "number" ? payload.createdAt : Date.now(),
    ...(typeof payload.triedAt === "number" ? { triedAt: payload.triedAt } : {}),
  };
}

export function loadOutbox(storageKey: string, live = false): OutboxItem[] {
  try {
    const parsed: unknown = JSON.parse(recall(storageKey) ?? "null");
    if (!Array.isArray(parsed)) {
      return [];
    }
    const items: OutboxItem[] = [];
    for (const entry of parsed) {
      const item = readItem(entry, live);
      if (item !== null && !items.some((known) => known.key === item.key)) {
        items.push(item);
      }
    }
    return items.slice(0, MAX_ITEMS);
  } catch {
    return [];
  }
}

export function saveOutbox(storageKey: string, items: OutboxItem[]): boolean {
  return remember(storageKey, items.length === 0 ? null : JSON.stringify(items.slice(0, MAX_ITEMS)));
}

export function abandoned(item: OutboxItem): OutboxItem {
  return item.status === "sending" ? { ...item, status: "waiting", uncertain: true } : item;
}

export async function inTurn(storageKey: string, work: () => Promise<void>): Promise<boolean> {
  const locks = (navigator as { locks?: LockManager }).locks;
  if (locks !== undefined) {
    await locks.request(storageKey, work);
    return true;
  }
  const turnKey = `${storageKey}:turn`;
  const holder = recall(turnKey);
  if (holder !== null && Number(holder.split(" ")[1]) > Date.now()) {
    return false;
  }
  const mine = newOutboxKey();
  const hold = (): boolean => remember(turnKey, `${mine} ${Date.now() + TURN_MS}`);
  const held = (): boolean => recall(turnKey)?.startsWith(`${mine} `) === true;
  const noted = hold();
  await new Promise((done) => setTimeout(done, TURN_CHECK_MS));
  if (noted && !held()) {
    return false;
  }
  const renewal = setInterval(hold, TURN_MS / 4);
  try {
    await work();
  } finally {
    clearInterval(renewal);
    if (held()) {
      remember(turnKey, null);
    }
  }
  return true;
}

export function settlesIn(item: OutboxItem, now: number): number {
  const left = (item.triedAt ?? item.createdAt) + SETTLE_MS - now;
  return item.uncertain ? Math.min(Math.max(left, 0), SETTLE_MS) : 0;
}

export function outboxFull(items: OutboxItem[]): boolean {
  return items.length >= MAX_ITEMS;
}

export function sameConversation(item: OutboxItem, kind: OutboxTarget["kind"], conversationId: Id): boolean {
  return item.target.kind === kind && item.target.id === conversationId;
}
