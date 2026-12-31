import { get } from "svelte/store";
import { ApiError, getToken, idSegment, request } from "./api";
import type { Id } from "./api";
import { activitySessions, activityStage, activityStageLayout, channelActivities } from "./activityState";
import type { ActivityPlace, ActivityRole, ActivitySession, ActivitySummary } from "./activityState";
import type { CatalogEntry } from "./embeddedBridge";
import { gameRecords, gameRejection, holdsLiveSeat, isGameActivity, mergeGameState } from "./games/gameSync";
import type { GameStatePayload } from "./games/gameSync";
import { onDispatch } from "./panels";
import { app, playFx } from "./store";
import { sendGatewayOp } from "./sharedActions";
import { pushToast } from "./toasts";

export const ACTIVITY_BUSY_CODE = 40115;
export const ACTIVITY_FULL_CODE = 40116;
export const ACTIVITY_NOT_IN_VOICE_CODE = 40117;
export const ACTIVITY_UNAVAILABLE_CODE = 40118;
export const ACTIVITY_ENTRY_URL_CODE = 40119;
export const ACTIVITY_LIMIT_CODE = 40120;
export const ACTIVITY_GAME_IN_PROGRESS_CODE = 40122;
export const OP_ACTIVITY_ACTION = 15;
export const LIVE_GAME_HOLD =
  "Vous jouez une partie en cours : terminez-la ou abandonnez-la avant d'ouvrir une autre activité.";
export const OP_ACTIVITY_STATE_PATCH = 16;

export type ActivityCard = { session?: ActivitySummary | null; joined?: boolean };

export type ActivityPatch = {
  max_players?: number;
  state?: "lobby" | "playing" | "finished";
  host_id?: Id;
  settings?: Record<string, unknown>;
};

export type LaunchOutcome =
  | { status: "launched"; session: ActivitySession }
  | { status: "busy"; message: string }
  | { status: "refused"; message: string };

const ENDINGS: Record<string, string> = {
  closed: "L'activité a été terminée.",
  empty: "L'activité s'est terminée : plus aucun participant.",
  host_left: "L'activité s'est terminée : l'hôte est parti.",
  replaced: "Une autre activité l'a remplacée dans ce salon vocal.",
  idle: "L'activité a été fermée après une longue inactivité.",
  revoked: "L'application n'est plus approuvée par l'administrateur de l'instance.",
  channel_closed: "Le salon de cette activité n'est plus disponible.",
  removed: "Vous ne pouvez plus participer à cette activité.",
};

let stop: (() => void) | null = null;
const selfEnded = new Set<Id>();

function isSession(value: unknown): value is ActivitySession {
  const session = value as Partial<ActivitySession> | null;
  return (
    typeof session === "object" &&
    session !== null &&
    typeof session.session_id === "string" &&
    typeof session.activity_id === "string" &&
    typeof session.channel_id === "string" &&
    typeof session.seq === "number" &&
    Array.isArray(session.participants)
  );
}

function summaries(value: unknown): ActivitySummary[] {
  return Array.isArray(value)
    ? value.filter(
        (entry): entry is ActivitySummary =>
          typeof entry === "object" && entry !== null && typeof (entry as ActivitySummary).session_id === "string",
      )
    : [];
}

export function adoptSession(session: ActivitySession): void {
  activitySessions.update((known) => {
    const current = known[session.session_id];
    return current !== undefined && current.seq > session.seq ? known : { ...known, [session.session_id]: session };
  });
}

function dropSession(sessionId: Id): ActivitySession | null {
  const dropped = get(activitySessions)[sessionId] ?? null;
  if (dropped !== null) {
    activitySessions.update((known) => {
      const { [sessionId]: _gone, ...kept } = known;
      return kept;
    });
  }
  if (get(activityStage) === sessionId) {
    activityStage.set(null);
  }
  gameRecords.update((known) => {
    const { [sessionId]: _game, ...kept } = known;
    return kept;
  });
  return dropped;
}

function isGamePayload(value: unknown): value is GameStatePayload {
  const payload = value as Partial<GameStatePayload> | null;
  return typeof payload === "object" && payload !== null && typeof payload.session_id === "string" && typeof payload.rev === "number";
}

export function sendGameAction(sessionId: Id, payload: Record<string, unknown>): boolean {
  return sendGatewayOp(OP_ACTIVITY_ACTION, { session_id: sessionId, payload });
}

const syncAsked = new Map<Id, number>();

function applyGameState(payload: unknown): void {
  if (!isGamePayload(payload)) {
    return;
  }
  const now = performance.now();
  const merged = mergeGameState(get(gameRecords)[payload.session_id], payload, now);
  if (merged === null) {
    const game = payload.game as { delta?: unknown } | null;
    if (game?.delta === true && now - (syncAsked.get(payload.session_id) ?? -Infinity) > 1_000) {
      syncAsked.set(payload.session_id, now);
      sendGameAction(payload.session_id, { type: "sync" });
    }
    return;
  }
  if (!merged.changed) {
    return;
  }
  gameRecords.update((known) => ({ ...known, [payload.session_id]: merged.record }));
  if (merged.sync) {
    sendGameAction(payload.session_id, { type: "sync" });
  }
}

function setChannel(channelId: Id, sessions: ActivitySummary[]): void {
  const state = get(app);
  const known = new Set((get(channelActivities)[channelId] ?? []).map((entry) => entry.session_id));
  const started = sessions.some((entry) => !known.has(entry.session_id) && entry.host_id !== state.user?.id);
  if (started && state.voice.connected && state.voice.channelId === channelId) {
    playFx("ui.activity_invite");
  }
  channelActivities.update((known) => {
    const { [channelId]: _previous, ...others } = known;
    return sessions.length === 0 ? others : { ...others, [channelId]: sessions };
  });
}

export async function refreshActivities(): Promise<void> {
  const active = await request<{ sessions?: unknown; channels?: unknown; games?: unknown }>("GET", "/activities/active");
  const sessions: Record<Id, ActivitySession> = {};
  for (const session of Array.isArray(active.sessions) ? active.sessions : []) {
    if (isSession(session)) {
      sessions[session.session_id] = session;
    }
  }
  const channels: Record<Id, ActivitySummary[]> = {};
  for (const summary of summaries(active.channels)) {
    channels[summary.channel_id] = [...(channels[summary.channel_id] ?? []), summary];
  }
  activitySessions.set(sessions);
  channelActivities.set(channels);
  gameRecords.update((known) => {
    const kept: typeof known = {};
    for (const [sessionId, record] of Object.entries(known)) {
      if (sessions[sessionId] !== undefined) {
        kept[sessionId] = record;
      }
    }
    return kept;
  });
  for (const game of Array.isArray(active.games) ? active.games : []) {
    applyGameState(game);
  }
  const staged = get(activityStage);
  if (staged !== null && sessions[staged] === undefined) {
    activityStage.set(null);
  }
  const resumed = Object.values(sessions).sort((left, right) => right.created_at - left.created_at)[0];
  if (get(activityStage) === null && resumed !== undefined) {
    const record = get(gameRecords)[resumed.session_id];
    activityStageLayout.set(record !== undefined && holdsLiveSeat(record.view) ? "focused" : "pip");
    activityStage.set(resumed.session_id);
  }
}

export function liveGameElsewhere(sessionId: Id | null): Id | null {
  for (const [other, record] of Object.entries(get(gameRecords))) {
    if (other !== sessionId && get(activitySessions)[other] !== undefined && holdsLiveSeat(record.view)) {
      return other;
    }
  }
  return null;
}

function stage(sessionId: Id): void {
  const records = get(gameRecords);
  for (const other of Object.keys(get(activitySessions))) {
    const record = records[other];
    if (other !== sessionId && (record === undefined || !holdsLiveSeat(record.view))) {
      void leaveActivity(other).catch(() => undefined);
    }
  }
  activityStageLayout.set("focused");
  activityStage.set(sessionId);
}

export function resumeActivity(sessionId: Id): void {
  stage(sessionId);
}

function applyPatch(payload: Record<string, unknown>): void {
  const sessionId = typeof payload.session_id === "string" ? payload.session_id : null;
  const seq = typeof payload.seq === "number" ? payload.seq : null;
  if (sessionId === null || seq === null) {
    return;
  }
  activitySessions.update((known) => {
    const session = known[sessionId];
    if (session === undefined || session.seq >= seq) {
      return known;
    }
    const shared: Record<string, unknown> = { ...(session.shared_state ?? {}) };
    if (typeof payload.set === "object" && payload.set !== null) {
      Object.assign(shared, payload.set);
    }
    for (const key of Array.isArray(payload.unset) ? payload.unset : []) {
      if (typeof key === "string") {
        delete shared[key];
      }
    }
    return { ...known, [sessionId]: { ...session, shared_state: shared, seq } };
  });
}

function onEvent(event: string, payload: Record<string, unknown>): void {
  if (event === "READY") {
    void refreshActivities().catch(() => undefined);
  } else if (event === "ACTIVITY_SESSION_CREATE" || event === "ACTIVITY_SESSION_UPDATE") {
    if (isSession(payload)) {
      adoptSession(payload);
    }
  } else if (event === "ACTIVITY_SESSION_DELETE") {
    const sessionId = typeof payload.session_id === "string" ? payload.session_id : null;
    const reason = typeof payload.reason === "string" ? payload.reason : "closed";
    const dropped = sessionId === null ? null : dropSession(sessionId);
    const silent = sessionId !== null && selfEnded.delete(sessionId);
    if (dropped !== null && reason !== "left" && !silent) {
      pushToast({
        title: dropped.name,
        body: ENDINGS[reason] ?? "L'activité est terminée.",
        tone: "info",
        action: null,
      });
    }
  } else if (event === "ACTIVITY_CHANNEL_UPDATE") {
    if (typeof payload.channel_id === "string") {
      setChannel(payload.channel_id, summaries(payload.sessions));
    }
  } else if (event === "ACTIVITY_STATE_PATCH") {
    applyPatch(payload);
  } else if (event === "ACTIVITY_GAME_STATE") {
    applyGameState(payload);
  } else if (event === "ACTIVITY_REJECTED" && typeof payload.session_id === "string") {
    const session = get(activitySessions)[payload.session_id];
    if (session !== undefined && isGameActivity(session.activity_id)) {
      gameRejection.set({
        sessionId: payload.session_id,
        error: typeof payload.error === "string" ? payload.error : null,
        reason: typeof payload.reason === "string" ? payload.reason : "invalid",
        at: Date.now(),
      });
    }
  }
}

export function followActivities(): void {
  if (stop !== null) {
    return;
  }
  stop = onDispatch(onEvent);
  if (getToken() !== null) {
    void refreshActivities().catch(() => undefined);
  }
}

const REFUSALS: Record<number, string> = {
  [ACTIVITY_BUSY_CODE]: "Une activité est déjà en cours dans ce salon vocal.",
  [ACTIVITY_FULL_CODE]: "Toutes les places de joueur sont prises : vous pouvez regarder en spectateur.",
  [ACTIVITY_NOT_IN_VOICE_CODE]: "Rejoignez d'abord ce salon vocal pour y lancer ou y rejoindre une activité.",
  [ACTIVITY_UNAVAILABLE_CODE]: "Cette activité n'est pas, ou n'est plus, disponible sur cette instance.",
  [ACTIVITY_ENTRY_URL_CODE]:
    "Adresse refusée : elle doit commencer par https://, viser un nom de domaine public, sans port, sans identifiants et sans fragment « # ».",
  [ACTIVITY_LIMIT_CODE]: "Trop d'activités ouvertes à la fois : fermez-en une avant d'en lancer une autre.",
  [ACTIVITY_GAME_IN_PROGRESS_CODE]:
    "Une partie est en cours : les joueurs gardent leur place et les options se règlent depuis le salon de la partie.",
};

export function describeActivityError(failure: unknown, fallback: string): string {
  if (!(failure instanceof ApiError)) {
    return fallback;
  }
  const known = REFUSALS[failure.code ?? 0];
  if (known !== undefined) {
    return known;
  }
  if (failure.status === 404) {
    return "Cette activité est terminée.";
  }
  if (failure.status === 429) {
    return "Trop de demandes d'un coup : patientez quelques secondes.";
  }
  if (failure.status === 403) {
    return "Action refusée : il vous manque la permission nécessaire dans ce salon.";
  }
  return fallback;
}

export async function loadCatalog(): Promise<CatalogEntry[]> {
  const catalog = await request<{ activities?: CatalogEntry[] }>("GET", "/activities/catalog");
  return Array.isArray(catalog.activities) ? catalog.activities : [];
}

function launchPath(place: ActivityPlace): string {
  return place.guildId === null ? `/dms/${idSegment(place.channelId)}/activities` : `/channels/${idSegment(place.channelId)}/activities`;
}

export async function launchActivity(place: ActivityPlace, activityId: string, replace: boolean): Promise<LaunchOutcome> {
  if (liveGameElsewhere(null) !== null) {
    return { status: "refused", message: LIVE_GAME_HOLD };
  }
  const replaced = replace
    ? Object.values(get(activitySessions))
        .filter((session) => session.channel_id === place.channelId)
        .map((session) => session.session_id)
    : [];
  for (const sessionId of replaced) {
    selfEnded.add(sessionId);
  }
  try {
    const launched = await request<{ session: ActivitySession }>("POST", launchPath(place), {
      activity_id: activityId,
      replace,
    });
    adoptSession(launched.session);
    stage(launched.session.session_id);
    return { status: "launched", session: launched.session };
  } catch (failure) {
    for (const sessionId of replaced) {
      selfEnded.delete(sessionId);
    }
    if (failure instanceof ApiError && failure.code === ACTIVITY_BUSY_CODE) {
      return { status: "busy", message: describeActivityError(failure, "") };
    }
    return { status: "refused", message: describeActivityError(failure, "Lancement impossible pour le moment.") };
  }
}

export async function joinActivity(sessionId: Id, role: ActivityRole, ready?: boolean): Promise<ActivitySession> {
  const session = await request<ActivitySession>("POST", `/activities/${idSegment(sessionId)}/join`, {
    role,
    ...(ready === undefined ? {} : { ready }),
  });
  adoptSession(session);
  return session;
}

export async function openActivity(sessionId: Id, role: ActivityRole): Promise<string | null> {
  if (liveGameElsewhere(sessionId) !== null) {
    return LIVE_GAME_HOLD;
  }
  const known = get(activitySessions)[sessionId];
  try {
    if (known === undefined) {
      await joinActivity(sessionId, role);
    }
    stage(sessionId);
    return null;
  } catch (failure) {
    return describeActivityError(failure, "Impossible de rejoindre cette activité.");
  }
}

export async function leaveActivity(sessionId: Id): Promise<void> {
  try {
    await request("POST", `/activities/${idSegment(sessionId)}/leave`);
  } catch (failure) {
    if (!(failure instanceof ApiError) || failure.status !== 404) {
      throw failure;
    }
  }
  dropSession(sessionId);
}

export async function endActivity(sessionId: Id): Promise<void> {
  selfEnded.add(sessionId);
  try {
    await request("DELETE", `/activities/${idSegment(sessionId)}`);
  } catch (failure) {
    selfEnded.delete(sessionId);
    throw failure;
  }
}

export async function updateActivity(sessionId: Id, patch: ActivityPatch): Promise<void> {
  adoptSession(await request<ActivitySession>("PATCH", `/activities/${idSegment(sessionId)}/settings`, patch));
}

export async function inviteToActivity(sessionId: Id): Promise<boolean> {
  const posted = await request<{ message_id?: Id | null }>("POST", `/activities/${idSegment(sessionId)}/invite`);
  return typeof posted.message_id === "string";
}

export function authorizeActivity(
  sessionId: Id,
  shown: { name: string; entry_url: string },
): Promise<{ code: string; expires_in: number }> {
  return request<{ code: string; expires_in: number }>("POST", `/activities/${idSegment(sessionId)}/authorize`, { shown });
}

export async function loadActivityCard(sessionId: Id): Promise<ActivityCard> {
  return request<ActivityCard>("GET", `/activities/${idSegment(sessionId)}`);
}
