import { get, writable } from "svelte/store";
import * as api from "./api";
import type {
  Channel,
  ChannelKind,
  ChannelPatch,
  DmChannel,
  DmMessage,
  Guild,
  GuildPatch,
  Id,
  InviteInfo,
  Message,
  ProfilePatch,
  ReactionSummary,
  Relationship,
  RelationshipKind,
  Role,
  RoleSpec,
  SearchHit,
  SearchSort,
  User,
} from "./api";
import { compareIds } from "./format";
import { GatewayConnection } from "./gateway";
import type { GatewayStatus } from "./gateway";
import { ALL_PERMISSIONS, roleColor } from "./permissions";
import {
  handleVoiceSignal,
  hasMicrophone,
  joinVoice,
  leaveVoice,
  removeVoicePeer,
  setMicrophoneEnabled,
  setPeerVolume,
  setPlaybackEnabled,
  voicePeerIds,
  watchSpeaking,
} from "./webrtc";
import type { PeerStatus, SpeakingMonitor, VoiceConnection, VoiceSignal } from "./webrtc";

export type PresenceStatus = "online" | "idle" | "dnd" | "offline";

export type AppMode = "guild" | "home";

export type VoiceState = {
  connected: boolean;
  muted: boolean;
  deafened: boolean;
  endpoint: string | null;
  guildId: Id | null;
  channelId: Id | null;
  ssrc: number | null;
  microphone: boolean;
  peers: Record<Id, PeerStatus>;
};

export type VoicePresence = {
  guildId: Id;
  channelId: Id;
  muted: boolean;
  deafened: boolean;
  streaming: boolean;
};

export type SearchState = {
  open: boolean;
  query: string;
  sort: SearchSort;
  loading: boolean;
  total: number;
  hits: SearchHit[];
};

export type ProfileCard = { userId: Id; x: number; y: number };

export type InviteOptions = { maxUses?: number; ttlSecs?: number };

type VoiceFlags = { muted: boolean; deafened: boolean };

type GuildView = Pick<
  AppState,
  | "channels"
  | "members"
  | "roles"
  | "memberRoles"
  | "activeChannelId"
  | "voiceChannelId"
  | "messages"
  | "historyComplete"
  | "highlightedMessageId"
  | "channelPermissions"
  | "replyTo"
  | "pinsOpen"
  | "pins"
  | "search"
>;

type ChannelView = Pick<
  AppState,
  | "activeChannelId"
  | "messages"
  | "historyComplete"
  | "highlightedMessageId"
  | "channelPermissions"
  | "replyTo"
  | "pins"
>;

export type AppState = {
  baseUrl: string;
  token: string | null;
  user: User | null;
  mode: AppMode;
  guilds: Guild[];
  activeGuildId: Id | null;
  channels: Channel[];
  activeChannelId: Id | null;
  voiceChannelId: Id | null;
  messages: Message[];
  historyComplete: boolean;
  highlightedMessageId: Id | null;
  members: User[];
  roles: Role[];
  memberRoles: Record<Id, Id[]>;
  channelPermissions: number;
  replyTo: Message | null;
  pinsOpen: boolean;
  pins: Message[];
  search: SearchState;
  relationships: Relationship[];
  dms: DmChannel[];
  activeDmId: Id | null;
  dmMessages: DmMessage[];
  dmUnread: Record<Id, number>;
  presences: Record<Id, PresenceStatus>;
  voiceStates: Record<Id, VoicePresence>;
  speaking: Record<Id, boolean>;
  userVolumes: Record<Id, number>;
  screenSharing: boolean;
  profileCard: ProfileCard | null;
  voice: VoiceState;
  gatewayStatus: GatewayStatus;
  error: string | null;
};

const BASE_URL_KEY = "rcord.baseUrl";
const TOKEN_KEY = "rcord.token";
const VOLUMES_KEY = "rcord.userVolumes";
const PRESENCE_VALUES: readonly string[] = ["online", "idle", "dnd", "offline"];
const RELATIONSHIP_KINDS: readonly string[] = ["pending_out", "pending_in", "friend", "blocked"];
const HISTORY_PAGE = 50;
const SEARCH_PAGE = 25;
const JUMP_MAX_PAGES = 6;
const HIGHLIGHT_MS = 4000;
export const VOLUME_PERCENT_MAX = 200;

function idleVoice(): VoiceState {
  return {
    connected: false,
    muted: false,
    deafened: false,
    endpoint: null,
    guildId: null,
    channelId: null,
    ssrc: null,
    microphone: false,
    peers: {},
  };
}

function closedSearch(): SearchState {
  return { open: false, query: "", sort: "relevance", loading: false, total: 0, hits: [] };
}

function emptyChannelView(channelId: Id | null): ChannelView {
  return {
    activeChannelId: channelId,
    messages: [],
    historyComplete: false,
    highlightedMessageId: null,
    channelPermissions: 0,
    replyTo: null,
    pins: [],
  };
}

function emptyGuildView(): GuildView {
  return {
    ...emptyChannelView(null),
    channels: [],
    members: [],
    roles: [],
    memberRoles: {},
    voiceChannelId: null,
    pinsOpen: false,
    search: closedSearch(),
  };
}

export function isEveryoneRole(role: Role): boolean {
  return role.id === role.guild_id;
}

export function sortChannels(list: Channel[]): Channel[] {
  return [...list].sort(
    (left, right) => left.position - right.position || compareIds(left.id, right.id),
  );
}

function sortRoles(list: Role[]): Role[] {
  return [...list].sort(
    (left, right) =>
      Number(isEveryoneRole(left)) - Number(isEveryoneRole(right)) ||
      right.position - left.position ||
      compareIds(left.id, right.id),
  );
}

function sortMembers(list: User[]): User[] {
  return [...list].sort((left, right) =>
    left.username.localeCompare(right.username, undefined, { sensitivity: "base" }),
  );
}

function recall(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function remember(key: string, value: string | null): void {
  try {
    if (value === null) {
      localStorage.removeItem(key);
    } else {
      localStorage.setItem(key, value);
    }
  } catch {
    return;
  }
}

function clampPercent(value: number): number {
  return Math.min(Math.max(Math.round(value), 0), VOLUME_PERCENT_MAX);
}

function recallVolumes(): Record<Id, number> {
  const stored = recall(VOLUMES_KEY);
  if (stored === null) {
    return {};
  }
  try {
    const parsed: unknown = JSON.parse(stored);
    if (typeof parsed !== "object" || parsed === null) {
      return {};
    }
    const volumes: Record<Id, number> = {};
    for (const [userId, percent] of Object.entries(parsed)) {
      if (/^\d+$/.test(userId) && typeof percent === "number" && Number.isFinite(percent)) {
        volumes[userId] = clampPercent(percent);
      }
    }
    return volumes;
  } catch {
    return {};
  }
}

function initialState(): AppState {
  return {
    baseUrl: api.DEFAULT_BASE_URL,
    token: null,
    user: null,
    mode: "guild",
    guilds: [],
    activeGuildId: null,
    channels: [],
    activeChannelId: null,
    voiceChannelId: null,
    messages: [],
    historyComplete: false,
    highlightedMessageId: null,
    members: [],
    roles: [],
    memberRoles: {},
    channelPermissions: 0,
    replyTo: null,
    pinsOpen: false,
    pins: [],
    search: closedSearch(),
    relationships: [],
    dms: [],
    activeDmId: null,
    dmMessages: [],
    dmUnread: {},
    presences: {},
    voiceStates: {},
    speaking: {},
    userVolumes: recallVolumes(),
    screenSharing: false,
    profileCard: null,
    voice: idleVoice(),
    gatewayStatus: "offline",
    error: null,
  };
}

export const app = writable<AppState>(initialState());

let gateway: GatewayConnection | null = null;
let voiceConnection: VoiceConnection | null = null;
let voiceTarget: { guildId: Id; channelId: Id } | null = null;
let voiceEpoch = 0;
let voiceStale = false;
let pendingSignals: Array<[Id, VoiceSignal]> | null = null;
let speakingMonitor: SpeakingMonitor | null = null;
let searchEpoch = 0;

function describe(failure: unknown): string {
  if (failure instanceof Error && failure.message) {
    return failure.message;
  }
  return "Une erreur inattendue est survenue";
}

function text(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

export function clearError(): void {
  app.update((state) => ({ ...state, error: null }));
}

export function findUser(state: AppState, userId: Id): User | null {
  if (state.user?.id === userId) {
    return state.user;
  }
  const member = state.members.find((entry) => entry.id === userId);
  if (member) {
    return member;
  }
  const related = state.relationships.find((entry) => entry.user.id === userId);
  if (related) {
    return related.user;
  }
  for (const channel of state.dms) {
    const recipient = channel.recipients.find((entry) => entry.id === userId);
    if (recipient) {
      return recipient;
    }
  }
  return null;
}

export function guildPermissions(state: AppState): number {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  const userId = state.user?.id;
  if (!guild || userId === undefined) {
    return 0;
  }
  if (guild.owner_id === userId) {
    return ALL_PERMISSIONS;
  }
  const held = state.memberRoles[userId] ?? [];
  return state.roles
    .filter((role) => isEveryoneRole(role) || held.includes(role.id))
    .reduce((mask, role) => mask | role.permissions, 0);
}

export function isGuildOwner(state: AppState): boolean {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  return guild !== undefined && state.user !== null && guild.owner_id === state.user.id;
}

export function rolesOf(state: AppState, userId: Id): Role[] {
  const held = state.memberRoles[userId] ?? [];
  return state.roles.filter((role) => held.includes(role.id));
}

export function memberColor(state: AppState, userId: Id): string | null {
  const colored = rolesOf(state, userId).find((role) => role.color > 0);
  return colored === undefined ? null : roleColor(colored.color);
}

let mentionCache: { members: User[]; names: ReadonlySet<string> } | null = null;

export function mentionableNames(state: AppState): ReadonlySet<string> {
  if (mentionCache === null || mentionCache.members !== state.members) {
    const names = new Set(state.members.map((member) => member.username.toLowerCase()));
    mentionCache = { members: state.members, names };
  }
  return mentionCache.names;
}

function stopSpeakingMonitor(): void {
  if (speakingMonitor !== null) {
    const monitor = speakingMonitor;
    speakingMonitor = null;
    monitor.stop();
  }
}

function closeVoice(): void {
  stopSpeakingMonitor();
  if (voiceConnection) {
    leaveVoice(voiceConnection);
    voiceConnection = null;
  }
}

function resetVoice(): void {
  voiceEpoch += 1;
  voiceTarget = null;
  voiceStale = false;
  pendingSignals = null;
  closeVoice();
}

function entries(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
}

function readPresence(entry: unknown): [Id, PresenceStatus] | null {
  const payload = record(entry);
  const userId = text(payload?.user_id);
  const status = text(payload?.status);
  if (userId === null || status === null || !PRESENCE_VALUES.includes(status)) {
    return null;
  }
  return [userId, status as PresenceStatus];
}

function readVoiceState(entry: unknown): { userId: Id; presence: VoicePresence | null } | null {
  const payload = record(entry);
  const userId = text(payload?.user_id);
  const guildId = text(payload?.guild_id);
  if (payload === null || userId === null || guildId === null) {
    return null;
  }
  const channelId = text(payload.channel_id);
  if (channelId === null) {
    return { userId, presence: null };
  }
  const presence: VoicePresence = {
    guildId,
    channelId,
    muted: payload.self_mute === true,
    deafened: payload.self_deaf === true,
    streaming: payload.self_stream === true,
  };
  return { userId, presence };
}

function readSignal(payload: Record<string, unknown>): VoiceSignal | null {
  const kind = payload.kind;
  const sdp = text(payload.sdp);
  if ((kind === "offer" || kind === "answer") && sdp !== null) {
    return { kind, sdp };
  }
  const candidate = text(payload.candidate);
  if (kind !== "candidate" || candidate === null) {
    return null;
  }
  const index = payload.sdp_mline_index;
  return {
    kind: "candidate",
    candidate,
    sdp_mid: text(payload.sdp_mid),
    sdp_mline_index: typeof index === "number" ? index : null,
  };
}

function readChannel(payload: Record<string, unknown>): Channel | null {
  const id = text(payload.id);
  const guildId = text(payload.guild_id);
  const name = text(payload.name);
  const kind = payload.kind;
  if (id === null || guildId === null || name === null) {
    return null;
  }
  if (kind !== "text" && kind !== "voice" && kind !== "category") {
    return null;
  }
  const position = typeof payload.position === "number" ? payload.position : 0;
  return { id, guild_id: guildId, name, kind, parent_id: text(payload.parent_id), position };
}

function readGuild(entry: unknown): Guild | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const name = text(payload?.name);
  const ownerId = text(payload?.owner_id);
  if (payload === null || id === null || name === null || ownerId === null) {
    return null;
  }
  return { id, name, owner_id: ownerId, icon_url: text(payload.icon_url) };
}

function readRole(payload: Record<string, unknown>): Role | null {
  const id = text(payload.id);
  const guildId = text(payload.guild_id);
  const name = text(payload.name);
  if (id === null || guildId === null || name === null) {
    return null;
  }
  const count = (value: unknown): number => (typeof value === "number" ? value : 0);
  return {
    id,
    guild_id: guildId,
    name,
    permissions: count(payload.permissions),
    position: count(payload.position),
    color: count(payload.color),
    hoist: payload.hoist === true,
  };
}

function readUser(entry: unknown): User | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const username = text(payload?.username);
  if (payload === null || id === null || username === null) {
    return null;
  }
  return {
    id,
    username,
    display_name: text(payload.display_name),
    avatar_url: text(payload.avatar_url),
    banner_url: text(payload.banner_url),
    bio: text(payload.bio),
    custom_status: text(payload.custom_status),
  };
}

function readDmChannel(entry: unknown): DmChannel | null {
  const payload = record(entry);
  const id = text(payload?.id);
  if (payload === null || id === null) {
    return null;
  }
  const recipients: User[] = [];
  for (const recipient of entries(payload.recipients)) {
    const user = readUser(recipient);
    if (user !== null) {
      recipients.push(user);
    }
  }
  return { id, is_group: payload.is_group === true, name: text(payload.name), recipients };
}

function readDmMessage(entry: unknown): DmMessage | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const dmId = text(payload?.dm_id);
  const authorId = text(payload?.author_id);
  if (payload === null || id === null || dmId === null || authorId === null) {
    return null;
  }
  return {
    id,
    dm_id: dmId,
    author_id: authorId,
    content: text(payload.content) ?? "",
    edited: payload.edited === true,
  };
}

function setPeerStatus(userId: Id, status: PeerStatus | null): void {
  app.update((state) => {
    const peers = { ...state.voice.peers };
    if (status === null) {
      delete peers[userId];
    } else {
      peers[userId] = status;
    }
    return { ...state, voice: { ...state.voice, peers } };
  });
}

function sendSignal(userId: Id, signal: VoiceSignal): void {
  gateway?.sendVoiceSignal(userId, signal);
}

function syncVoiceFlags(): void {
  const { voice, screenSharing } = get(app);
  if (voice.connected && voice.guildId !== null && voice.channelId !== null) {
    gateway?.sendVoiceState(voice.guildId, voice.channelId, {
      muted: voice.muted,
      deafened: voice.deafened,
      streaming: screenSharing,
    });
  }
}

function setSpeaking(userId: Id, speaking: boolean): void {
  app.update((state) => {
    if ((state.speaking[userId] === true) === speaking) {
      return state;
    }
    const next = { ...state.speaking };
    if (speaking) {
      next[userId] = true;
    } else {
      delete next[userId];
    }
    return { ...state, speaking: next };
  });
}

function reportOwnSpeech(speaking: boolean): void {
  const { user, voice } = get(app);
  if (user === null) {
    return;
  }
  const audible = speaking && voice.connected && !voice.muted && !voice.deafened;
  setSpeaking(user.id, audible);
  gateway?.sendSpeaking(audible);
}

function applyReady(payload: Record<string, unknown>): void {
  const presences: Record<Id, PresenceStatus> = {};
  for (const entry of entries(payload.presences)) {
    const parsed = readPresence(entry);
    if (parsed !== null) {
      presences[parsed[0]] = parsed[1];
    }
  }
  const voiceStates: Record<Id, VoicePresence> = {};
  for (const entry of entries(payload.voice_states)) {
    const parsed = readVoiceState(entry);
    if (parsed !== null && parsed.presence !== null) {
      voiceStates[parsed.userId] = parsed.presence;
    }
  }
  app.update((state) => {
    const merged = { ...presences };
    for (const relation of state.relationships) {
      const known = state.presences[relation.user.id];
      if (relation.kind === "friend" && known !== undefined && merged[relation.user.id] === undefined) {
        merged[relation.user.id] = known;
      }
    }
    return { ...state, presences: merged, voiceStates, speaking: {} };
  });
}

function applyVoiceState(payload: Record<string, unknown>): void {
  const parsed = readVoiceState(payload);
  if (parsed === null) {
    return;
  }
  const { userId, presence } = parsed;
  app.update((state) => {
    const voiceStates = { ...state.voiceStates };
    const speaking = { ...state.speaking };
    if (presence === null) {
      delete voiceStates[userId];
      delete speaking[userId];
    } else {
      voiceStates[userId] = presence;
      if (presence.muted) {
        delete speaking[userId];
      }
    }
    return { ...state, voiceStates, speaking };
  });
  const { user } = get(app);
  const elsewhere = presence === null || presence.channelId !== voiceTarget?.channelId;
  if (voiceConnection === null || !elsewhere) {
    return;
  }
  if (userId !== user?.id) {
    removeVoicePeer(voiceConnection, userId);
  } else if (!voiceStale) {
    resetVoice();
    app.update((state) => ({ ...state, voice: idleVoice() }));
  }
}

function applyVoiceSignal(payload: Record<string, unknown>): void {
  const userId = text(payload.user_id);
  const signal = readSignal(payload);
  const channelId = text(payload.channel_id);
  if (userId === null || signal === null || channelId !== voiceTarget?.channelId) {
    return;
  }
  if (voiceConnection !== null) {
    void handleVoiceSignal(voiceConnection, userId, signal);
  } else if (pendingSignals !== null) {
    pendingSignals.push([userId, signal]);
  }
}

function applyVoiceSpeaking(payload: Record<string, unknown>): void {
  const userId = text(payload.user_id);
  if (userId === null || userId === get(app).user?.id) {
    return;
  }
  setSpeaking(userId, payload.speaking === true);
}

function restoreVoice(): void {
  const { guildId, channelId, muted, deafened } = get(app).voice;
  if (!voiceStale || guildId === null || channelId === null) {
    return;
  }
  voiceStale = false;
  void run(() => enterVoice(guildId, channelId, { muted, deafened }));
}

function volumeGains(volumes: Record<Id, number>): Record<Id, number> {
  const gains: Record<Id, number> = {};
  for (const [userId, percent] of Object.entries(volumes)) {
    gains[userId] = percent / 100;
  }
  return gains;
}

async function enterVoice(guildId: Id, channelId: Id, flags: VoiceFlags): Promise<void> {
  voiceEpoch += 1;
  const epoch = voiceEpoch;
  const previousTarget = voiceTarget;
  voiceTarget = { guildId, channelId };
  let server: api.VoiceServer;
  try {
    server = await api.joinVoice(guildId, channelId);
  } catch (failure) {
    if (epoch === voiceEpoch) {
      voiceTarget = previousTarget;
    }
    throw failure;
  }
  if (epoch !== voiceEpoch) {
    return;
  }
  closeVoice();
  pendingSignals = [];
  app.update((state) => {
    const voiceStates = { ...state.voiceStates };
    for (const userId of server.participants) {
      voiceStates[userId] = voiceStates[userId] ?? {
        guildId: server.guild_id,
        channelId: server.channel_id,
        muted: false,
        deafened: false,
        streaming: false,
      };
    }
    return { ...state, voiceStates, voice: { ...idleVoice(), ...flags } };
  });
  let connection: VoiceConnection;
  try {
    connection = await joinVoice({
      endpoint: server.endpoint,
      token: server.token,
      iceServers: server.ice_servers,
      participants: server.participants,
      volumes: volumeGains(get(app).userVolumes),
      sendSignal,
      onPeerStatus: setPeerStatus,
    });
  } catch (failure) {
    if (epoch === voiceEpoch) {
      resetVoice();
      app.update((state) => ({ ...state, voice: idleVoice() }));
      void api.leaveVoice().catch(() => undefined);
    }
    throw failure;
  }
  if (epoch !== voiceEpoch) {
    leaveVoice(connection);
    return;
  }
  voiceConnection = connection;
  const microphone = hasMicrophone(connection);
  const muted = flags.muted || !microphone;
  setMicrophoneEnabled(connection, !muted && !flags.deafened);
  setPlaybackEnabled(connection, !flags.deafened);
  app.update((state) => ({
    ...state,
    voice: {
      connected: true,
      muted,
      deafened: flags.deafened,
      endpoint: server.endpoint,
      guildId: server.guild_id,
      channelId: server.channel_id,
      ssrc: server.ssrc,
      microphone,
      peers: state.voice.peers,
    },
  }));
  speakingMonitor = watchSpeaking(connection.microphone, reportOwnSpeech);
  const queued = pendingSignals ?? [];
  pendingSignals = null;
  for (const [userId, signal] of queued) {
    void handleVoiceSignal(connection, userId, signal);
  }
  const { voiceStates, screenSharing } = get(app);
  for (const userId of voicePeerIds(connection)) {
    if (voiceStates[userId]?.channelId !== server.channel_id) {
      removeVoicePeer(connection, userId);
    }
  }
  if (muted || flags.deafened || screenSharing) {
    syncVoiceFlags();
  }
}

function dropSession(error: string | null): void {
  gateway?.close();
  gateway = null;
  resetVoice();
  api.configure({ token: null });
  remember(TOKEN_KEY, null);
  app.update((state) => ({ ...initialState(), baseUrl: state.baseUrl, error }));
}

async function run<T>(task: () => Promise<T>): Promise<T | undefined> {
  try {
    return await task();
  } catch (failure) {
    if (failure instanceof api.ApiError && failure.status === 401 && get(app).token !== null) {
      dropSession("Session expirée, reconnectez-vous");
    } else {
      app.update((state) => ({ ...state, error: describe(failure) }));
    }
    return undefined;
  }
}

function patchMessage(
  state: AppState,
  messageId: Id,
  transform: (message: Message) => Message,
): AppState {
  const apply = (message: Message): Message =>
    message.id === messageId ? transform(message) : message;
  return {
    ...state,
    messages: state.messages.map(apply),
    pins: state.pins.map(apply),
    replyTo: state.replyTo === null ? null : apply(state.replyTo),
    search: {
      ...state.search,
      hits: state.search.hits.map((hit) => ({ ...hit, message: apply(hit.message) })),
    },
  };
}

function dropMessage(state: AppState, messageId: Id): AppState {
  const removed = state.search.hits.some((hit) => hit.message.id === messageId);
  return {
    ...state,
    messages: state.messages.filter((message) => message.id !== messageId),
    pins: state.pins.filter((message) => message.id !== messageId),
    replyTo: state.replyTo?.id === messageId ? null : state.replyTo,
    search: {
      ...state.search,
      total: removed ? Math.max(state.search.total - 1, 0) : state.search.total,
      hits: state.search.hits.filter((hit) => hit.message.id !== messageId),
    },
  };
}

function forgetRole(state: AppState, roleId: Id): AppState {
  const memberRoles: Record<Id, Id[]> = {};
  for (const [userId, held] of Object.entries(state.memberRoles)) {
    memberRoles[userId] = held.filter((id) => id !== roleId);
  }
  return { ...state, roles: state.roles.filter((role) => role.id !== roleId), memberRoles };
}

function findMessage(state: AppState, messageId: Id): Message | null {
  return (
    state.messages.find((message) => message.id === messageId) ??
    state.pins.find((message) => message.id === messageId) ??
    state.search.hits.find((hit) => hit.message.id === messageId)?.message ??
    null
  );
}

function withReaction(
  reactions: ReactionSummary[] | undefined,
  emoji: string,
  added: boolean,
  mine: boolean,
): ReactionSummary[] {
  const list = reactions ?? [];
  const existing = list.find((entry) => entry.emoji === emoji);
  if (added) {
    if (existing === undefined) {
      return [...list, { emoji, count: 1, me: mine }];
    }
    if (mine && existing.me) {
      return list;
    }
    return list.map((entry) =>
      entry.emoji === emoji ? { ...entry, count: entry.count + 1, me: entry.me || mine } : entry,
    );
  }
  if (existing === undefined || (mine && !existing.me)) {
    return list;
  }
  return list
    .map((entry) =>
      entry.emoji === emoji
        ? { ...entry, count: entry.count - 1, me: mine ? false : entry.me }
        : entry,
    )
    .filter((entry) => entry.count > 0);
}

function applyReaction(payload: Record<string, unknown>, added: boolean): void {
  const messageId = text(payload.message_id);
  const userId = text(payload.user_id);
  const emoji = text(payload.emoji);
  if (messageId === null || userId === null || emoji === null) {
    return;
  }
  app.update((state) =>
    patchMessage(state, messageId, (message) => ({
      ...message,
      reactions: withReaction(message.reactions, emoji, added, userId === state.user?.id),
    })),
  );
}

function applyPinsUpdate(payload: Record<string, unknown>): void {
  const messageId = text(payload.message_id);
  const channelId = text(payload.channel_id);
  if (messageId === null || channelId === null) {
    return;
  }
  const pinned = payload.pinned === true;
  app.update((state) => patchMessage(state, messageId, (message) => ({ ...message, pinned })));
  const { pinsOpen, activeChannelId } = get(app);
  if (pinsOpen && activeChannelId === channelId) {
    void run(() => loadPins(channelId));
  }
}

function upsertRelationship(
  list: Relationship[],
  user: User,
  kind: RelationshipKind | null,
): Relationship[] {
  const others = list.filter((entry) => entry.user.id !== user.id);
  if (kind === null) {
    return others;
  }
  const next = [...others, { user, kind }];
  return next.sort((left, right) => left.user.username.localeCompare(right.user.username));
}

function applyFriendUpdate(payload: Record<string, unknown>): void {
  const user = readUser(payload.user);
  const kind = text(payload.kind);
  if (user === null || (kind !== null && !RELATIONSHIP_KINDS.includes(kind))) {
    return;
  }
  const status = text(payload.status);
  app.update((state) => {
    const presences = { ...state.presences };
    if (status !== null && PRESENCE_VALUES.includes(status)) {
      presences[user.id] = status as PresenceStatus;
    }
    return {
      ...state,
      presences,
      relationships: upsertRelationship(
        state.relationships,
        user,
        kind as RelationshipKind | null,
      ),
    };
  });
}

function applyDmMessage(payload: Record<string, unknown>): void {
  const channel = readDmChannel(payload.channel);
  const message = readDmMessage(payload.message);
  if (channel === null || message === null) {
    return;
  }
  app.update((state) => {
    const viewing = state.mode === "home" && state.activeDmId === channel.id;
    const known = state.dmMessages.some((existing) => existing.id === message.id);
    const dmUnread = { ...state.dmUnread };
    if (!viewing && message.author_id !== state.user?.id) {
      dmUnread[channel.id] = (dmUnread[channel.id] ?? 0) + 1;
    }
    return {
      ...state,
      dms: [channel, ...state.dms.filter((existing) => existing.id !== channel.id)],
      dmMessages:
        state.activeDmId === channel.id && !known
          ? [...state.dmMessages, message]
          : state.dmMessages,
      dmUnread,
    };
  });
}

function refreshChannelPermissions(): void {
  const channelId = get(app).activeChannelId;
  if (channelId !== null) {
    void run(() => loadChannelPermissions(channelId));
  }
}

function upsertChannel(channel: Channel): void {
  app.update((state) => {
    if (state.activeGuildId !== channel.guild_id) {
      return state;
    }
    const others = state.channels.filter((existing) => existing.id !== channel.id);
    return { ...state, channels: sortChannels([...others, channel]) };
  });
}

function dropChannel(guildId: Id, channelId: Id): void {
  const wasActive = get(app).activeChannelId === channelId;
  app.update((state) => {
    if (state.activeGuildId !== guildId) {
      return state;
    }
    const channels = state.channels
      .filter((existing) => existing.id !== channelId)
      .map((existing) =>
        existing.parent_id === channelId ? { ...existing, parent_id: null } : existing,
      );
    const voiceChannelId = state.voiceChannelId === channelId ? null : state.voiceChannelId;
    if (state.activeChannelId !== channelId) {
      return { ...state, channels, voiceChannelId };
    }
    return { ...state, ...emptyChannelView(null), channels, voiceChannelId, pinsOpen: false };
  });
  const { activeGuildId, activeChannelId, channels } = get(app);
  const fallback = channels.find((channel) => channel.kind === "text");
  if (wasActive && activeGuildId === guildId && activeChannelId === null && fallback) {
    void run(() => openChannel(fallback.id));
  }
}

function replaceGuild(guild: Guild): void {
  app.update((state) => ({
    ...state,
    guilds: state.guilds.map((existing) => (existing.id === guild.id ? guild : existing)),
  }));
}

function forgetGuild(guildId: Id): void {
  const before = get(app);
  const known = before.guilds.some((guild) => guild.id === guildId);
  if (!known && before.activeGuildId !== guildId) {
    return;
  }
  if (voiceTarget?.guildId === guildId || before.voice.guildId === guildId) {
    resetVoice();
  }
  app.update((state) => {
    const voiceStates: Record<Id, VoicePresence> = {};
    for (const [userId, presence] of Object.entries(state.voiceStates)) {
      if (presence.guildId !== guildId) {
        voiceStates[userId] = presence;
      }
    }
    const next = {
      ...state,
      guilds: state.guilds.filter((guild) => guild.id !== guildId),
      voiceStates,
      voice: state.voice.guildId === guildId ? idleVoice() : state.voice,
    };
    return state.activeGuildId === guildId
      ? { ...next, ...emptyGuildView(), activeGuildId: null }
      : next;
  });
  const after = get(app);
  if (after.activeGuildId !== null || before.activeGuildId !== guildId) {
    return;
  }
  const fallback = after.guilds[0];
  if (fallback === undefined) {
    app.update((state) => ({ ...state, mode: "home" }));
  } else if (after.mode === "guild") {
    void run(() => openGuild(fallback.id));
  }
}

function applyMemberAdd(payload: Record<string, unknown>): void {
  const guildId = text(payload.guild_id);
  const user = readUser(payload.user);
  const status = text(payload.status);
  if (guildId === null || user === null) {
    return;
  }
  app.update((state) => {
    const presences =
      status !== null && PRESENCE_VALUES.includes(status)
        ? { ...state.presences, [user.id]: status as PresenceStatus }
        : state.presences;
    if (state.activeGuildId !== guildId) {
      return { ...state, presences };
    }
    const others = state.members.filter((member) => member.id !== user.id);
    return { ...state, presences, members: sortMembers([...others, user]) };
  });
}

function applyMemberRemove(payload: Record<string, unknown>): void {
  const guildId = text(payload.guild_id);
  const userId = text(payload.user_id);
  if (guildId === null || userId === null) {
    return;
  }
  app.update((state) => {
    if (state.activeGuildId !== guildId) {
      return state;
    }
    const memberRoles = { ...state.memberRoles };
    delete memberRoles[userId];
    return {
      ...state,
      members: state.members.filter((member) => member.id !== userId),
      memberRoles,
    };
  });
}

function applyMemberUpdate(payload: Record<string, unknown>): void {
  const guildId = text(payload.guild_id);
  const userId = text(payload.user_id);
  if (guildId === null || userId === null) {
    return;
  }
  const roleIds = entries(payload.role_ids).filter(api.isId);
  const { activeGuildId, user } = get(app);
  if (activeGuildId !== guildId) {
    return;
  }
  app.update((state) => ({
    ...state,
    memberRoles: { ...state.memberRoles, [userId]: roleIds },
  }));
  if (userId === user?.id) {
    refreshChannelPermissions();
  }
}

function applyRoleUpsert(payload: Record<string, unknown>): void {
  const role = readRole(payload);
  const { activeGuildId, user, memberRoles } = get(app);
  if (role === null || activeGuildId !== role.guild_id) {
    return;
  }
  app.update((state) => ({
    ...state,
    roles: sortRoles([...state.roles.filter((existing) => existing.id !== role.id), role]),
  }));
  const held = user === null ? [] : (memberRoles[user.id] ?? []);
  if (isEveryoneRole(role) || held.includes(role.id)) {
    refreshChannelPermissions();
  }
}

function applyRoleDelete(payload: Record<string, unknown>): void {
  const guildId = text(payload.guild_id);
  const roleId = text(payload.role_id);
  const { activeGuildId, user, memberRoles } = get(app);
  if (guildId === null || roleId === null || activeGuildId !== guildId) {
    return;
  }
  const held = user !== null && (memberRoles[user.id] ?? []).includes(roleId);
  app.update((state) => forgetRole(state, roleId));
  if (held) {
    refreshChannelPermissions();
  }
}

function applyOverwriteChange(payload: Record<string, unknown>): void {
  const channelId = text(payload.channel_id);
  if (channelId !== null && channelId === get(app).activeChannelId) {
    refreshChannelPermissions();
  }
}

function applyDispatch(event: string, data: unknown): void {
  if (typeof data !== "object" || data === null) {
    return;
  }
  const payload = data as Record<string, unknown>;
  const id = text(payload.id);
  const channelId = text(payload.channel_id);
  if (event === "READY") {
    applyReady(payload);
    restoreVoice();
    void run(loadSocial);
  } else if (event === "GUILD_UPDATE") {
    const guild = readGuild(payload);
    if (guild !== null) {
      replaceGuild(guild);
    }
  } else if (event === "GUILD_DELETE") {
    if (id !== null) {
      forgetGuild(id);
    }
  } else if (event === "GUILD_MEMBER_ADD") {
    applyMemberAdd(payload);
  } else if (event === "GUILD_MEMBER_REMOVE") {
    applyMemberRemove(payload);
  } else if (event === "GUILD_MEMBER_UPDATE") {
    applyMemberUpdate(payload);
  } else if (event === "GUILD_ROLE_CREATE" || event === "GUILD_ROLE_UPDATE") {
    applyRoleUpsert(payload);
  } else if (event === "GUILD_ROLE_DELETE") {
    applyRoleDelete(payload);
  } else if (event === "CHANNEL_UPDATE") {
    const channel = readChannel(payload);
    if (channel !== null) {
      upsertChannel(channel);
    }
  } else if (event === "CHANNEL_DELETE") {
    const guildId = text(payload.guild_id);
    if (id !== null && guildId !== null) {
      dropChannel(guildId, id);
    }
  } else if (event === "CHANNEL_OVERWRITE_UPDATE" || event === "CHANNEL_OVERWRITE_DELETE") {
    applyOverwriteChange(payload);
  } else if (event === "USER_UPDATE") {
    const user = readUser(payload);
    if (user !== null) {
      app.update((state) => replaceUser(state, user));
    }
  } else if (event === "RESUMED") {
    restoreVoice();
  } else if (event === "VOICE_STATE_UPDATE") {
    applyVoiceState(payload);
  } else if (event === "VOICE_SIGNAL") {
    applyVoiceSignal(payload);
  } else if (event === "VOICE_SPEAKING") {
    applyVoiceSpeaking(payload);
  } else if (event === "REACTION_ADD") {
    applyReaction(payload, true);
  } else if (event === "REACTION_REMOVE") {
    applyReaction(payload, false);
  } else if (event === "CHANNEL_PINS_UPDATE") {
    applyPinsUpdate(payload);
  } else if (event === "FRIEND_UPDATE") {
    applyFriendUpdate(payload);
  } else if (event === "DM_MESSAGE_CREATE") {
    applyDmMessage(payload);
  } else if (event === "CHANNEL_CREATE") {
    const channel = readChannel(payload);
    if (channel !== null) {
      upsertChannel(channel);
    }
  } else if (event === "GUILD_CREATE") {
    const guild = readGuild(payload.guild);
    if (guild === null) {
      return;
    }
    app.update((state) => {
      if (state.guilds.some((existing) => existing.id === guild.id)) {
        return state;
      }
      return { ...state, guilds: [...state.guilds, guild] };
    });
  } else if (event === "MESSAGE_CREATE") {
    const authorId = text(payload.author_id);
    if (id === null || channelId === null || authorId === null) {
      return;
    }
    const message: Message = {
      id,
      channel_id: channelId,
      author_id: authorId,
      content: text(payload.content) ?? "",
      edited: false,
      reply_to: text(payload.reply_to),
      pinned: false,
      reactions: [],
    };
    app.update((state) => {
      const known = state.messages.some((existing) => existing.id === id);
      if (state.activeChannelId !== channelId || known) {
        return state;
      }
      return { ...state, messages: [...state.messages, message] };
    });
  } else if (event === "MESSAGE_UPDATE") {
    const content = text(payload.content);
    if (id === null || content === null) {
      return;
    }
    app.update((state) =>
      patchMessage(state, id, (message) => ({ ...message, content, edited: true })),
    );
  } else if (event === "MESSAGE_DELETE") {
    if (id === null) {
      return;
    }
    app.update((state) => dropMessage(state, id));
  } else if (event === "PRESENCE_UPDATE") {
    const parsed = readPresence(payload);
    if (parsed === null) {
      return;
    }
    const [userId, status] = parsed;
    app.update((state) => ({
      ...state,
      presences: { ...state.presences, [userId]: status },
    }));
  }
}

function trackGateway(status: GatewayStatus): void {
  if (status !== "online" && voiceConnection !== null) {
    voiceStale = true;
  }
  app.update((state) => ({ ...state, gatewayStatus: status }));
}

function openGateway(token: string): void {
  gateway?.close();
  gateway = new GatewayConnection(api.gatewayUrl(), token, {
    onStatus: trackGateway,
    onDispatch: applyDispatch,
    onSessionReplaced: () => void run(reloadState),
    onFatal: (reason) => dropSession(reason),
  });
  gateway.connect();
}

async function reloadState(): Promise<void> {
  const guilds = await api.listGuilds();
  app.update((state) => ({ ...state, guilds }));
  const { activeGuildId, activeChannelId, activeDmId, mode } = get(app);
  if (activeGuildId !== null && guilds.some((guild) => guild.id === activeGuildId)) {
    await syncGuild(activeGuildId, activeChannelId);
  } else if (activeGuildId !== null) {
    forgetGuild(activeGuildId);
  } else if (mode === "guild" && guilds[0] !== undefined) {
    await openGuild(guilds[0].id);
  }
  if (activeDmId !== null) {
    const messages = await api.listDmMessages(activeDmId, null, HISTORY_PAGE);
    app.update((state) =>
      state.activeDmId === activeDmId ? { ...state, dmMessages: messages } : state,
    );
  }
}

async function loadSocial(): Promise<void> {
  const [relationships, dms] = await Promise.all([api.listRelationships(), api.listDms()]);
  app.update((state) => {
    const presences = { ...state.presences };
    for (const relation of relationships) {
      if (relation.status) {
        presences[relation.user.id] = relation.status;
      }
    }
    return { ...state, relationships, dms, presences };
  });
}

async function loadGuilds(): Promise<void> {
  const guilds = await api.listGuilds();
  const current = get(app).activeGuildId;
  const stillThere = guilds.some((guild) => guild.id === current);
  app.update((state) => ({ ...state, guilds }));
  const next = stillThere ? current : (guilds[0]?.id ?? null);
  if (next !== null && (!stillThere || get(app).channels.length === 0)) {
    await openGuild(next);
  } else if (next === null) {
    app.update((state) => ({ ...state, mode: "home" }));
  }
}

function indexMemberRoles(listed: api.MemberRoles[]): Record<Id, Id[]> {
  const indexed: Record<Id, Id[]> = {};
  for (const entry of listed) {
    indexed[entry.user_id] = entry.role_ids;
  }
  return indexed;
}

async function syncGuild(guildId: Id, preferredChannelId: Id | null): Promise<void> {
  const [channels, members, roles, memberRoles] = await Promise.all([
    api.listChannels(guildId),
    api.listMembers(guildId),
    api.listRoles(guildId),
    api.listMemberRoles(guildId),
  ]);
  if (get(app).activeGuildId !== guildId) {
    return;
  }
  const ordered = sortChannels(channels);
  app.update((state) => ({
    ...state,
    channels: ordered,
    members: sortMembers(members),
    roles: sortRoles(roles),
    memberRoles: indexMemberRoles(memberRoles),
    voiceChannelId: ordered.some((channel) => channel.id === state.voiceChannelId)
      ? state.voiceChannelId
      : null,
  }));
  const texts = ordered.filter((channel) => channel.kind === "text");
  const target = texts.find((channel) => channel.id === preferredChannelId) ?? texts[0];
  if (target !== undefined) {
    await openChannel(target.id);
  } else {
    app.update((state) => ({ ...state, ...emptyChannelView(null), pinsOpen: false }));
  }
}

async function openGuild(guildId: Id): Promise<void> {
  searchEpoch += 1;
  app.update((state) => ({
    ...state,
    ...emptyGuildView(),
    mode: "guild",
    activeGuildId: guildId,
  }));
  await syncGuild(guildId, null);
}

async function loadPins(channelId: Id): Promise<void> {
  const pins = await api.listPins(channelId);
  app.update((state) =>
    state.activeChannelId === channelId && state.pinsOpen ? { ...state, pins } : state,
  );
}

async function loadChannelPermissions(channelId: Id): Promise<void> {
  const access = await api.channelPermissions(channelId);
  app.update((state) =>
    state.activeChannelId === channelId
      ? { ...state, channelPermissions: access.permissions }
      : state,
  );
}

async function openChannel(channelId: Id): Promise<void> {
  app.update((state) => ({ ...state, ...emptyChannelView(channelId) }));
  const [messages, access] = await Promise.all([
    api.listMessages(channelId, null, HISTORY_PAGE),
    api.channelPermissions(channelId),
  ]);
  app.update((state) =>
    state.activeChannelId === channelId
      ? {
          ...state,
          messages,
          historyComplete: messages.length < HISTORY_PAGE,
          channelPermissions: access.permissions,
        }
      : state,
  );
  if (get(app).pinsOpen && get(app).activeChannelId === channelId) {
    await loadPins(channelId);
  }
}

async function loadOlder(channelId: Id): Promise<boolean> {
  const { messages, historyComplete, activeChannelId } = get(app);
  const oldest = messages[0];
  if (historyComplete || activeChannelId !== channelId || oldest === undefined) {
    return false;
  }
  const older = await api.listMessages(channelId, oldest.id, HISTORY_PAGE);
  app.update((state) => {
    if (state.activeChannelId !== channelId) {
      return state;
    }
    const known = new Set(state.messages.map((message) => message.id));
    const fresh = older.filter((message) => !known.has(message.id));
    return {
      ...state,
      messages: [...fresh, ...state.messages],
      historyComplete: older.length < HISTORY_PAGE,
    };
  });
  return older.length > 0;
}

async function startSession(token: string, user: User): Promise<void> {
  remember(TOKEN_KEY, token);
  app.update((state) => ({
    ...state,
    token,
    user,
    error: null,
    presences: { ...state.presences, [user.id]: "online" },
  }));
  openGateway(token);
  await Promise.all([loadGuilds(), loadSocial()]);
}

export function restoreSession(): Promise<void> {
  const storedUrl = recall(BASE_URL_KEY);
  const storedToken = recall(TOKEN_KEY);
  if (storedUrl !== null) {
    try {
      api.configure({ baseUrl: storedUrl });
      app.update((state) => ({ ...state, baseUrl: api.getBaseUrl() }));
    } catch {
      remember(BASE_URL_KEY, null);
    }
  }
  if (storedToken === null || get(app).user !== null) {
    return Promise.resolve();
  }
  api.configure({ token: storedToken });
  app.update((state) => ({ ...state, token: storedToken }));
  return run(async () => {
    const user = await api.me();
    await startSession(storedToken, user);
  }).then(() => undefined);
}

export async function signIn(
  mode: "login" | "register",
  baseUrl: string,
  username: string,
  password: string,
): Promise<boolean> {
  const outcome = await run(async () => {
    api.configure({ baseUrl });
    remember(BASE_URL_KEY, api.getBaseUrl());
    app.update((state) => ({ ...state, baseUrl: api.getBaseUrl() }));
    const name = username.trim();
    const session =
      mode === "register" ? await api.register(name, password) : await api.login(name, password);
    await startSession(session.token, session.user);
    return true;
  });
  return outcome === true;
}

export async function signOut(): Promise<void> {
  try {
    await api.logout();
  } catch {
    api.configure({ token: null });
  }
  dropSession(null);
}

export async function refreshGuilds(): Promise<void> {
  await run(loadGuilds);
}

export async function addGuild(name: string): Promise<boolean> {
  const outcome = await run(async () => {
    const guild = await api.createGuild(name);
    app.update((state) => {
      if (state.guilds.some((existing) => existing.id === guild.id)) {
        return state;
      }
      return { ...state, guilds: [...state.guilds, guild] };
    });
    await openGuild(guild.id);
    return true;
  });
  return outcome === true;
}

export async function acceptInvite(code: string): Promise<boolean> {
  const outcome = await run(async () => {
    const invite = await api.joinInvite(code);
    const guilds = await api.listGuilds();
    app.update((state) => ({ ...state, guilds }));
    await openGuild(invite.guild_id);
    return true;
  });
  return outcome === true;
}

export async function selectGuild(guildId: Id): Promise<void> {
  const { activeGuildId, mode, channels } = get(app);
  if (activeGuildId === guildId && channels.length > 0) {
    if (mode !== "guild") {
      app.update((state) => ({ ...state, mode: "guild" }));
    }
    return;
  }
  await run(() => openGuild(guildId));
}

export function showHome(): void {
  app.update((state) => {
    const dmUnread = { ...state.dmUnread };
    if (state.activeDmId !== null) {
      delete dmUnread[state.activeDmId];
    }
    return { ...state, mode: "home", profileCard: null, dmUnread };
  });
  void run(loadSocial);
}

export async function addChannel(
  name: string,
  kind: ChannelKind,
  parentId: Id | null = null,
): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    const channel = await api.createChannel(guildId, name, kind, parentId);
    upsertChannel(channel);
    if (channel.kind === "text") {
      await openChannel(channel.id);
    }
    return true;
  });
  return outcome === true;
}

export async function editChannel(channelId: Id, patch: ChannelPatch): Promise<boolean> {
  const outcome = await run(async () => {
    upsertChannel(await api.updateChannel(channelId, patch));
    return true;
  });
  return outcome === true;
}

export async function removeChannel(channelId: Id): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteChannel(channelId);
    dropChannel(guildId, channelId);
    return true;
  });
  return outcome === true;
}

export function channelSiblings(channels: Channel[], channel: Channel): Channel[] {
  const grouped =
    channel.kind === "category"
      ? channels.filter((entry) => entry.kind === "category")
      : channels.filter(
          (entry) => entry.kind !== "category" && entry.parent_id === channel.parent_id,
        );
  return sortChannels(grouped);
}

export async function moveChannel(channelId: Id, direction: -1 | 1): Promise<boolean> {
  const { activeGuildId: guildId, channels } = get(app);
  const channel = channels.find((entry) => entry.id === channelId);
  if (guildId === null || channel === undefined) {
    return false;
  }
  const siblings = channelSiblings(channels, channel);
  const from = siblings.findIndex((entry) => entry.id === channelId);
  const to = from + direction;
  if (from < 0 || to < 0 || to >= siblings.length) {
    return false;
  }
  const reordered = [...siblings];
  reordered[from] = siblings[to];
  reordered[to] = siblings[from];
  const placements = reordered
    .map((entry, position) => ({ id: entry.id, position, previous: entry.position }))
    .filter((entry) => entry.position !== entry.previous)
    .map(({ id, position }) => ({ id, position }));
  if (placements.length === 0) {
    return false;
  }
  const outcome = await run(async () => {
    const listed = await api.reorderChannels(guildId, placements);
    app.update((state) =>
      state.activeGuildId === guildId ? { ...state, channels: sortChannels(listed) } : state,
    );
    return true;
  });
  return outcome === true;
}

export async function makeInvite(options: InviteOptions = {}): Promise<string | null> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return null;
  }
  const invite = await run(() => api.createInvite(guildId, options));
  return invite?.code ?? null;
}

export async function fetchInvites(): Promise<InviteInfo[] | null> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return null;
  }
  const listed = await run(() => api.listInvites(guildId));
  return listed ?? null;
}

export async function revokeGuildInvite(code: string): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.revokeInvite(guildId, code);
    return true;
  });
  return outcome === true;
}

export async function saveGuild(patch: GuildPatch): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    replaceGuild(await api.updateGuild(guildId, patch));
    return true;
  });
  return outcome === true;
}

export async function transferOwnership(userId: Id): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    replaceGuild(await api.transferGuild(guildId, userId));
    return true;
  });
  return outcome === true;
}

export async function removeGuild(): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteGuild(guildId);
    forgetGuild(guildId);
    return true;
  });
  return outcome === true;
}

export async function leaveGuild(): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.leaveGuild(guildId);
    forgetGuild(guildId);
    return true;
  });
  return outcome === true;
}

export async function selectChannel(channelId: Id): Promise<void> {
  if (get(app).activeChannelId === channelId) {
    return;
  }
  await run(() => openChannel(channelId));
}

export function selectVoiceChannel(channelId: Id): void {
  app.update((state) => ({ ...state, voiceChannelId: channelId }));
}

export async function loadOlderMessages(): Promise<void> {
  const channelId = get(app).activeChannelId;
  if (channelId !== null) {
    await run(() => loadOlder(channelId));
  }
}

export async function jumpToMessage(channelId: Id, messageId: Id): Promise<void> {
  await run(async () => {
    if (get(app).activeChannelId !== channelId) {
      await openChannel(channelId);
    }
    let pages = 0;
    while (
      pages < JUMP_MAX_PAGES &&
      get(app).activeChannelId === channelId &&
      !get(app).messages.some((message) => message.id === messageId)
    ) {
      pages += 1;
      if (!(await loadOlder(channelId))) {
        break;
      }
    }
    app.update((state) => {
      const found =
        state.activeChannelId === channelId &&
        state.messages.some((message) => message.id === messageId);
      return { ...state, highlightedMessageId: found ? messageId : null };
    });
    setTimeout(() => {
      app.update((state) =>
        state.highlightedMessageId === messageId
          ? { ...state, highlightedMessageId: null }
          : state,
      );
    }, HIGHLIGHT_MS);
  });
}

export function setReplyTarget(message: Message | null): void {
  app.update((state) => ({ ...state, replyTo: message }));
}

export async function postMessage(content: string): Promise<boolean> {
  const { activeChannelId: channelId, replyTo } = get(app);
  const body = content.trim();
  if (channelId === null || body === "") {
    return false;
  }
  const replyId = replyTo !== null && replyTo.channel_id === channelId ? replyTo.id : null;
  const outcome = await run(async () => {
    const message = await api.sendMessage(channelId, body, replyId);
    app.update((state) => {
      const known = state.messages.some((existing) => existing.id === message.id);
      const replyTo = state.replyTo?.id === replyId ? null : state.replyTo;
      if (state.activeChannelId !== channelId || known) {
        return { ...state, replyTo };
      }
      return { ...state, replyTo, messages: [...state.messages, message] };
    });
    return true;
  });
  return outcome === true;
}

export async function reviseMessage(messageId: Id, content: string): Promise<boolean> {
  const target = findMessage(get(app), messageId);
  const body = content.trim();
  if (target === null || body === "") {
    return false;
  }
  const outcome = await run(async () => {
    await api.editMessage(target.channel_id, messageId, body);
    app.update((state) =>
      patchMessage(state, messageId, (message) => ({ ...message, content: body, edited: true })),
    );
    return true;
  });
  return outcome === true;
}

export async function removeMessage(messageId: Id): Promise<boolean> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteMessage(target.channel_id, messageId);
    app.update((state) => dropMessage(state, messageId));
    return true;
  });
  return outcome === true;
}

export async function toggleReaction(messageId: Id, emoji: string): Promise<void> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return;
  }
  const active = (target.reactions ?? []).some((entry) => entry.emoji === emoji && entry.me);
  await run(async () => {
    const reactions = active
      ? await api.removeReaction(target.channel_id, messageId, emoji)
      : await api.addReaction(target.channel_id, messageId, emoji);
    app.update((state) =>
      patchMessage(state, messageId, (message) => ({ ...message, reactions })),
    );
  });
}

export async function togglePin(messageId: Id): Promise<void> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return;
  }
  const pinned = target.pinned !== true;
  await run(async () => {
    await api.setPinned(target.channel_id, messageId, pinned);
    app.update((state) => patchMessage(state, messageId, (message) => ({ ...message, pinned })));
    const { pinsOpen, activeChannelId } = get(app);
    if (pinsOpen && activeChannelId === target.channel_id) {
      await loadPins(target.channel_id);
    }
  });
}

export async function openPins(): Promise<void> {
  const channelId = get(app).activeChannelId;
  if (channelId === null) {
    return;
  }
  app.update((state) => ({ ...state, pinsOpen: true, pins: [] }));
  await run(() => loadPins(channelId));
}

export function closePins(): void {
  app.update((state) => ({ ...state, pinsOpen: false, pins: [] }));
}

export async function runSearch(query: string, sort: SearchSort): Promise<void> {
  const guildId = get(app).activeGuildId;
  const trimmed = query.trim();
  if (guildId === null || trimmed === "") {
    return;
  }
  searchEpoch += 1;
  const epoch = searchEpoch;
  app.update((state) => ({
    ...state,
    search: { open: true, query: trimmed, sort, loading: true, total: 0, hits: [] },
  }));
  const results = await run(() =>
    api.searchMessages(guildId, { query: trimmed, sort, limit: SEARCH_PAGE, offset: 0 }),
  );
  if (epoch !== searchEpoch) {
    return;
  }
  app.update((state) => ({
    ...state,
    search: {
      ...state.search,
      loading: false,
      total: results?.total ?? 0,
      hits: results?.hits ?? [],
    },
  }));
}

export async function searchMore(): Promise<void> {
  const { activeGuildId: guildId, search } = get(app);
  if (guildId === null || !search.open || search.loading || search.hits.length >= search.total) {
    return;
  }
  const epoch = searchEpoch;
  app.update((state) => ({ ...state, search: { ...state.search, loading: true } }));
  const results = await run(() =>
    api.searchMessages(guildId, {
      query: search.query,
      sort: search.sort,
      limit: SEARCH_PAGE,
      offset: search.hits.length,
    }),
  );
  if (epoch !== searchEpoch) {
    return;
  }
  app.update((state) => {
    const known = new Set(state.search.hits.map((hit) => hit.message.id));
    const fresh = (results?.hits ?? []).filter((hit) => !known.has(hit.message.id));
    return {
      ...state,
      search: {
        ...state.search,
        loading: false,
        total: results?.total ?? state.search.total,
        hits: [...state.search.hits, ...fresh],
      },
    };
  });
}

export function closeSearch(): void {
  searchEpoch += 1;
  app.update((state) => ({ ...state, search: closedSearch() }));
}

export async function sendFriendRequest(username: string): Promise<Relationship | null> {
  const name = username.trim();
  if (name === "") {
    return null;
  }
  const relation = await run(() => api.requestFriendByName(name));
  if (relation === undefined) {
    return null;
  }
  app.update((state) => ({
    ...state,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
  return relation;
}

export async function befriend(userId: Id): Promise<boolean> {
  const relation = await run(() => api.requestFriendById(userId));
  if (relation === undefined) {
    return false;
  }
  app.update((state) => ({
    ...state,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
  return true;
}

export async function acceptFriendRequest(userId: Id): Promise<void> {
  const relation = await run(() => api.acceptFriend(userId));
  if (relation === undefined) {
    return;
  }
  app.update((state) => ({
    ...state,
    presences: relation.status
      ? { ...state.presences, [relation.user.id]: relation.status }
      : state.presences,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
}

export async function removeFriend(userId: Id): Promise<void> {
  await run(async () => {
    await api.removeRelationship(userId);
    app.update((state) => ({
      ...state,
      relationships: state.relationships.filter((entry) => entry.user.id !== userId),
    }));
  });
}

export async function blockFriend(userId: Id): Promise<void> {
  const relation = await run(() => api.blockUser(userId));
  if (relation === undefined) {
    return;
  }
  app.update((state) => ({
    ...state,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
}

async function openDm(channel: DmChannel): Promise<void> {
  app.update((state) => {
    const dmUnread = { ...state.dmUnread };
    delete dmUnread[channel.id];
    const known = state.dms.some((existing) => existing.id === channel.id);
    return {
      ...state,
      mode: "home",
      profileCard: null,
      dms: known ? state.dms : [channel, ...state.dms],
      activeDmId: channel.id,
      dmMessages: [],
      dmUnread,
    };
  });
  const messages = await api.listDmMessages(channel.id, null, HISTORY_PAGE);
  app.update((state) =>
    state.activeDmId === channel.id ? { ...state, dmMessages: messages } : state,
  );
}

export async function openDirectMessage(userId: Id): Promise<boolean> {
  const outcome = await run(async () => {
    const channel = await api.openDm([userId]);
    await openDm(channel);
    return true;
  });
  return outcome === true;
}

export async function createGroupDm(userIds: Id[], name: string): Promise<boolean> {
  if (userIds.length < 2) {
    return false;
  }
  const outcome = await run(async () => {
    const channel = await api.openDm(userIds, name.trim() === "" ? null : name.trim());
    await openDm(channel);
    return true;
  });
  return outcome === true;
}

export async function selectDm(dmId: Id): Promise<void> {
  const channel = get(app).dms.find((entry) => entry.id === dmId);
  if (channel === undefined) {
    return;
  }
  await run(() => openDm(channel));
}

export function showFriends(): void {
  app.update((state) => ({ ...state, mode: "home", activeDmId: null, dmMessages: [] }));
}

export async function postDirectMessage(content: string): Promise<boolean> {
  const dmId = get(app).activeDmId;
  const body = content.trim();
  if (dmId === null || body === "") {
    return false;
  }
  const outcome = await run(async () => {
    const message = await api.sendDmMessage(dmId, body);
    app.update((state) => {
      const known = state.dmMessages.some((existing) => existing.id === message.id);
      if (state.activeDmId !== dmId || known) {
        return state;
      }
      return { ...state, dmMessages: [...state.dmMessages, message] };
    });
    return true;
  });
  return outcome === true;
}

export async function saveRole(roleId: Id | null, spec: RoleSpec): Promise<Role | null> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return null;
  }
  const saved = await run(() =>
    roleId === null ? api.createRole(guildId, spec) : api.updateRole(guildId, roleId, spec),
  );
  if (saved === undefined) {
    return null;
  }
  app.update((state) => {
    if (state.activeGuildId !== guildId) {
      return state;
    }
    const others = state.roles.filter((role) => role.id !== saved.id);
    return { ...state, roles: sortRoles([...others, saved]) };
  });
  if (isEveryoneRole(saved)) {
    refreshChannelPermissions();
  }
  return saved;
}

export async function removeRole(roleId: Id): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteRole(guildId, roleId);
    app.update((state) => forgetRole(state, roleId));
    return true;
  });
  return outcome === true;
}

export async function setMemberRole(userId: Id, roleId: Id, assigned: boolean): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.setMemberRole(guildId, userId, roleId, assigned);
    app.update((state) => {
      const held = (state.memberRoles[userId] ?? []).filter((id) => id !== roleId);
      return {
        ...state,
        memberRoles: { ...state.memberRoles, [userId]: assigned ? [...held, roleId] : held },
      };
    });
    return true;
  });
  return outcome === true;
}

function replaceUser(state: AppState, user: User): AppState {
  const swap = (existing: User): User => (existing.id === user.id ? user : existing);
  return {
    ...state,
    user: state.user?.id === user.id ? user : state.user,
    members: state.members.map(swap),
    relationships: state.relationships.map((entry) => ({ ...entry, user: swap(entry.user) })),
    dms: state.dms.map((channel) => ({ ...channel, recipients: channel.recipients.map(swap) })),
  };
}

export async function saveProfile(patch: ProfilePatch): Promise<boolean> {
  const updated = await run(() => api.updateProfile(patch));
  if (updated === undefined) {
    return false;
  }
  app.update((state) => replaceUser(state, updated));
  return true;
}

export function openProfile(userId: Id, x: number, y: number): void {
  app.update((state) => ({ ...state, profileCard: { userId, x, y } }));
  void api
    .getUser(userId)
    .then((user) => app.update((state) => replaceUser(state, user)))
    .catch(() => undefined);
}

export function closeProfile(): void {
  app.update((state) => (state.profileCard === null ? state : { ...state, profileCard: null }));
}

export function setUserVolume(userId: Id, percent: number): void {
  const bounded = clampPercent(percent);
  app.update((state) => {
    const userVolumes = { ...state.userVolumes };
    if (bounded === 100) {
      delete userVolumes[userId];
    } else {
      userVolumes[userId] = bounded;
    }
    remember(VOLUMES_KEY, JSON.stringify(userVolumes));
    return { ...state, userVolumes };
  });
  if (voiceConnection !== null) {
    setPeerVolume(voiceConnection, userId, bounded / 100);
  }
}

export function setScreenSharing(sharing: boolean): void {
  if (get(app).screenSharing === sharing) {
    return;
  }
  app.update((state) => ({ ...state, screenSharing: sharing }));
  syncVoiceFlags();
}

export async function connectVoice(): Promise<boolean> {
  const { activeGuildId, voiceChannelId } = get(app);
  if (activeGuildId === null || voiceChannelId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await enterVoice(activeGuildId, voiceChannelId, { muted: false, deafened: false });
    return get(app).voice.connected;
  });
  return outcome === true;
}

export function disconnectVoice(): void {
  const joined = voiceTarget !== null;
  const userId = get(app).user?.id;
  resetVoice();
  app.update((state) => {
    const speaking = { ...state.speaking };
    if (userId !== undefined) {
      delete speaking[userId];
    }
    return { ...state, speaking, voice: idleVoice() };
  });
  if (joined) {
    void api.leaveVoice().catch(() => undefined);
  }
}

export function toggleMute(): void {
  const { voice } = get(app);
  if (!voice.connected || !voice.microphone || voiceConnection === null) {
    return;
  }
  const muted = !voice.muted;
  setMicrophoneEnabled(voiceConnection, !muted && !voice.deafened);
  app.update((state) => ({ ...state, voice: { ...state.voice, muted } }));
  syncVoiceFlags();
  if (muted) {
    reportOwnSpeech(false);
  }
}

export function toggleDeafen(): void {
  const { voice } = get(app);
  if (!voice.connected || voiceConnection === null) {
    return;
  }
  const deafened = !voice.deafened;
  setPlaybackEnabled(voiceConnection, !deafened);
  setMicrophoneEnabled(voiceConnection, !deafened && !voice.muted);
  app.update((state) => ({ ...state, voice: { ...state.voice, deafened } }));
  syncVoiceFlags();
  if (deafened) {
    reportOwnSpeech(false);
  }
}
