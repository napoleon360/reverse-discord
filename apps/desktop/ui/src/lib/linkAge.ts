import { onDispatch } from "./panels";

const CLOSING: ReadonlySet<string> = new Set([
  "DM_UPDATE",
  "GUILD_UPDATE",
  "GUILD_MEMBER_REMOVE",
  "GUILD_MEMBER_UPDATE",
  "GUILD_ROLE_UPDATE",
  "GUILD_ROLE_DELETE",
  "CHANNEL_DELETE",
  "CHANNEL_OVERWRITE_UPDATE",
  "CHANNEL_OVERWRITE_DELETE",
  "CHANNEL_PERMISSIONS_SYNC",
]);

const EXPIRY_MARGIN_MS = 5_000;

const received = new WeakMap<object, number>();
let closings = 0;
let greeted = false;

onDispatch((event) => {
  if (CLOSING.has(event) || (event === "READY" && greeted)) {
    closings += 1;
  }
  greeted ||= event === "READY";
});

export function dated<T extends object>(file: T): T {
  received.set(file, closings);
  return file;
}

function linkPast(url: string): boolean {
  try {
    const expiry = Number(new URL(url).searchParams.get("exp"));
    return Number.isFinite(expiry) && expiry > 0 && expiry * 1000 <= Date.now() + EXPIRY_MARGIN_MS;
  } catch {
    return false;
  }
}

export function linkClosed(file: object, url: string): boolean {
  return (received.get(file) ?? closings) < closings || linkPast(url);
}

export async function reopened(url: string, refresh: () => Promise<boolean>, current: () => string | null): Promise<string | null> {
  if (await refresh()) {
    return current();
  }
  return linkPast(url) ? null : url;
}
