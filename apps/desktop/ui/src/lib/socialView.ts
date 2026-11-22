import type { DmChannel, Id, Relationship, ThreadInfo, User } from "./api";

export type EventStatus = "scheduled" | "active" | "completed" | "canceled";

export type GuildEvent = {
  id: Id;
  guild_id: Id;
  channel_id: Id | null;
  creator_id: Id;
  name: string;
  description: string;
  starts_at: number;
  ends_at: number | null;
  status: EventStatus;
  interested_count: number;
  interested: boolean;
};

export const THREAD_NAME_MAX = 100;
export const GROUP_MAX_MEMBERS = 10;
export const EVENT_NAME_MAX = 100;
export const EVENT_DESCRIPTION_MAX = 1000;
export const EVENT_OPEN_ENDED_SECS = 86_400;
export const NOTE_MAX = 256;

function compare(left: Id, right: Id): number {
  if (left.length !== right.length) {
    return left.length - right.length;
  }
  return left < right ? -1 : left > right ? 1 : 0;
}

export function defaultThreadName(content: string): string {
  const line = content.replace(/\s+/g, " ").trim();
  const name = Array.from(line).slice(0, 40).join("").trim();
  return name === "" ? "Nouveau fil" : name;
}

export function replyLabel(count: number): string {
  return count <= 0 ? "Aucune réponse" : `${count} réponse${count > 1 ? "s" : ""}`;
}

export function sortThreads(list: readonly ThreadInfo[]): ThreadInfo[] {
  return [...list].sort((left, right) => {
    if (left.archived !== right.archived) {
      return left.archived ? 1 : -1;
    }
    return compare(right.last_message_id ?? right.id, left.last_message_id ?? left.id);
  });
}

export function eventStatus(event: GuildEvent, nowSecs: number): EventStatus {
  if (event.status === "completed" || event.status === "canceled") {
    return event.status;
  }
  const end = event.ends_at ?? event.starts_at + EVENT_OPEN_ENDED_SECS;
  if (nowSecs >= end) {
    return "completed";
  }
  return event.status === "active" || nowSecs >= event.starts_at ? "active" : "scheduled";
}

export function upcomingEvents(events: readonly GuildEvent[], nowSecs: number): GuildEvent[] {
  return events
    .filter((event) => {
      const status = eventStatus(event, nowSecs);
      return status === "scheduled" || status === "active";
    })
    .sort((left, right) => left.starts_at - right.starts_at || compare(left.id, right.id));
}

export function eventsLabel(count: number): string {
  return `${count} événement${count > 1 ? "s" : ""}`;
}

export function interestLabel(count: number): string {
  return count <= 0
    ? "Personne n'est encore intéressé"
    : `${count} personne${count > 1 ? "s" : ""} intéressée${count > 1 ? "s" : ""}`;
}

function pad(value: number): string {
  return String(value).padStart(2, "0");
}

export function toLocalInput(secs: number): string {
  const date = new Date(secs * 1000);
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${pad(
    date.getHours(),
  )}:${pad(date.getMinutes())}`;
}

export function fromLocalInput(value: string): number | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})T(\d{2}):(\d{2})/.exec(value);
  if (match === null) {
    return null;
  }
  const [year, month, day, hour, minute] = match.slice(1).map(Number);
  const date = new Date(year, month - 1, day, hour, minute);
  const secs = Math.floor(date.getTime() / 1000);
  return Number.isFinite(secs) ? secs : null;
}

export function eventWhen(event: GuildEvent, nowSecs: number): string {
  const status = eventStatus(event, nowSecs);
  if (status === "active") {
    return "En cours";
  }
  if (status === "completed") {
    return "Terminé";
  }
  if (status === "canceled") {
    return "Annulé";
  }
  const start = new Date(event.starts_at * 1000);
  const today = new Date(nowSecs * 1000);
  const time = `${pad(start.getHours())}:${pad(start.getMinutes())}`;
  const sameDay = (left: Date, right: Date): boolean =>
    left.getFullYear() === right.getFullYear() &&
    left.getMonth() === right.getMonth() &&
    left.getDate() === right.getDate();
  if (sameDay(start, today)) {
    return `Aujourd'hui à ${time}`;
  }
  const tomorrow = new Date(today);
  tomorrow.setDate(tomorrow.getDate() + 1);
  if (sameDay(start, tomorrow)) {
    return `Demain à ${time}`;
  }
  return `Le ${pad(start.getDate())}/${pad(start.getMonth() + 1)}/${start.getFullYear()} à ${time}`;
}

export function eventDraftIssue(
  name: string,
  startsAt: number | null,
  endsAt: number | null,
  nowSecs: number,
): string | null {
  const length = Array.from(name.trim()).length;
  if (length === 0 || length > EVENT_NAME_MAX) {
    return `Le nom doit compter de 1 à ${EVENT_NAME_MAX} caractères.`;
  }
  if (startsAt === null) {
    return "Indiquez la date et l'heure de début.";
  }
  if (startsAt < nowSecs - 300) {
    return "Le début doit être dans le futur.";
  }
  if (endsAt !== null && endsAt <= startsAt) {
    return "La fin doit venir après le début.";
  }
  return null;
}

export function groupCandidates(
  relationships: readonly Relationship[],
  group: DmChannel,
): User[] {
  const seated = new Set(group.recipients.map((user) => user.id));
  return relationships
    .filter((entry) => entry.kind === "friend" && !seated.has(entry.user.id))
    .map((entry) => entry.user);
}

export function groupFull(group: DmChannel): boolean {
  return group.recipients.length >= GROUP_MAX_MEMBERS;
}

export function canRemoveRecipient(group: DmChannel, selfId: Id | null, targetId: Id): boolean {
  return (
    group.is_group && selfId !== null && group.owner_id === selfId && targetId !== selfId
  );
}

export function mutualTabLabel(kind: "guilds" | "friends", count: number): string {
  const noun = kind === "guilds" ? "Serveurs" : "Amis";
  return `${noun} en commun${count > 0 ? ` (${count})` : ""}`;
}

export function noteIssue(note: string): string | null {
  return Array.from(note.trim()).length > NOTE_MAX
    ? `La note ne peut pas dépasser ${NOTE_MAX} caractères.`
    : null;
}
