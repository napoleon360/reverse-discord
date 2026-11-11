import { get, writable } from "svelte/store";
import * as api from "./api";
import type { Channel, ChannelKind, Guild, Id, Message, User } from "./api";
import { GatewayConnection } from "./gateway";
import type { GatewayStatus } from "./gateway";
import {
  handleVoiceSignal,
  hasMicrophone,
  joinVoice,
  leaveVoice,
  removeVoicePeer,
  setMicrophoneEnabled,
  setPlaybackEnabled,
  voicePeerIds,
} from "./webrtc";
import type { PeerStatus, VoiceConnection, VoiceSignal } from "./webrtc";

export type PresenceStatus = "online" | "idle" | "dnd" | "offline";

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
};

type VoiceFlags = { muted: boolean; deafened: boolean };

export type AppState = {
  baseUrl: string;
  token: string | null;
  user: User | null;
  guilds: Guild[];
  activeGuildId: Id | null;
  channels: Channel[];
  activeChannelId: Id | null;
  voiceChannelId: Id | null;
  messages: Message[];
  members: User[];
  presences: Record<Id, PresenceStatus>;
  voiceStates: Record<Id, VoicePresence>;
  voice: VoiceState;
  gatewayStatus: GatewayStatus;
  error: string | null;
};

const BASE_URL_KEY = "rcord.baseUrl";
const TOKEN_KEY = "rcord.token";
const PRESENCE_VALUES: readonly string[] = ["online", "idle", "dnd", "offline"];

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

function initialState(): AppState {
  return {
    baseUrl: api.DEFAULT_BASE_URL,
    token: null,
    user: null,
    guilds: [],
    activeGuildId: null,
    channels: [],
    activeChannelId: null,
    voiceChannelId: null,
    messages: [],
    members: [],
    presences: {},
    voiceStates: {},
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

function closeVoice(): void {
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
  const { voice } = get(app);
  if (voice.connected && voice.guildId !== null && voice.channelId !== null) {
    gateway?.sendVoiceState(voice.guildId, voice.channelId, voice.muted, voice.deafened);
  }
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
  app.update((state) => ({ ...state, presences, voiceStates }));
}

function applyVoiceState(payload: Record<string, unknown>): void {
  const parsed = readVoiceState(payload);
  if (parsed === null) {
    return;
  }
  const { userId, presence } = parsed;
  app.update((state) => {
    const voiceStates = { ...state.voiceStates };
    if (presence === null) {
      delete voiceStates[userId];
    } else {
      voiceStates[userId] = presence;
    }
    return { ...state, voiceStates };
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

function restoreVoice(): void {
  const { guildId, channelId, muted, deafened } = get(app).voice;
  if (!voiceStale || guildId === null || channelId === null) {
    return;
  }
  voiceStale = false;
  void run(() => enterVoice(guildId, channelId, { muted, deafened }));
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
  const queued = pendingSignals ?? [];
  pendingSignals = null;
  for (const [userId, signal] of queued) {
    void handleVoiceSignal(connection, userId, signal);
  }
  const { voiceStates } = get(app);
  for (const userId of voicePeerIds(connection)) {
    if (voiceStates[userId]?.channelId !== server.channel_id) {
      removeVoicePeer(connection, userId);
    }
  }
  if (muted || flags.deafened) {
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
  } else if (event === "RESUMED") {
    restoreVoice();
  } else if (event === "VOICE_STATE_UPDATE") {
    applyVoiceState(payload);
  } else if (event === "VOICE_SIGNAL") {
    applyVoiceSignal(payload);
  } else if (event === "CHANNEL_CREATE") {
    const channel = readChannel(payload);
    if (channel === null) {
      return;
    }
    app.update((state) => {
      const known = state.channels.some((existing) => existing.id === channel.id);
      if (state.activeGuildId !== channel.guild_id || known) {
        return state;
      }
      return { ...state, channels: [...state.channels, channel] };
    });
  } else if (event === "GUILD_CREATE") {
    const guild = record(payload.guild);
    const guildId = text(guild?.id);
    const name = text(guild?.name);
    const ownerId = text(guild?.owner_id);
    if (guildId === null || name === null || ownerId === null) {
      return;
    }
    app.update((state) => {
      if (state.guilds.some((existing) => existing.id === guildId)) {
        return state;
      }
      return { ...state, guilds: [...state.guilds, { id: guildId, name, owner_id: ownerId }] };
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
    app.update((state) => ({
      ...state,
      messages: state.messages.map((existing) =>
        existing.id === id ? { ...existing, content, edited: true } : existing,
      ),
    }));
  } else if (event === "MESSAGE_DELETE") {
    if (id === null) {
      return;
    }
    app.update((state) => ({
      ...state,
      messages: state.messages.filter((existing) => existing.id !== id),
    }));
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
    onFatal: (reason) => dropSession(reason),
  });
  gateway.connect();
}

async function loadGuilds(): Promise<void> {
  const guilds = await api.listGuilds();
  const current = get(app).activeGuildId;
  const stillThere = guilds.some((guild) => guild.id === current);
  app.update((state) => ({ ...state, guilds }));
  const next = stillThere ? current : (guilds[0]?.id ?? null);
  if (next !== null && (!stillThere || get(app).channels.length === 0)) {
    await openGuild(next);
  }
}

async function openGuild(guildId: Id): Promise<void> {
  app.update((state) => ({
    ...state,
    activeGuildId: guildId,
    channels: [],
    members: [],
    activeChannelId: null,
    voiceChannelId: null,
    messages: [],
  }));
  const [channels, members] = await Promise.all([
    api.listChannels(guildId),
    api.listMembers(guildId),
  ]);
  if (get(app).activeGuildId !== guildId) {
    return;
  }
  app.update((state) => ({ ...state, channels, members }));
  const firstText = channels.find((channel) => channel.kind === "text");
  if (firstText) {
    await openChannel(firstText.id);
  }
}

async function openChannel(channelId: Id): Promise<void> {
  app.update((state) => ({ ...state, activeChannelId: channelId, messages: [] }));
  const messages = await api.listMessages(channelId);
  app.update((state) => (state.activeChannelId === channelId ? { ...state, messages } : state));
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
  await loadGuilds();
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
  if (get(app).activeGuildId === guildId) {
    return;
  }
  await run(() => openGuild(guildId));
}

export async function addChannel(name: string, kind: ChannelKind): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    const channel = await api.createChannel(guildId, name, kind);
    app.update((state) => {
      const known = state.channels.some((existing) => existing.id === channel.id);
      if (state.activeGuildId !== guildId || known) {
        return state;
      }
      return { ...state, channels: [...state.channels, channel] };
    });
    if (channel.kind === "text") {
      await openChannel(channel.id);
    }
    return true;
  });
  return outcome === true;
}

export async function makeInvite(): Promise<string | null> {
  const guildId = get(app).activeGuildId;
  if (guildId === null) {
    return null;
  }
  const invite = await run(() => api.createInvite(guildId));
  return invite?.code ?? null;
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

export async function postMessage(content: string): Promise<boolean> {
  const channelId = get(app).activeChannelId;
  const body = content.trim();
  if (channelId === null || body === "") {
    return false;
  }
  const outcome = await run(async () => {
    const message = await api.sendMessage(channelId, body);
    app.update((state) => {
      const known = state.messages.some((existing) => existing.id === message.id);
      if (state.activeChannelId !== channelId || known) {
        return state;
      }
      return { ...state, messages: [...state.messages, message] };
    });
    return true;
  });
  return outcome === true;
}

export async function reviseMessage(messageId: Id, content: string): Promise<boolean> {
  const channelId = get(app).activeChannelId;
  const body = content.trim();
  if (channelId === null || body === "") {
    return false;
  }
  const outcome = await run(async () => {
    await api.editMessage(channelId, messageId, body);
    app.update((state) => ({
      ...state,
      messages: state.messages.map((existing) =>
        existing.id === messageId ? { ...existing, content: body, edited: true } : existing,
      ),
    }));
    return true;
  });
  return outcome === true;
}

export async function removeMessage(messageId: Id): Promise<boolean> {
  const channelId = get(app).activeChannelId;
  if (channelId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteMessage(channelId, messageId);
    app.update((state) => ({
      ...state,
      messages: state.messages.filter((existing) => existing.id !== messageId),
    }));
    return true;
  });
  return outcome === true;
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
  resetVoice();
  app.update((state) => ({ ...state, voice: idleVoice() }));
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
}
