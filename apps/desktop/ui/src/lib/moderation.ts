import { get } from "svelte/store";
import * as api from "./apiAll";
import type { AuditActionType, AuditLogEntry, Id, ReportStatus, User } from "./apiAll";
import { compareIds } from "./format";
import { AUDITED_PERMISSIONS, grantsAny } from "./permissions";
import { app, applyMemberRemove, applyMemberUpdate, dropBan, entries, findUser, readAuditEntry, readUser, upsertBan, withActors } from "./store";
import { attempt } from "./lateActions";
import { memberPermissions } from "./sharedActions";
import type { AppState, Attempt } from "./store";

const AUDIT_PAGE = 50;

function noGuild<T>(): Attempt<T> {
  return { ok: false, error: "Aucun serveur sélectionné" };
}

export function auditActors(state: AppState): Id[] {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  const listed: Id[] = guild === undefined ? [] : [guild.owner_id];
  for (const member of state.members) {
    const powers = memberPermissions(state, member.id);
    if (!listed.includes(member.id) && grantsAny(powers, AUDITED_PERMISSIONS)) {
      listed.push(member.id);
    }
  }
  for (const actor of state.audit?.actors ?? []) {
    if (!listed.includes(actor)) {
      listed.push(actor);
    }
  }
  return listed;
}

export function auditUser(state: AppState, userId: Id): User | null {
  return state.audit?.users[userId] ?? findUser(state, userId);
}

const MODERATION_ERRORS: Partial<Record<number, string>> = {
  400: "Demande invalide : la raison doit faire au plus 512 caractères et vous ne pouvez pas vous viser vous-même",
  403: "Action refusée : permission ou rang insuffisant",
  404: "Membre introuvable sur ce serveur",
  429: "Trop d'actions de modération, réessayez dans un instant",
};

export async function kickMember(userId: Id, reason: string): Promise<Attempt<void>> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return noGuild();
  }
  return attempt(async () => {
    await api.kickMember(guildId, userId, reason);
    applyMemberRemove({ guild_id: guildId, user_id: userId });
  }, MODERATION_ERRORS);
}

export async function banMember(
  userId: Id,
  reason: string,
  deleteMessageSeconds: number,
): Promise<Attempt<void>> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return noGuild();
  }
  return attempt(async () => {
    const ban = await api.banMember(guildId, userId, reason, deleteMessageSeconds);
    applyMemberRemove({ guild_id: guildId, user_id: userId });
    app.update((state) => upsertBan(state, ban, true));
  }, MODERATION_ERRORS);
}

export async function unbanMember(userId: Id, reason = ""): Promise<Attempt<void>> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return noGuild();
  }
  return attempt(async () => {
    await api.unbanMember(guildId, userId, reason);
    app.update((state) => dropBan(state, guildId, userId));
  }, { ...MODERATION_ERRORS, 404: "Cet utilisateur n'est pas banni" });
}

export async function timeoutMember(
  userId: Id,
  durationSeconds: number | null,
  reason: string,
): Promise<Attempt<void>> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return noGuild();
  }
  return attempt(async () => {
    const updated = await api.setMemberTimeout(guildId, userId, durationSeconds, reason);
    applyMemberUpdate(updated);
  }, MODERATION_ERRORS);
}

export async function loadBans(): Promise<void> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return;
  }
  app.update((state) => ({
    ...state,
    bans: {
      guildId,
      loading: true,
      error: null,
      bans: state.bans?.guildId === guildId ? state.bans.bans : [],
    },
  }));
  const outcome = await attempt(() => api.listBans(guildId));
  app.update((state) => {
    const list = state.bans;
    if (list === null || list.guildId !== guildId) {
      return state;
    }
    return outcome.ok
      ? { ...state, bans: { guildId, loading: false, error: null, bans: outcome.value } }
      : { ...state, bans: { ...list, loading: false, error: outcome.error } };
  });
}

function mergeAudit(current: AuditLogEntry[], incoming: unknown[]): AuditLogEntry[] {
  const merged = new Map<Id, AuditLogEntry>();
  for (const entry of current) {
    merged.set(entry.id, entry);
  }
  for (const raw of incoming) {
    const entry = readAuditEntry(raw);
    if (entry !== null) {
      merged.set(entry.id, entry);
    }
  }
  return [...merged.values()].sort((left, right) => compareIds(right.id, left.id));
}

function indexUsers(known: Record<Id, User>, listed: unknown[]): Record<Id, User> {
  const users = { ...known };
  for (const raw of listed) {
    const user = readUser(raw);
    if (user !== null) {
      users[user.id] = user;
    }
  }
  return users;
}

async function fetchAudit(
  guildId: Id,
  actionType: AuditActionType | null,
  actorId: Id | null,
  before: Id | null,
): Promise<void> {
  const outcome = await attempt(() =>
    api.listAuditLog(guildId, { actionType, actorId, before, limit: AUDIT_PAGE }),
  );
  app.update((state) => {
    const audit = state.audit;
    if (
      audit === null ||
      audit.guildId !== guildId ||
      audit.actionType !== actionType ||
      audit.actorId !== actorId
    ) {
      return state;
    }
    if (!outcome.ok) {
      return { ...state, audit: { ...audit, loading: false, error: outcome.error } };
    }
    const page = entries(outcome.value.entries);
    const fresh = mergeAudit(audit.entries, page);
    return {
      ...state,
      audit: {
        ...audit,
        entries: fresh,
        users: indexUsers(audit.users, entries(outcome.value.users)),
        actors: withActors(audit.actors, fresh),
        loading: false,
        complete: page.length < AUDIT_PAGE,
        error: null,
      },
    };
  });
}

export async function loadAuditLog(
  actionType: AuditActionType | null,
  actorId: Id | null,
): Promise<void> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return;
  }
  app.update((state) => {
    const previous = state.audit?.guildId === guildId ? state.audit : null;
    return {
      ...state,
      audit: {
        guildId,
        actionType,
        actorId,
        entries: [],
        users: previous?.users ?? {},
        actors: previous?.actors ?? [],
        loading: true,
        complete: false,
        error: null,
      },
    };
  });
  await fetchAudit(guildId, actionType, actorId, null);
}

export async function loadOlderAudit(): Promise<void> {
  const audit = get(app).audit;
  const last = audit?.entries[audit.entries.length - 1];
  if (audit === null || audit.loading || audit.complete || last === undefined) {
    return;
  }
  app.update((state) =>
    state.audit === audit ? { ...state, audit: { ...audit, loading: true, error: null } } : state,
  );
  await fetchAudit(audit.guildId, audit.actionType, audit.actorId, last.id);
}

export async function loadGuildReports(status: ReportStatus | null): Promise<void> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return;
  }
  app.update((state) => ({
    ...state,
    reports: {
      guildId,
      status,
      loading: true,
      error: null,
      reports: state.reports?.guildId === guildId && state.reports.status === status
        ? state.reports.reports
        : [],
    },
  }));
  const outcome = await attempt(() => api.listReports(guildId, status));
  app.update((state) => {
    const queue = state.reports;
    if (queue === null || queue.guildId !== guildId || queue.status !== status) {
      return state;
    }
    return outcome.ok
      ? { ...state, reports: { ...queue, loading: false, error: null, reports: outcome.value } }
      : { ...state, reports: { ...queue, loading: false, error: outcome.error } };
  });
}

export async function setGuildReportStatus(
  reportId: Id,
  status: ReportStatus,
): Promise<Attempt<void>> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return noGuild();
  }
  return attempt(async () => {
    const updated = await api.updateReport(guildId, reportId, status);
    app.update((state) => {
      const queue = state.reports;
      if (queue === null || queue.guildId !== updated.guild_id) {
        return state;
      }
      const reports =
        queue.status !== null && queue.status !== updated.status
          ? queue.reports.filter((report) => report.id !== updated.id)
          : queue.reports.map((report) => (report.id === updated.id ? updated : report));
      return { ...state, reports: { ...queue, reports } };
    });
  });
}
