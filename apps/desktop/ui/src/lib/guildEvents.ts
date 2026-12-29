import { get, writable } from "svelte/store";
import { idSegment, request } from "./api";
import type { Id } from "./api";
import { eventCounts, onDispatch } from "./panels";
import { perAccount } from "./perAccount";
import { eventReminderAt, upcomingEvents } from "./socialView";
import type { EventStatus, GuildEvent } from "./socialView";
import { app, run } from "./store";

export type EventDraft = {
  name: string;
  description: string;
  channel_id: Id | null;
  starts_at: number;
  ends_at: number | null;
};

const CLOCK_MS = 30_000;

export const guildEvents = writable<Record<Id, GuildEvent[]>>({});

export const eventClock = writable(nowSecs());

function nowSecs(): number {
  return Math.floor(Date.now() / 1000);
}

function recount(): void {
  const now = nowSecs();
  eventClock.set(now);
  const counts: Record<Id, number> = {};
  for (const [guildId, events] of Object.entries(get(guildEvents))) {
    counts[guildId] = upcomingEvents(events, now).length;
  }
  eventCounts.set(counts);
}

function store(guildId: Id, change: (events: GuildEvent[]) => GuildEvent[]): void {
  guildEvents.update((all) => ({ ...all, [guildId]: change(all[guildId] ?? []) }));
  recount();
}

function upsert(event: GuildEvent, keepInterest: boolean): void {
  store(event.guild_id, (events) => {
    const known = events.find((entry) => entry.id === event.id);
    const next =
      keepInterest && known !== undefined
        ? {
            ...event,
            interested: known.interested,
            reminder_at:
              known.starts_at === event.starts_at && known.status === event.status
                ? known.reminder_at
                : eventReminderAt({ ...event, interested: known.interested }, nowSecs()),
          }
        : event;
    return [...events.filter((entry) => entry.id !== event.id), next];
  });
}

function receive(event: string, payload: Record<string, unknown>): void {
  const guildId = typeof payload.guild_id === "string" ? payload.guild_id : null;
  if (event === "GUILD_DELETE" && typeof payload.id === "string") {
    const gone = payload.id;
    guildEvents.update((all) =>
      Object.fromEntries(Object.entries(all).filter(([id]) => id !== gone)),
    );
    recount();
    return;
  }
  if (guildId === null || !(guildId in get(guildEvents))) {
    return;
  }
  if (event === "GUILD_EVENT_CREATE" || event === "GUILD_EVENT_UPDATE") {
    upsert(payload as GuildEvent, true);
  } else if (event === "GUILD_EVENT_DELETE") {
    store(guildId, (events) => events.filter((entry) => entry.id !== payload.id));
  } else if (event === "GUILD_EVENT_USER_ADD" || event === "GUILD_EVENT_USER_REMOVE") {
    const mine = payload.user_id === get(app).user?.id;
    const interested = event === "GUILD_EVENT_USER_ADD";
    store(guildId, (events) =>
      events.map((entry) =>
        entry.id === payload.event_id
          ? {
              ...entry,
              interested_count:
                typeof payload.interested_count === "number"
                  ? payload.interested_count
                  : entry.interested_count,
              interested: mine ? interested : entry.interested,
              reminder_at: mine
                ? eventReminderAt({ ...entry, interested }, nowSecs())
                : entry.reminder_at,
            }
          : entry,
      ),
    );
  }
}

onDispatch(receive);
setInterval(recount, CLOCK_MS);
perAccount(() => {
  guildEvents.set({});
  recount();
});

export async function watchGuildEvents(guildId: Id): Promise<void> {
  const listed = await run(() =>
    request<GuildEvent[]>("GET", `/guilds/${idSegment(guildId)}/events`),
  );
  if (listed !== undefined) {
    store(guildId, () => listed);
  }
}

export async function createGuildEvent(guildId: Id, draft: EventDraft): Promise<boolean> {
  const created = await run(() =>
    request<GuildEvent>("POST", `/guilds/${idSegment(guildId)}/events`, draft),
  );
  if (created === undefined) {
    return false;
  }
  upsert(created, false);
  return true;
}

export async function changeGuildEvent(
  event: GuildEvent,
  patch: Partial<EventDraft> & { status?: EventStatus },
): Promise<boolean> {
  const updated = await run(() =>
    request<GuildEvent>(
      "PATCH",
      `/guilds/${idSegment(event.guild_id)}/events/${idSegment(event.id)}`,
      patch,
    ),
  );
  if (updated === undefined) {
    return false;
  }
  upsert(updated, false);
  return true;
}

export async function deleteGuildEvent(event: GuildEvent): Promise<void> {
  const done = await run(async () => {
    await request<void>(
      "DELETE",
      `/guilds/${idSegment(event.guild_id)}/events/${idSegment(event.id)}`,
    );
    return true;
  });
  if (done === true) {
    store(event.guild_id, (events) => events.filter((entry) => entry.id !== event.id));
  }
}

export async function setInterested(event: GuildEvent, wanted: boolean): Promise<void> {
  const updated = await run(() =>
    request<GuildEvent>(
      wanted ? "PUT" : "DELETE",
      `/guilds/${idSegment(event.guild_id)}/events/${idSegment(event.id)}/interested`,
    ),
  );
  if (updated !== undefined) {
    upsert(updated, false);
  }
}
