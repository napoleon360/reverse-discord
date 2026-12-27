import type { DmChannel, Id } from "./api";

export const SECRETS_MAX = 2_000;

const ID = /^\d{1,20}$/;

export function secretsKey(userId: Id): string {
  return `rcord.secretDms.v1:${userId}`;
}

export function knownSecrets(userId: Id): Id[] {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(secretsKey(userId)) ?? "null");
    return Array.isArray(parsed) ? parsed.filter((entry): entry is Id => typeof entry === "string" && ID.test(entry)) : [];
  } catch {
    return [];
  }
}

export function noteSecrets(userId: Id, dmIds: readonly Id[]): void {
  const known = knownSecrets(userId);
  const added = dmIds.filter((id) => !known.includes(id));
  if (added.length === 0) {
    return;
  }
  try {
    localStorage.setItem(secretsKey(userId), JSON.stringify([...known, ...added].slice(-SECRETS_MAX)));
  } catch {
    return;
  }
}

export function forgetSecrets(userId: Id): void {
  try {
    localStorage.removeItem(secretsKey(userId));
  } catch {
    return;
  }
}

export function keptSecret(dms: DmChannel[], secrets: ReadonlySet<Id>): DmChannel[] {
  return dms.some((dm) => dm.is_encrypted !== true && secrets.has(dm.id))
    ? dms.map((dm) => (secrets.has(dm.id) ? { ...dm, is_encrypted: true } : dm))
    : dms;
}
