import { get, writable } from "svelte/store";
import { NO_RICH, readRich } from "./richPresence";
export { hearsSpeech } from "./speakingRing";
import { lastEditable } from "./editable";
import {
  dropEphemeral,
  dropEphemeralConversation,
  dropEphemeralScope,
  emptyEphemerals,
  keepEphemeral,
  keptEphemerals,
  patchEphemeral,
  shownEphemerals,
  weaveEphemerals,
  withoutEphemerals,
} from "./ephemerals";
import type { EphemeralBook } from "./ephemerals";
import type { CustomStatus, RichPresence, UserActivity } from "./richPresence";
import * as api from "./api";
import type {
  Account,
  AdminGuild,
  AdminOverview,
  AdminUser,
  AdminUserPatch,
  Attachment,
  AuditActionType,
  AuditLogEntry,
  BackupReport,
  Channel,
  ChannelKind,
  ChannelOverwrite,
  ChannelPatch,
  CustomEmoji,
  DmChannel,
  DmMessage,
  Embed,
  Guild,
  GuildBan,
  GuildMemberProfile,
  GuildPatch,
  GuildProfilePatch,
  Id,
  InstanceInfo,
  InstanceInvite,
  InstancePrivacy,
  InstanceSettings,
  InstanceSettingsPatch,
  InviteInfo,
  Message,
  BookmarkKey,
  DmSearchHit,
  Poll,
  PollDraft,
  PollTarget,
  NotificationLevel,
  NotificationScope,
  NotificationSetting,
  OverwriteTarget,
  ProfilePatch,
  PurgeReport,
  ReactionSummary,
  ReadState,
  Relationship,
  RelationshipKind,
  Report,
  ReportStatus,
  Role,
  ThemeName,
  RoleSpec,
  SearchFilters,
  SearchHit,
  SearchSort,
  SessionInfo,
  ThreadInfo,
  TotpEnabled,
  TotpSetup,
  UploadTarget,
  User,
  VoiceNote,
  UserSettings,
  UserSettingsPatch,
} from "./api";
import { appearance, isFontScale, setAppearance } from "./appearance";
import { adoptAvatarMotion, motion, setAvatarMotion } from "./avatarMotion";
import { imageRefusal } from "./imageRefusal";
import { friendRequestFailure } from "./friendErrors";
import type { ImageSlot } from "./imageRefusal";
import type { AvatarMotion } from "./avatarMotion";
import {
  AUDIO_PREFS_KEY,
  gainOf,
  inputMode,
  occupancyStart,
  patchAudioPrefs,
  readAudioPrefs,
  sameProcessing,
} from "./audioPrefs";
import type { AudioPrefs, AudioPrefsPatch, InputMode } from "./audioPrefs";
import { EMBEDS_KEY, EMBEDS_OFF, EMBEDS_ON, embedsWanted } from "./embedPrefs";
import { compactCode, compareIds, displayName, formatBytes, latestId } from "./format";
import { GatewayConnection } from "./gateway";
import type { GatewayStatus } from "./gateway";
import { lockedChannelIds } from "./channelAccess";
import { PENDING_INVITE_KEY, inviteCodeFrom, invitePathCode, isInviteCode } from "./invites";
import { messagePathTarget } from "./messageLinks";
import {
  placeOfPath,
  placeOfState,
  placePath,
  placeStorageKey,
  preferredGuild,
  readStoredPlace,
  shouldWritePath,
} from "./place";
import type { Place } from "./place";
import { onboardingPanel, relayDispatch } from "./panels";
import { INBOX_SEEN_KEY, inboxCount, stripSilentPrefix } from "./signature";
import { reminderDecision } from "./notifyRule";
import { holdSlowmode } from "./slowmode";
import { customToken, findCustom, usableEmojis } from "./emoji";
import { plainExcerpt, readableText, tokenizeEmojis, tokenizeMentions } from "./markdown";
import type {
  MarkdownContext,
  MentionDirectory,
  MentionLabel,
  TokenLabels,
} from "./markdown";
import {
  deliverAlert,
  loadPreferences,
  notificationPermission,
  requestNotificationPermission,
  savePreferences,
  showSystemNotification,
  windowIsActive,
} from "./notify";
import type { NotificationPermissionState } from "./notify";
import {
  loadOutbox,
  newOutboxKey,
  outboxFull,
  outboxStorageKey,
  saveOutbox,
} from "./outbox";
import type { OutboxItem, OutboxTarget } from "./outbox";
import {
  DEFAULT_SETTINGS,
  DEFAULT_UI,
  MUTE_CHOICES,
  applyPatch,
  findSetting,
  inheritedLevel,
  isMuted,
  isPresenceChoice,
  mergePatches,
  muteEnd,
  nextMuteExpiry,
  readSettings,
  notificationDecision,
  sameSettings,
} from "./preferences";
import type { Inherited, NotifyContext, NotifyDecision } from "./preferences";
import { installPushToTalk } from "./pushToTalk";
import { askSudo } from "./sudoGate";
import type { PushToTalk } from "./pushToTalk";
import {
  ADMINISTRATOR,
  ALL_PERMISSIONS,
  BAN_MEMBERS,
  DEAFEN_MEMBERS,
  KICK_MEMBERS,
  MANAGE_CHANNELS,
  MANAGE_GUILD,
  MANAGE_MESSAGES,
  MANAGE_NICKNAMES,
  MENTION_EVERYONE,
  MODERATE_MEMBERS,
  MODERATION_PERMISSIONS,
  MOVE_MEMBERS,
  MUTE_MEMBERS,
  STREAM,
  grants,
  grantsAny,
  roleColor,
} from "./permissions";
import type {
  AudioDevices,
  LayerStats,
  MicrophoneTest,
  NetworkQuality,
  PeerStatus,
  ShareProfile,
  SpeakingMonitor,
  TransportReport,
  VideoStats,
  VoiceConnection,
  VoiceMode,
  VoiceActivation,
  VoiceSignal,
  VoiceTransport,
} from "./webrtc";
import type { RelaySession } from "./relay/session";
import type { NativeShare, NativeShareStats } from "./desktopCapture";
import { SHARE_PROFILES, assembleShareProfile, pickerDefaults } from "./shareProfile";
import type { ShareChoice } from "./shareProfile";
import type { SourceRef } from "./screenPicker";
import { holdDecision, STREAM_HOLD_MS } from "./streamHold";
import { evictedForWatch } from "./stageGrid";
import { VOLUME_SYNC_DELAY_MS, changedVolumeUsers, readUserVolumes, sameVolumes, volumesAtReady } from "./volumeSync";
import { setStreamerSignal, streamer, streamerQuiet } from "./streamerMode";
import { display } from "./displayPrefs";
import { NO_WHISPER, toggledTarget, whisperAfter } from "./whisper";
import type { Whisper } from "./whisper";
import {
  installAudioUnlock,
  playSound as playEffect,
  previewSound,
  setCalmSounds,
  startLoop,
  stopLoop,
} from "./audio/soundEngine";
import {
  LEGACY_GAMES_MUTED_KEY,
  SOUND_PREFS_KEY,
  patchSoundPrefs,
  previewGain,
  readSoundPrefs,
  situationGain,
  soundGain,
  soundQuiet,
} from "./audio/soundPrefs";
import type { SoundPrefs, SoundPrefsPatch, SoundSituation } from "./audio/soundPrefs";
import type { SoundId } from "./audio/soundManifest";

export type PresenceStatus = "online" | "idle" | "dnd" | "offline";

export type AppMode = "guild" | "home" | "discover";

export type VoiceState = {
  connected: boolean;
  muted: boolean;
  deafened: boolean;
  serverMuted: boolean;
  serverDeafened: boolean;
  suppressed?: boolean;
  mode: VoiceMode | null;
  link: PeerStatus | null;
  quality: NetworkQuality | null;
  endpoint: string | null;
  guildId: Id | null;
  channelId: Id | null;
  ssrc: number | null;
  microphone: boolean;
  peers: Record<Id, PeerStatus>;
  canStream: boolean;
  pttHeld: boolean;
  transport: VoiceTransport;
  relayPeers: Id[];
  videoReady: boolean;
  sending: boolean;
};

export type SoundBadge = { name: string; emoji: string | null; until: number };

export type SoundboardState = {
  sounds: Record<Id, api.GuildSound[]>;
  loading: Record<Id, boolean>;
  badges: Record<Id, SoundBadge>;
};

export type EditRequest = { messageId: Id; nonce: number };

export type PaletteChannel = Pick<Channel, "id" | "guild_id" | "name" | "kind">;

export type VoicePresence = {
  guildId: Id | null;
  channelId: Id;
  muted: boolean;
  deafened: boolean;
  serverMuted: boolean;
  serverDeafened: boolean;
  suppressed?: boolean;
  streaming: boolean;
  video: boolean;
  since: number | null;
  priority?: boolean;
  allowReplay?: boolean;
  bot?: boolean;
};

export type WatchedStream = {
  userId: Id;
  source: api.VideoSource;
  quality: api.StreamQuality;
  stream: MediaStream | null;
  held: boolean;
};

export type LocalVideo = { screen: MediaStream | null; camera: MediaStream | null };

export type CallEndReason = "left" | "unanswered" | "declined" | "blocked";

export type CallMember = {
  userId: Id;
  muted: boolean;
  deafened: boolean;
  streaming: boolean;
  video: boolean;
};

export type DmCallState = { dmId: Id; callerId: Id; ringing: Id[]; participants: CallMember[] };

export type CallNotice = { dmId: Id; reason: CallEndReason };

export type VoiceModerationRights = { mute: boolean; deafen: boolean; move: boolean };

export type LocalSet = "ignored" | "soundboardMuted" | "videoBlocked";

export type LocalSets = Record<LocalSet, Id[]>;

type RelayModule = typeof import("./relay/session");

type RtcModule = typeof import("./webrtc");

export type SearchState = {
  open: boolean;
  query: string;
  sort: SearchSort;
  loading: boolean;
  total: number;
  hits: SearchHit[];
  filters?: SearchFilters;
  label?: string;
};

export type DmSearchState = {
  open: boolean;
  query: string;
  sort: SearchSort;
  loading: boolean;
  total: number;
  hits: DmSearchHit[];
  dmId: Id | null;
};

export type HomeView = "friends" | "saved";

export type ProfileCard = { userId: Id; x: number; y: number; intent?: "timeout" };

export type InviteOptions = { maxUses?: number; ttlSecs?: number };

export type InviteLanding = { code: string; stage: "card" | "login" | "joining"; error: string | null };

export type InviteOutcome =
  | { ok: true; guildId: Id }
  | { ok: false; invalid: boolean; error: string };

export type ReadMark = {
  guildId: Id | null;
  lastReadId: Id | null;
  lastMessageId: Id | null;
  mentionCount: number;
  unreadCount: number;
};

export type GuildBadge = { unread: boolean; mentions: number };

export type NotificationSettings = {
  permission: NotificationPermissionState;
  desktop: boolean;
  sound: boolean;
};

export type OverwriteEditor = {
  channelId: Id;
  loading: boolean;
  overwrites: ChannelOverwrite[];
};

export type UploadOutcome = { attachment: Attachment | null; error: string | null };

export type UploadTask = { done: Promise<UploadOutcome>; abort: () => void };

export type Reactors = { count: number; names: string[] };

export type ConversationKind = "channel" | "dm";

export type MemberModerationRights = {
  kick: boolean;
  ban: boolean;
  timeout: boolean;
  untimeout: boolean;
};

export type ReportTarget =
  | { kind: "user"; guildId: Id; userId: Id }
  | { kind: "message"; guildId: Id; channelId: Id; messageId: Id; authorId: Id };

export type BanList = { guildId: Id; loading: boolean; error: string | null; bans: GuildBan[] };

export type AuditView = {
  guildId: Id;
  actionType: AuditActionType | null;
  actorId: Id | null;
  entries: AuditLogEntry[];
  users: Record<Id, User>;
  actors: Id[];
  loading: boolean;
  complete: boolean;
  error: string | null;
};

export type ReportQueue = {
  guildId: Id;
  status: ReportStatus | null;
  loading: boolean;
  error: string | null;
  reports: Report[];
};

export type Attempt<T> = { ok: true; value: T } | { ok: false; error: string };

type VoiceFlags = { muted: boolean; deafened: boolean; restoring?: boolean };

export type RolePreviewState = {
  guildId: Id;
  roleId: Id;
  roleName: string;
  permissions: number;
  channels: Record<Id, number>;
};

type Attention = { kind: ConversationKind; id: Id };

type GuildView = Pick<
  AppState,
  | "channels"
  | "lockedChannels"
  | "members"
  | "roles"
  | "memberRoles"
  | "memberProfiles"
  | "activeChannelId"
  | "voiceChannelId"
  | "messages"
  | "historyComplete"
  | "newerAvailable"
  | "highlightedMessageId"
  | "unreadMarkerId"
  | "manualUnreadId"
  | "channelPermissions"
  | "replyTo"
  | "pinsOpen"
  | "pins"
  | "search"
  | "overwriteEditor"
  | "timeouts"
  | "bans"
  | "audit"
  | "reports"
  | "reportTarget"
>;

type ChannelView = Pick<
  AppState,
  | "activeChannelId"
  | "messages"
  | "historyComplete"
  | "newerAvailable"
  | "highlightedMessageId"
  | "unreadMarkerId"
  | "manualUnreadId"
  | "channelPermissions"
  | "replyTo"
  | "pins"
>;

type DmConversation = Pick<
  AppState,
  | "activeDmId"
  | "dmMessages"
  | "dmHistoryComplete"
  | "dmNewerAvailable"
  | "dmHighlightedMessageId"
  | "dmUnreadMarkerId"
  | "dmManualUnreadId"
  | "dmReplyTo"
  | "dmPinsOpen"
  | "dmPins"
>;

export type AppState = {
  baseUrl: string;
  token: string | null;
  user: User | null;
  mode: AppMode;
  guilds: Guild[];
  activeGuildId: Id | null;
  channels: Channel[];
  lockedChannels: Id[];
  hiddenMutedGuilds: Id[];
  screeningPending: Id[];
  rolePreview: RolePreviewState | null;
  activeChannelId: Id | null;
  voiceChannelId: Id | null;
  messages: Message[];
  historyComplete: boolean;
  newerAvailable: boolean;
  highlightedMessageId: Id | null;
  unreadMarkerId: Id | null;
  manualUnreadId: Id | null;
  replyPing: boolean;
  members: User[];
  roles: Role[];
  memberRoles: Record<Id, Id[]>;
  memberProfiles: Record<Id, GuildMemberProfile>;
  emojis: Record<Id, CustomEmoji[]>;
  channelPermissions: number;
  replyTo: Message | null;
  pinsOpen: boolean;
  pins: Message[];
  search: SearchState;
  overwriteEditor: OverwriteEditor | null;
  timeouts: Record<Id, number>;
  bans: BanList | null;
  audit: AuditView | null;
  reports: ReportQueue | null;
  reportTarget: ReportTarget | null;
  directory: Record<Id, User>;
  isInstanceAdmin: boolean;
  account: Account | null;
  mfaChallenge: string | null;
  instance: InstanceInfo | null;
  instanceReachable: boolean;
  channelEphemerals: EphemeralBook<Message>;
  dmEphemerals: EphemeralBook<DmMessage>;
  relationships: Relationship[];
  dms: DmChannel[];
  activeDmId: Id | null;
  dmMessages: DmMessage[];
  dmHistoryComplete: boolean;
  dmNewerAvailable: boolean;
  dmHighlightedMessageId: Id | null;
  dmUnreadMarkerId: Id | null;
  dmManualUnreadId: Id | null;
  dmReplyTo: DmMessage | null;
  dmPinsOpen: boolean;
  dmPins: DmMessage[];
  dmSearch: DmSearchState;
  bookmarkKeys: BookmarkKey[];
  closeFriends: Id[];
  reminders: api.Reminder[];
  remindersSeenAt: number;
  homeView: HomeView;
  readStates: Record<Id, ReadMark>;
  typing: Record<Id, Record<Id, number>>;
  notifications: NotificationSettings;
  presences: Record<Id, PresenceStatus>;
  rich: Record<Id, RichPresence>;
  voiceStates: Record<Id, VoicePresence>;
  calls: Record<Id, DmCallState>;
  callNotice: CallNotice | null;
  speaking: Record<Id, boolean>;
  whisper: Whisper;
  userVolumes: Record<Id, number>;
  streamVolumes: Record<Id, number>;
  localSets: LocalSets;
  soundboard: SoundboardState;
  audioDevices: AudioDevices;
  audioInputId: string | null;
  audioOutputId: string | null;
  audio: AudioPrefs;
  soundfx: SoundPrefs;
  showEmbeds: boolean;
  screenSharing: boolean;
  screenAudio: boolean;
  shareAudioNotice: string | null;
  streamSoundBlocked: boolean;
  cameraOn: boolean;
  shareProfile: ShareProfile;
  localVideo: LocalVideo;
  watching: WatchedStream[];
  focusedStream: string | null;
  profileCard: ProfileCard | null;
  voice: VoiceState;
  gatewayStatus: GatewayStatus;
  gatewayEverOnline: boolean;
  settings: UserSettings;
  settingsClock: number;
  selfStatus: PresenceStatus;
  outbox: OutboxItem[];
  channelIndex: PaletteChannel[];
  editRequest: EditRequest | null;
  error: string | null;
};

const BASE_URL_KEY = "rcord.baseUrl";
const TOKEN_KEY = "rcord.token";
const ACTIVE_KEY = "rcord.activeAccount";
const VAULT_KEY = "rcord.accounts";
const ADDING_KEY = "rcord.addingAccount";

if (typeof window !== "undefined") {
  window.addEventListener("storage", (event) => {
    const current = get(app).user?.id;
    if (event.key === ACTIVE_KEY && event.newValue !== null && current !== undefined && event.newValue !== current) {
      window.location.reload();
    }
  });
}
const REFRESH_KEY = "rcord.refresh";
const EXPIRY_KEY = "rcord.tokenExpiry";
const GATEWAY_RENEW_GAP_MS = 60_000;
const GATEWAY_RETRY_MS = 10_000;
let gatewayRenewedAt = 0;
const REFRESH_LEAD_MS = 120_000;
let refreshTimer: ReturnType<typeof setTimeout> | null = null;
const CODE_FAILURES: Readonly<Record<number, string>> = {
  40056: "Nom réservé à rcord : choisissez-en un autre",
  40057: "Le Panneau Admin exige la double authentification",
  40058: "Confirmation par mot de passe ou code requise",
  40059: "Compte non autorisé à administrer l'instance",
  40060: "Champ privilégié refusé",
  40061: "Identifiants invalides",
  40062: "Mot de passe trop faible : 12 caractères, ni courant, ni répétitif, et 6 caractères de plus que votre nom s'il y figure",
  40063: "Quota de stockage atteint",
  40064: "Compte verrouillé après trop d'essais : réessayez plus tard",
  40065: "Mode d'inscription fixé par l'hébergeur",
  40068: "Serveur non public",
  40080: "Seul un salon d'annonces peut être suivi ou publié",
  40081: "Ce message a déjà été publié",
  40082: "Trop de salons d'annonces suivis",
  40097: "Ce rôle est géré par un robot installé : il ne peut pas être attribué à la main",
  40098: "Animation trop lourde : réduisez le nombre d'images ou la taille du GIF",
  40099: "Image trop grande : 16 384 pixels de côté et 40 millions de pixels au maximum",
  40100: "Image illisible : envoyez un fichier PNG, JPEG, GIF ou WebP valide",
  40101: "Ce serveur a suspendu ses invitations après une vague d'arrivées : réessayez plus tard",
  40102: "Protection anti-raid : les nouveaux arrivants patientent avant de participer",
  40103: "Rôle refusé : un rôle d'accueil ne peut donner aucune permission de modération ou d'administration",
  40104: "La bibliothèque GIF de l'instance n'accepte pas d'import de votre compte",
};

function scheduleRefresh(expiresAt: number | null | undefined): void {
  if (refreshTimer !== null) {
    clearTimeout(refreshTimer);
    refreshTimer = null;
  }
  if (typeof expiresAt === "number") {
    const wait = Math.max(30_000, expiresAt * 1000 - Date.now() - REFRESH_LEAD_MS);
    refreshTimer = setTimeout(() => {
      void api.refreshSession().then((outcome) => {
        if (outcome === "unavailable" && get(app).token !== null) {
          scheduleRefresh(0);
        }
      });
    }, wait);
  }
}

function keepSession(session: api.Renewal): void {
  remember(TOKEN_KEY, session.token);
  remember(REFRESH_KEY, api.SERVED_ORIGIN === null ? (session.refresh_token ?? null) : null);
  remember(EXPIRY_KEY, typeof session.expires_at === "number" ? String(session.expires_at) : null);
  scheduleRefresh(session.expires_at);
}

function storedExpiry(): number | null {
  const raw = Number(recall(EXPIRY_KEY));
  return Number.isFinite(raw) && raw > 0 ? raw : null;
}

api.configure({
  hooks: {
    refreshed: (session) => {
      keepSession(session);
      gateway?.renew(session.token);
      app.update((state) => (state.token === null ? state : { ...state, token: session.token }));
    },
    stored: () => ({ token: recall(TOKEN_KEY), refresh: recall(REFRESH_KEY), expires: storedExpiry() }),
    sudo: askSudo,
  },
});
const DEVICES_KEY = "rcord.devices";
const DEVICES_MAX = 20;
const DEVICE_TOKEN = /^[0-9a-f]{64}$/i;
const VOLUMES_KEY = "rcord.userVolumes";
const LOCAL_SETS_KEY = "rcord.localSets";
const LOCAL_SET_NAMES: readonly LocalSet[] = ["ignored", "soundboardMuted", "videoBlocked"];
const LOCAL_SET_MAX = 500;
const CLIP_TAIL_MS = 400;
const STREAM_VOLUMES_KEY = "rcord.streamVolumes";
const VOLUMES_OWNER_KEY = "rcord.userVolumes.owner";
export const STREAM_VOLUME_MAX = 100;
const AUDIO_INPUT_KEY = "rcord.audioInput";
const AUDIO_OUTPUT_KEY = "rcord.audioOutput";
const QUALITY_POLL_MS = 2_000;
const VOICE_RECOVERY_LIMIT = 3;
const RELAY_LOAD_TIMEOUT_MS = 4_000;
const PRESENCE_VALUES: readonly string[] = ["online", "idle", "dnd", "offline"];
const RELATIONSHIP_KINDS: readonly string[] = ["pending_out", "pending_in", "friend", "blocked"];
const HISTORY_PAGE = 50;
const SEARCH_PAGE = 25;
const HIGHLIGHT_MS = 4000;
const TYPING_TTL_MS = 10_000;
const TYPING_SWEEP_MS = 1_000;
const READ_STATE_REFRESH_MS = 500;
const NOTIFICATION_EXCERPT = 140;
const NO_ROLE_IDS: ReadonlySet<Id> = new Set();
const TIMER_MAX_MS = 2_147_483_647;
const TIMEOUT_GRACE_MS = 250;
const SESSION_EXPIRED = "Session expirée, reconnectez-vous";
const INVITE_INVALID = "Invitation invalide ou expirée";
const STATUS_MESSAGES: Readonly<Record<number, string>> = {
  403: "Action refusée : vous n'avez pas la permission nécessaire",
  404: "Élément introuvable",
  413: "Fichier trop volumineux",
  429: "Trop de requêtes, réessayez dans un instant",
};
export const VOLUME_PERCENT_MAX = 200;
const VOICE_FULL_CODE = 40032;
const AUTOMOD_CODE = 40034;
const TIMED_OUT_CODE = 40035;
const SCREENING_CODE = 40079;

function idleVoice(): VoiceState {
  return {
    connected: false,
    muted: false,
    deafened: false,
    serverMuted: false,
    serverDeafened: false,
    mode: null,
    link: null,
    quality: null,
    endpoint: null,
    guildId: null,
    channelId: null,
    ssrc: null,
    microphone: false,
    peers: {},
    canStream: false,
    pttHeld: false,
    transport: "pending",
    relayPeers: [],
    sending: false,
    videoReady: false,
  };
}

export function streamKey(userId: Id, source: api.VideoSource): string {
  return `${userId}:${source}`;
}

function closedSearch(): SearchState {
  return { open: false, query: "", sort: "relevance", loading: false, total: 0, hits: [] };
}

export function closedDmSearch(): DmSearchState {
  return { ...closedSearch(), hits: [], dmId: null };
}

function emptyChannelView(channelId: Id | null): ChannelView {
  return {
    activeChannelId: channelId,
    messages: [],
    historyComplete: false,
    newerAvailable: false,
    highlightedMessageId: null,
    unreadMarkerId: null,
    manualUnreadId: null,
    channelPermissions: 0,
    replyTo: null,
    pins: [],
  };
}

function emptyGuildView(): GuildView {
  return {
    ...emptyChannelView(null),
    channels: [],
    lockedChannels: [],
    members: [],
    roles: [],
    memberRoles: {},
    memberProfiles: {},
    voiceChannelId: null,
    pinsOpen: false,
    search: closedSearch(),
    overwriteEditor: null,
    timeouts: {},
    bans: null,
    audit: null,
    reports: null,
    reportTarget: null,
  };
}

function emptyDmConversation(dmId: Id | null): DmConversation {
  return {
    activeDmId: dmId,
    dmMessages: [],
    dmHistoryComplete: false,
    dmNewerAvailable: false,
    dmHighlightedMessageId: null,
    dmUnreadMarkerId: null,
    dmManualUnreadId: null,
    dmReplyTo: null,
    dmPinsOpen: false,
    dmPins: [],
  };
}

function initialNotifications(): NotificationSettings {
  return { permission: notificationPermission(), ...loadPreferences() };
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

function deviceSlot(baseUrl: string, username: string): string {
  return `${baseUrl}|${username.toLowerCase()}`;
}

function recallDevices(): Record<string, string> {
  const stored = recall(DEVICES_KEY);
  if (stored === null) {
    return {};
  }
  try {
    const parsed = JSON.parse(stored) as unknown;
    if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
      return {};
    }
    return Object.fromEntries(
      Object.entries(parsed).filter(
        (entry): entry is [string, string] => typeof entry[1] === "string" && DEVICE_TOKEN.test(entry[1]),
      ),
    );
  } catch {
    return {};
  }
}

function recallDevice(baseUrl: string, username: string): string | undefined {
  return recallDevices()[deviceSlot(baseUrl, username)];
}

function rememberDevice(baseUrl: string, username: string, deviceToken: string | null | undefined): void {
  if (typeof deviceToken !== "string" || !DEVICE_TOKEN.test(deviceToken)) {
    return;
  }
  const slot = deviceSlot(baseUrl, username);
  const devices = Object.entries(recallDevices()).filter(([key]) => key !== slot);
  devices.push([slot, deviceToken]);
  remember(DEVICES_KEY, JSON.stringify(Object.fromEntries(devices.slice(-DEVICES_MAX))));
}

export function rememberedDevices(): string[] {
  return Object.keys(recallDevices());
}

export function forgetRememberedDevice(slot: string): void {
  const devices = Object.entries(recallDevices()).filter(([key]) => key !== slot);
  remember(DEVICES_KEY, JSON.stringify(Object.fromEntries(devices)));
}

function clampPercent(value: number): number {
  return Math.min(Math.max(Math.round(value), 0), VOLUME_PERCENT_MAX);
}

function recallLocalSets(): LocalSets {
  const sets: LocalSets = { ignored: [], soundboardMuted: [], videoBlocked: [] };
  try {
    const parsed: unknown = JSON.parse(recall(LOCAL_SETS_KEY) ?? "{}");
    const raw = typeof parsed === "object" && parsed !== null ? (parsed as Record<string, unknown>) : {};
    for (const name of LOCAL_SET_NAMES) {
      const listed = raw[name];
      if (Array.isArray(listed)) {
        sets[name] = [...new Set(listed.filter((id): id is Id => typeof id === "string" && /^\d+$/.test(id)))].slice(0, LOCAL_SET_MAX);
      }
    }
  } catch {
    return sets;
  }
  return sets;
}

export function inLocalSet(state: AppState, set: LocalSet, userId: Id): boolean {
  return state.localSets[set].includes(userId);
}

export function setLocalSet(set: LocalSet, userId: Id, on: boolean): void {
  const current = get(app).localSets;
  if (current[set].includes(userId) === on) {
    return;
  }
  const listed = on ? [...current[set], userId].slice(-LOCAL_SET_MAX) : current[set].filter((id) => id !== userId);
  const localSets = { ...current, [set]: listed };
  remember(LOCAL_SETS_KEY, JSON.stringify(localSets));
  app.update((state) => ({ ...state, localSets }));
  if (set === "videoBlocked" && on && get(app).watching.some((entry) => entry.userId === userId && entry.source === "camera")) {
    stopWatching(userId, "camera");
  }
  if (set === "soundboardMuted" && !on) {
    releaseHush(userId);
  }
}

function recallVolumes(key: string = VOLUMES_KEY, ceiling: number = VOLUME_PERCENT_MAX): Record<Id, number> {
  const stored = recall(key);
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
        volumes[userId] = Math.min(clampPercent(percent), ceiling);
      }
    }
    return volumes;
  } catch {
    return {};
  }
}

function initialShareProfile(audio: AudioPrefs): ShareProfile {
  return SHARE_PROFILES.find((profile) => profile === audio.shareProfile) ?? "720p30";
}

function initialSoundFx(): SoundPrefs {
  const stored = recall(SOUND_PREFS_KEY);
  const prefs = readSoundPrefs(stored, recall(AUDIO_PREFS_KEY), recall(LEGACY_GAMES_MUTED_KEY));
  if (JSON.stringify(prefs) !== stored) {
    remember(SOUND_PREFS_KEY, JSON.stringify(prefs));
  }
  return prefs;
}

function initialState(): AppState {
  const audio = readAudioPrefs(recall(AUDIO_PREFS_KEY));
  return {
    baseUrl: api.DEFAULT_BASE_URL,
    token: null,
    user: null,
    mode: "guild",
    guilds: [],
    activeGuildId: null,
    channels: [],
    lockedChannels: [],
    hiddenMutedGuilds: [],
    screeningPending: [],
    rolePreview: null,
    activeChannelId: null,
    voiceChannelId: null,
    messages: [],
    historyComplete: false,
    newerAvailable: false,
    highlightedMessageId: null,
    unreadMarkerId: null,
    manualUnreadId: null,
    members: [],
    roles: [],
    memberRoles: {},
    memberProfiles: {},
    emojis: {},
    channelPermissions: 0,
    replyTo: null,
    pinsOpen: false,
    pins: [],
    search: closedSearch(),
    overwriteEditor: null,
    timeouts: {},
    bans: null,
    audit: null,
    reports: null,
    reportTarget: null,
    directory: {},
    isInstanceAdmin: false,
    account: null,
    mfaChallenge: null,
    instance: null,
    instanceReachable: true,
    channelEphemerals: emptyEphemerals<Message>(),
    dmEphemerals: emptyEphemerals<DmMessage>(),
    relationships: [],
    dms: [],
    ...emptyDmConversation(null),
    dmSearch: closedDmSearch(),
    bookmarkKeys: [],
    closeFriends: [],
    reminders: [],
    remindersSeenAt: 0,
    homeView: "friends",
    readStates: {},
    typing: {},
    notifications: initialNotifications(),
    presences: {},
    rich: {},
    voiceStates: {},
    calls: {},
    callNotice: null,
    speaking: {},
    whisper: NO_WHISPER,
    userVolumes: recallVolumes(),
    streamVolumes: recallVolumes(STREAM_VOLUMES_KEY, STREAM_VOLUME_MAX),
    localSets: recallLocalSets(),
    soundboard: { sounds: {}, loading: {}, badges: {} },
    audioDevices: { inputs: [], outputs: [] },
    audioInputId: recall(AUDIO_INPUT_KEY),
    audioOutputId: recall(AUDIO_OUTPUT_KEY),
    audio,
    soundfx: initialSoundFx(),
    showEmbeds: embedsWanted(recall(EMBEDS_KEY)),
    screenSharing: false,
    screenAudio: false,
    shareAudioNotice: null,
    streamSoundBlocked: false,
    cameraOn: false,
    shareProfile: initialShareProfile(audio),
    localVideo: { screen: null, camera: null },
    watching: [],
    focusedStream: null,
    profileCard: null,
    voice: idleVoice(),
    gatewayStatus: "offline",
    gatewayEverOnline: false,
    settings: DEFAULT_SETTINGS,
    settingsClock: nowSeconds(),
    selfStatus: "online",
    outbox: [],
    channelIndex: [],
    editRequest: null,
    replyPing: true,
    error: null,
  };
}

export const app = writable<AppState>(initialState());

const READY_QUIET_MS = 1500;
let soundsQuietUntil = 0;
let quietTimer: ReturnType<typeof setTimeout> | null = null;
const MOVED_JOIN_MS = 10_000;
let movedAt = 0;
type LoopId = "call.outgoing" | "call.incoming";
const loopsOn: Record<LoopId, boolean> = { "call.outgoing": false, "call.incoming": false };
function soundsSettled(): boolean {
  return Date.now() >= soundsQuietUntil;
}

function silenceUntilSettled(): void {
  soundsQuietUntil = Date.now() + READY_QUIET_MS;
  if (quietTimer !== null) {
    clearTimeout(quietTimer);
  }
  quietTimer = setTimeout(() => {
    quietTimer = null;
    syncSoundLoops(get(app));
  }, READY_QUIET_MS + 50);
}

function othersSpeaking(state: AppState): boolean {
  const self = state.user?.id;
  return state.voice.connected && Object.entries(state.speaking).some(([userId, on]) => on && userId !== self);
}

function soundSituation(state: AppState): SoundSituation {
  return {
    dnd: state.selfStatus === "dnd",
    deafened: state.voice.deafened || state.voice.serverDeafened,
    streamerQuiet: streamerQuiet("sounds"),
    settled: soundsSettled(),
    othersSpeaking: othersSpeaking(state),
    hour: new Date().getHours(),
  };
}

export function soundLevel(id: SoundId): number {
  const state = get(app);
  return situationGain(state.soundfx, id, soundSituation(state));
}

function loopLevel(id: LoopId): number {
  const state = get(app);
  return soundGain(state.soundfx, id, { othersSpeaking: false, hour: new Date().getHours() });
}

function setLoop(id: LoopId, wanted: boolean): void {
  if (loopsOn[id] === wanted) {
    return;
  }
  loopsOn[id] = wanted;
  if (wanted) {
    startLoop(id, () => loopLevel(id));
  } else {
    stopLoop(id);
  }
}

function syncSoundLoops(state: AppState): void {
  const settled = soundsSettled() && !streamerQuiet("sounds");
  const ringing = audibleRingingCalls(state);
  const wasRinging = loopsOn["call.incoming"];
  const ring = settled && ringing.length > 0 && loopLevel("call.incoming") > 0;
  if (ring && !wasRinging && ringing.some((call) => call.alert === "vip")) {
    playFx("chat.vip");
  }
  setLoop("call.incoming", ring);
  setLoop(
    "call.outgoing",
    settled && outgoingCalls(state).length > 0 && !soundQuiet(soundSituation(state), "call.outgoing") && loopLevel("call.outgoing") > 0,
  );
}

app.subscribe(syncSoundLoops);
app.subscribe((state) => setStreamerSignal("screenSharing", state.screenSharing));
let calmBySystem = false;
let calmByChoice = false;
motion.subscribe((state) => {
  calmBySystem = state.reduced;
  setCalmSounds(calmBySystem || calmByChoice);
});
display.subscribe((prefs) => {
  calmByChoice = prefs.accessibility.reducedMotion;
  setCalmSounds(calmBySystem || calmByChoice);
});
streamer.subscribe(() => syncSoundLoops(get(app)));

let gateway: GatewayConnection | null = null;
let voiceConnection: VoiceConnection | null = null;
let rtc: RtcModule | null = null;
let rtcLoading: Promise<RtcModule> | null = null;
let priorityModule: Promise<typeof import("./voicePriority")> | null = null;

function syncDucking(state: AppState): void {
  const connection = voiceConnection;
  if (connection === null) {
    return;
  }
  if (priorityModule === null && !Object.values(state.voiceStates).some((presence) => presence.priority === true)) {
    return;
  }
  priorityModule ??= import("./voicePriority");
  void priorityModule.then((loaded) => loaded.syncDucking(connection, get(app)));
}

app.subscribe(syncDucking);

let voiceRelay: { channelId: Id; session: RelaySession } | null = null;
let relayModule: Promise<RelayModule | null> | null = null;
let voiceTarget: { guildId: Id | null; channelId: Id } | null = null;
let voiceEpoch = 0;
let voiceStale = false;
let pendingSignals: Array<[Id, VoiceSignal]> | null = null;
let speakingMonitor: SpeakingMonitor | null = null;
let qualityTimer: ReturnType<typeof setInterval> | null = null;
let voiceRecoveries = 0;
let screenCapture: MediaStream | null = null;
let nativeShare: NativeShare | null = null;
const streamHolds = new Map<string, { since: number; timer: ReturnType<typeof setTimeout> }>();
const badgeTimers = new Map<Id, ReturnType<typeof setTimeout>>();
let cameraCapture: MediaStream | null = null;
let previewStop: (() => void) | null = null;
let rejoining = false;
let whisperWanted: Id[] | null = null;
let whisperQueue: Promise<unknown> = Promise.resolve();
let deviceWatch: (() => void) | null = null;
let searchEpoch = 0;
let attention: Attention | null = null;
let typingTimer: ReturnType<typeof setInterval> | null = null;
let readStateTimer: ReturnType<typeof setTimeout> | null = null;
let highlightTimer: ReturnType<typeof setTimeout> | null = null;
const ackFlights = new Map<string, { again: boolean }>();
const ackTargets = new Map<string, Id>();
let timeoutTimer: ReturnType<typeof setTimeout> | null = null;
let instanceEpoch = 0;
let settingsConfirmed: UserSettings = DEFAULT_SETTINGS;
let settingsInFlight = false;
let settingsQueued: UserSettingsPatch | null = null;
let settingsClockTimer: ReturnType<typeof setTimeout> | null = null;
let pushToTalk: PushToTalk | null = null;
let microphoneQueue: Promise<void> = Promise.resolve();
let pendingPresence: PresenceStatus | null = null;
let sharedActivities: { list: UserActivity[]; inGuilds: boolean; sent: string } = { list: [], inGuilds: false, sent: "[]|false" };
let activityTimer: ReturnType<typeof setTimeout> | null = null;
const ACTIVITY_SETTLE_MS = 1_500;
let outboxKey: string | null = null;
let outboxFlushing = false;
let outboxAgain = false;
let pendingReload: Promise<unknown> = Promise.resolve();
let editNonce = 0;
let restoreAttempts = 0;
let outboxRetryTimer: ReturnType<typeof setTimeout> | null = null;
const RESTORE_RETRY_MS: readonly number[] = [2_000, 4_000, 8_000, 15_000];
const OUTBOX_RETRY_MS = 5_000;

const SERVER_FAILURES: Readonly<Record<number, string>> = {
  ...STATUS_MESSAGES,
  400: "Demande refusée : données invalides",
  401: "Authentification refusée",
  409: "Conflit : l'élément a changé entre-temps, réessayez",
};
const DEVICE_FAILURES: Readonly<Record<string, string>> = {
  NotAllowedError: "Accès refusé par le navigateur ou le système",
  NotFoundError: "Aucun périphérique correspondant n'a été trouvé",
  NotReadableError: "Périphérique indisponible : une autre application l'utilise peut-être",
  OverconstrainedError: "Aucun périphérique ne correspond aux réglages demandés",
  AbortError: "Opération interrompue",
  SecurityError: "Opération refusée par le navigateur",
};

function describe(failure: unknown): string {
  if (failure instanceof api.ApiError && failure.retryAfter !== null) {
    return `Mode lent : réessayez dans ${failure.retryAfter} s`;
  }
  if (failure instanceof api.ApiError && failure.code === VOICE_FULL_CODE) {
    return "Ce salon vocal est plein";
  }
  if (failure instanceof api.ApiError && failure.code === AUTOMOD_CODE) {
    const rule = /"([^"]+)"/.exec(failure.message)?.[1];
    return rule === undefined ? "Message bloqué par AutoMod" : `Message bloqué par AutoMod (règle « ${rule} »)`;
  }
  if (failure instanceof api.ApiError && failure.code === TIMED_OUT_CODE) {
    return "Vous êtes exclu temporairement de ce serveur";
  }
  if (failure instanceof api.ApiError && failure.code === SCREENING_CODE) {
    const guildId = get(app).activeGuildId;
    if (guildId !== null) {
      setScreeningPending(guildId, true);
    }
    return "Acceptez le règlement du serveur pour participer";
  }
  if (failure instanceof api.ApiError && CODE_FAILURES[failure.code ?? 0] !== undefined) {
    return CODE_FAILURES[failure.code ?? 0];
  }
  if (failure instanceof api.ApiError && failure.status >= 400 && failure.status !== api.UPLOAD_ABORTED) {
    return (
      SERVER_FAILURES[failure.status] ??
      (failure.status >= 500
        ? `Erreur du serveur (${failure.status}), réessayez plus tard`
        : `Demande refusée par le serveur (${failure.status})`)
    );
  }
  if (failure instanceof DOMException && DEVICE_FAILURES[failure.name] !== undefined) {
    return DEVICE_FAILURES[failure.name];
  }
  if (failure instanceof TypeError) {
    return "Serveur injoignable : vérifiez l'adresse et la connexion";
  }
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
  return state.directory[userId] ?? null;
}

const pendingLookups = new Set<Id>();

export function lookupUser(userId: Id): void {
  const state = get(app);
  if (state.user === null || findUser(state, userId) !== null || pendingLookups.has(userId)) {
    return;
  }
  pendingLookups.add(userId);
  void api
    .getUser(userId)
    .then((user) => app.update((current) => replaceUser(current, user)))
    .catch(() => undefined)
    .finally(() => pendingLookups.delete(userId));
}

export function previewing(state: AppState): RolePreviewState | null {
  return state.rolePreview !== null && state.rolePreview.guildId === state.activeGuildId
    ? state.rolePreview
    : null;
}

function previewed(state: AppState, channelId: Id, real: number): number {
  const preview = previewing(state);
  return preview === null ? real : (preview.channels[channelId] ?? 0);
}

export function setScreeningPending(guildId: Id, pending: boolean): void {
  app.update((state) => {
    const others = state.screeningPending.filter((entry) => entry !== guildId);
    return { ...state, screeningPending: pending ? [...others, guildId] : others };
  });
}

export function guildPermissions(state: AppState): number {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  const userId = state.user?.id;
  if (!guild || userId === undefined) {
    return 0;
  }
  const preview = previewing(state);
  if (preview !== null) {
    return preview.permissions;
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
  return (
    previewing(state) === null && guild !== undefined && state.user !== null && guild.owner_id === state.user.id
  );
}

export function rolesOf(state: AppState, userId: Id): Role[] {
  const held = state.memberRoles[userId] ?? [];
  return state.roles.filter((role) => held.includes(role.id));
}

export function memberColor(state: AppState, userId: Id): string | null {
  const colored = rolesOf(state, userId).find((role) => role.color > 0);
  return colored === undefined ? null : roleColor(colored.color);
}

type ContextSources = Pick<
  AppState,
  "user" | "members" | "roles" | "memberRoles" | "channels" | "relationships" | "dms"
>;

let channelNameCache: { channels: Channel[]; names: ReadonlyMap<Id, string> } | null = null;
let selfRoleCache: {
  user: User | null;
  memberRoles: Record<Id, Id[]>;
  ids: ReadonlySet<Id>;
} | null = null;
let directoryCache: {
  members: User[];
  roles: Role[];
  channels: Channel[];
  everyone: boolean;
  directory: MentionDirectory;
} | null = null;
let dmDirectoryCache: { channel: DmChannel; directory: MentionDirectory } | null = null;
let badgeCache: {
  readStates: Record<Id, ReadMark>;
  badges: Map<Id, GuildBadge>;
} | null = null;
const contextCache = new WeakMap<object, { sources: ContextSources; context: MarkdownContext }>();

function channelNames(state: AppState): ReadonlyMap<Id, string> {
  if (channelNameCache === null || channelNameCache.channels !== state.channels) {
    const named = state.channels.filter((channel) => channel.kind !== "category");
    channelNameCache = {
      channels: state.channels,
      names: new Map(named.map((channel) => [channel.id, channel.name])),
    };
  }
  return channelNameCache.names;
}

function selfRoleIds(state: AppState): ReadonlySet<Id> {
  if (
    selfRoleCache === null ||
    selfRoleCache.user !== state.user ||
    selfRoleCache.memberRoles !== state.memberRoles
  ) {
    const held = state.user === null ? [] : (state.memberRoles[state.user.id] ?? []);
    selfRoleCache = { user: state.user, memberRoles: state.memberRoles, ids: new Set(held) };
  }
  return selfRoleCache.ids;
}

function sameSources(left: ContextSources, right: AppState): boolean {
  return (
    left.user === right.user &&
    left.members === right.members &&
    left.roles === right.roles &&
    left.memberRoles === right.memberRoles &&
    left.channels === right.channels &&
    left.relationships === right.relationships &&
    left.dms === right.dms
  );
}

export function mentionContext(state: AppState, message: Message | DmMessage): MarkdownContext {
  const cached = contextCache.get(message);
  if (cached !== undefined && sameSources(cached.sources, state)) {
    return cached.context;
  }
  const direct = "dm_id" in message;
  const users = new Map<Id, MentionLabel>();
  for (const user of message.mentions ?? []) {
    users.set(user.id, {
      label: displayName(findUser(state, user.id) ?? user),
      color: direct ? null : memberColor(state, user.id),
    });
  }
  const roles = new Map<Id, MentionLabel>();
  for (const roleId of direct ? [] : (message.mention_roles ?? [])) {
    const role = state.roles.find((entry) => entry.id === roleId);
    if (role !== undefined) {
      roles.set(roleId, {
        label: isEveryoneRole(role) ? "everyone" : role.name,
        color: roleColor(role.color),
      });
    }
  }
  const context: MarkdownContext = {
    users,
    roles,
    channels: channelNames(state),
    everyone: message.mention_everyone === true,
    selfId: state.user?.id ?? null,
    selfRoleIds: direct ? NO_ROLE_IDS : selfRoleIds(state),
  };
  const sources: ContextSources = {
    user: state.user,
    members: state.members,
    roles: state.roles,
    memberRoles: state.memberRoles,
    channels: state.channels,
    relationships: state.relationships,
    dms: state.dms,
  };
  contextCache.set(message, { sources, context });
  return context;
}

export function tokenLabels(
  state: AppState,
  message: Message | DmMessage,
  naming: "display" | "username" = "display",
): TokenLabels {
  const mentioned = message.mentions ?? [];
  return {
    user: (id) => {
      const user = mentioned.find((entry) => entry.id === id);
      if (user === undefined) {
        return null;
      }
      return naming === "username" ? user.username : displayName(findUser(state, id) ?? user);
    },
    role: (id) => {
      const role = state.roles.find((entry) => entry.id === id);
      return role === undefined || isEveryoneRole(role) ? null : role.name;
    },
    channel: (id) => channelNames(state).get(id) ?? null,
  };
}

export function messageExcerpt(
  state: AppState,
  message: Message | DmMessage,
  limit = 120,
): string {
  if ("encrypted" in message && message.encrypted) {
    return "🔒 Message chiffré";
  }
  const excerpt = plainExcerpt(message.content, limit, tokenLabels(state, message));
  const files = message.attachments ?? [];
  if (excerpt !== "") {
    return excerpt;
  }
  if (message.poll !== undefined) {
    return `📊 ${message.poll.question.slice(0, limit)}`;
  }
  if (files.length === 0) {
    return excerpt;
  }
  return files.length === 1 ? `📎 ${files[0].filename}` : `📎 ${files.length} fichiers`;
}

export function editableContent(state: AppState, message: Message | DmMessage): string {
  return readableText(message.content, tokenLabels(state, message, "username"));
}

export function mentionDirectory(state: AppState): MentionDirectory {
  const everyone = grants(state.channelPermissions, MENTION_EVERYONE);
  if (
    directoryCache === null ||
    directoryCache.members !== state.members ||
    directoryCache.roles !== state.roles ||
    directoryCache.channels !== state.channels ||
    directoryCache.everyone !== everyone
  ) {
    const directory: MentionDirectory = {
      users: state.members.map((member) => ({
        id: member.id,
        username: member.username,
        label: displayName(member),
      })),
      roles: state.roles
        .filter((role) => !isEveryoneRole(role))
        .map((role) => ({ id: role.id, name: role.name, color: roleColor(role.color) })),
      channels: state.channels
        .filter((channel) => channel.kind === "text")
        .map((channel) => ({ id: channel.id, name: channel.name })),
      everyone,
    };
    directoryCache = {
      members: state.members,
      roles: state.roles,
      channels: state.channels,
      everyone,
      directory,
    };
  }
  return directoryCache.directory;
}

export function dmMentionDirectory(state: AppState): MentionDirectory {
  const channel = state.dms.find((entry) => entry.id === state.activeDmId);
  if (channel === undefined) {
    return { users: [], roles: [], channels: [], everyone: false };
  }
  if (dmDirectoryCache === null || dmDirectoryCache.channel !== channel) {
    const directory: MentionDirectory = {
      users: channel.recipients.map((user) => ({
        id: user.id,
        username: user.username,
        label: displayName(user),
      })),
      roles: [],
      channels: [],
      everyone: channel.is_group,
    };
    dmDirectoryCache = { channel, directory };
  }
  return dmDirectoryCache.directory;
}

function emptyMark(guildId: Id | null): ReadMark {
  return { guildId, lastReadId: null, lastMessageId: null, mentionCount: 0, unreadCount: 0 };
}

export function isUnread(mark: ReadMark | undefined): boolean {
  if (mark === undefined || mark.lastMessageId === null) {
    return false;
  }
  return mark.lastReadId === null || compareIds(mark.lastMessageId, mark.lastReadId) > 0;
}

export function channelUnread(state: AppState, channelId: Id): boolean {
  return isUnread(state.readStates[channelId]);
}

export function channelMentions(state: AppState, channelId: Id): number {
  const mark = state.readStates[channelId];
  return isUnread(mark) ? (mark?.mentionCount ?? 0) : 0;
}

export function dmUnreadCount(state: AppState, dmId: Id): number {
  return state.readStates[dmId]?.unreadCount ?? 0;
}

export function totalDmUnread(state: AppState): number {
  let total = 0;
  for (const mark of Object.values(state.readStates)) {
    if (mark.guildId === null) {
      total += mark.unreadCount;
    }
  }
  return total;
}

export function guildBadge(state: AppState, guildId: Id): GuildBadge {
  if (badgeCache === null || badgeCache.readStates !== state.readStates) {
    const badges = new Map<Id, GuildBadge>();
    for (const mark of Object.values(state.readStates)) {
      if (mark.guildId === null || !isUnread(mark)) {
        continue;
      }
      const known = badges.get(mark.guildId) ?? { unread: false, mentions: 0 };
      badges.set(mark.guildId, { unread: true, mentions: known.mentions + mark.mentionCount });
    }
    badgeCache = { readStates: state.readStates, badges };
  }
  return badgeCache.badges.get(guildId) ?? { unread: false, mentions: 0 };
}

export function typingUsers(state: AppState, conversationId: Id | null): Id[] {
  if (conversationId === null) {
    return [];
  }
  const selfId = state.user?.id;
  return Object.keys(state.typing[conversationId] ?? {}).filter((userId) => userId !== selfId);
}

export function setAttention(kind: ConversationKind, id: Id | null, attentive: boolean): void {
  if (id !== null && attentive) {
    attention = { kind, id };
  } else if (attention !== null && attention.kind === kind) {
    attention = null;
  }
}

function isAttentive(kind: ConversationKind, id: Id): boolean {
  return (
    attention !== null && attention.kind === kind && attention.id === id && windowIsActive()
  );
}

function stopSpeakingMonitor(): void {
  if (speakingMonitor !== null) {
    const monitor = speakingMonitor;
    speakingMonitor = null;
    monitor.stop();
  }
}

function stopQualityPolling(): void {
  if (qualityTimer !== null) {
    clearInterval(qualityTimer);
    qualityTimer = null;
  }
}

function closeVoice(): void {
  stopSpeakingMonitor();
  stopQualityPolling();
  if (voiceConnection) {
    rtc?.leaveVoice(voiceConnection);
    voiceConnection = null;
  }
}

function loadRtc(): Promise<RtcModule> {
  rtcLoading ??= import("./webrtc").then(
    (module) => {
      rtc = module;
      module.saveVideoData(get(app).settings.ui.data_saver_mode === true);
      return module;
    },
    (failure: unknown) => {
      rtcLoading = null;
      throw failure;
    },
  );
  return rtcLoading;
}

function closeRelay(): void {
  if (voiceRelay !== null) {
    voiceRelay.session.close();
    voiceRelay = null;
  }
}

function loadRelay(): Promise<RelayModule | null> {
  if (relayModule === null) {
    relayModule = import("./relay/session").catch(() => {
      relayModule = null;
      return null;
    });
  }
  const loading = relayModule;
  return new Promise((resolve) => {
    const timer = setTimeout(() => resolve(null), RELAY_LOAD_TIMEOUT_MS);
    void loading.then((module) => {
      clearTimeout(timer);
      resolve(module);
    });
  });
}

function relayFor(module: RelayModule | null, channelId: Id): RelaySession | null {
  if (voiceRelay !== null && voiceRelay.channelId === channelId) {
    voiceRelay.session.wake();
    return voiceRelay.session;
  }
  closeRelay();
  const token = api.getToken();
  if (module === null || token === null) {
    return null;
  }
  voiceRelay = { channelId, session: new module.RelaySession(api.relayUrl(), () => api.getToken() ?? token) };
  return voiceRelay.session;
}

function resetVoice(): void {
  voiceEpoch += 1;
  whisperWanted = null;

  voiceTarget = null;
  voiceStale = false;
  pendingSignals = null;
  closeVoice();
  closeRelay();
  rtc?.stopStream(screenCapture);
  rtc?.stopStream(cameraCapture);
  releaseNativeShare();
  previewStop?.();
  previewStop = null;
  screenCapture = null;
  cameraCapture = null;
  rejoining = false;
  releaseHolds();
  app.update((state) => ({
    ...state,
    screenSharing: false,
    screenAudio: false,
    shareAudioNotice: null,
    streamSoundBlocked: false,
    cameraOn: false,
    localVideo: { screen: null, camera: null },
    watching: [],
    focusedStream: null,
    whisper: NO_WHISPER,
  }));
}

function releaseHolds(): void {
  for (const hold of streamHolds.values()) {
    clearTimeout(hold.timer);
  }
  streamHolds.clear();
}

export function entries(value: unknown): unknown[] {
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
  const dmId = text(payload?.dm_id);
  if (payload === null || userId === null || (guildId === null && dmId === null)) {
    return null;
  }
  const channelId = text(payload.channel_id);
  if (channelId === null) {
    return { userId, presence: null };
  }
  const since = payload.occupied_since;
  const presence: VoicePresence = {
    guildId,
    channelId,
    muted: payload.self_mute === true,
    deafened: payload.self_deaf === true,
    serverMuted: payload.server_mute === true || payload.suppress === true,
    serverDeafened: payload.server_deaf === true,
    suppressed: payload.suppress === true && payload.server_mute !== true,
    streaming: payload.self_stream === true,
    video: payload.self_video === true,
    since: typeof since === "number" && Number.isFinite(since) && since > 0 ? since : null,
    priority: payload.priority_speaking === true,
    allowReplay: payload.allow_voice_replay === true,
    bot: payload.bot === true,
  };
  return { userId, presence };
}

function rememberedSince(state: AppState, userId: Id, presence: VoicePresence): number {
  const previous = state.voiceStates[userId];
  if (previous !== undefined && previous.channelId === presence.channelId && previous.since !== null) {
    return previous.since;
  }
  return occupancyStart(Object.values(state.voiceStates), presence.channelId) ?? Date.now();
}

const botSeats = new Map<Id, Map<Id, VoicePresence>>();

function preferredSeat(userId: Id): VoicePresence | null {
  const seats = botSeats.get(userId);
  if (seats === undefined) {
    return null;
  }
  const target = voiceTarget?.guildId ?? null;
  const active = get(app).activeGuildId;
  return (
    (target === null ? undefined : seats.get(target)) ??
    (active === null ? undefined : seats.get(active)) ??
    seats.values().next().value ??
    null
  );
}

function seatBot(userId: Id, guildId: Id, presence: VoicePresence | null): VoicePresence | null {
  const seats = new Map(botSeats.get(userId) ?? []);
  if (presence === null) {
    seats.delete(guildId);
  } else {
    seats.set(guildId, presence);
  }
  if (seats.size === 0) {
    botSeats.delete(userId);
  } else {
    botSeats.set(userId, seats);
  }
  return preferredSeat(userId);
}

function showBotSeats(): void {
  if (botSeats.size === 0) {
    return;
  }
  app.update((state) => {
    const voiceStates = { ...state.voiceStates };
    for (const userId of botSeats.keys()) {
      const seat = preferredSeat(userId);
      if (seat === null) {
        delete voiceStates[userId];
      } else {
        voiceStates[userId] = seat;
      }
    }
    return { ...state, voiceStates };
  });
}

function readVoiceStates(value: unknown, fresh = false): Record<Id, VoicePresence> {
  const voiceStates: Record<Id, VoicePresence> = {};
  if (fresh) {
    botSeats.clear();
  }
  for (const entry of entries(value)) {
    const parsed = readVoiceState(entry);
    if (parsed !== null && parsed.presence !== null) {
      const guildId = parsed.presence.guildId;
      if (parsed.presence.bot === true && guildId !== null) {
        voiceStates[parsed.userId] = seatBot(parsed.userId, guildId, parsed.presence) ?? parsed.presence;
      } else {
        voiceStates[parsed.userId] = parsed.presence;
      }
    }
  }
  return voiceStates;
}

function readCall(entry: unknown): DmCallState | null {
  const payload = record(entry);
  const dmId = text(payload?.dm_id);
  const callerId = text(payload?.caller_id);
  if (payload === null || dmId === null || callerId === null) {
    return null;
  }
  const participants = entries(payload.participants).flatMap((value): CallMember[] => {
    const member = record(value);
    const userId = text(member?.user_id);
    if (member === null || userId === null) {
      return [];
    }
    return [
      {
        userId,
        muted: member.self_mute === true,
        deafened: member.self_deaf === true,
        streaming: member.self_stream === true,
        video: member.self_video === true,
      },
    ];
  });
  const ringing = entries(payload.ringing).filter(api.isId);
  return { dmId, callerId, ringing, participants };
}

function readCalls(value: unknown): Record<Id, DmCallState> {
  const calls: Record<Id, DmCallState> = {};
  for (const entry of entries(value)) {
    const call = readCall(entry);
    if (call !== null) {
      calls[call.dmId] = call;
    }
  }
  return calls;
}

const CALL_END_REASONS: readonly string[] = ["left", "unanswered", "declined", "blocked"];

function isCallEndReason(value: unknown): value is CallEndReason {
  return typeof value === "string" && CALL_END_REASONS.includes(value);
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
  if (kind !== "text" && kind !== "voice" && kind !== "category" && kind !== "stage") {
    return null;
  }
  const position = typeof payload.position === "number" ? payload.position : 0;
  return api.shaped({
    id,
    guild_id: guildId,
    name,
    kind,
    parent_id: text(payload.parent_id),
    position,
    topic: text(payload.topic) ?? "",
    slowmode_secs: count(payload.slowmode_secs),
    user_limit: count(payload.user_limit),
    voice_status: text(payload.voice_status) ?? "",
    is_temp_voice_generator: payload.is_temp_voice_generator === true,
    temp_voice_owner_id: text(payload.temp_voice_owner_id) ?? undefined,
    is_announcement: payload.is_announcement === true,
  });
}

function readGuild(entry: unknown): Guild | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const name = text(payload?.name);
  const ownerId = text(payload?.owner_id);
  if (payload === null || id === null || name === null || ownerId === null) {
    return null;
  }
  return {
    id,
    name,
    owner_id: ownerId,
    icon_url: text(payload.icon_url),
    banner_url: text(payload.banner_url),
  };
}

function readEmoji(entry: unknown): CustomEmoji | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const guildId = text(payload?.guild_id);
  const name = text(payload?.name);
  if (payload === null || id === null || guildId === null || name === null) {
    return null;
  }
  return {
    id,
    guild_id: guildId,
    name,
    creator_id: text(payload.creator_id) ?? "0",
    animated: payload.animated === true,
    created_at: count(payload.created_at),
  };
}

function readEmojis(value: unknown): CustomEmoji[] {
  return entries(value).flatMap((entry) => {
    const emoji = readEmoji(entry);
    return emoji === null ? [] : [emoji];
  });
}

function groupEmojis(listed: CustomEmoji[]): Record<Id, CustomEmoji[]> {
  const grouped: Record<Id, CustomEmoji[]> = {};
  for (const emoji of listed) {
    (grouped[emoji.guild_id] ??= []).push(emoji);
  }
  return grouped;
}

function readMemberProfile(entry: unknown): GuildMemberProfile | null {
  const payload = record(entry);
  const guildId = text(payload?.guild_id);
  const userId = text(payload?.user_id);
  if (payload === null || guildId === null || userId === null) {
    return null;
  }
  const accent = payload.accent_color;
  return {
    guild_id: guildId,
    user_id: userId,
    nick: text(payload.nick),
    avatar_url: text(payload.avatar_url),
    bio: text(payload.bio),
    accent_color:
      typeof accent === "number" && Number.isInteger(accent) && accent >= 0 && accent <= 0xffffff
        ? accent
        : null,
  };
}

function indexProfiles(listed: GuildMemberProfile[]): Record<Id, GuildMemberProfile> {
  const indexed: Record<Id, GuildMemberProfile> = {};
  for (const profile of listed) {
    indexed[profile.user_id] = profile;
  }
  return indexed;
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
    mentionable: payload.mentionable !== false,
  };
}

export function readUser(entry: unknown): User | null {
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
    ...(payload.bot === true ? { bot: true } : {}),
    ...(payload.system === true ? { system: true } : {}),
    ...(payload.official === true ? { official: true } : {}),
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
  return {
    id,
    is_group: payload.is_group === true,
    name: text(payload.name),
    recipients,
    owner_id: text(payload.owner_id),
    icon_url: text(payload.icon_url),
    saved_notes: payload.saved_notes === true,
    is_encrypted: payload.is_encrypted === true,
    ...(payload.is_system_dm === true ? { is_system_dm: true } : {}),
  };
}

function readSealed(entry: unknown): api.SealedPayload | null {
  const sealed = record(entry);
  const ciphertext = text(sealed?.ciphertext);
  const nonce = text(sealed?.nonce);
  const keyId = text(sealed?.sender_key_id);
  return ciphertext === null || nonce === null || keyId === null
    ? null
    : { ciphertext, nonce, sender_key_id: keyId };
}

function count(value: unknown): number {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? Math.trunc(value) : 0;
}

function dimension(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) && value > 0 ? value : null;
}

function readAttachment(entry: unknown): Attachment | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const url = text(payload?.url);
  if (payload === null || id === null || url === null) {
    return null;
  }
  return {
    id,
    message_id: text(payload.message_id),
    filename: text(payload.filename) ?? "fichier",
    content_type: text(payload.content_type),
    size_bytes: count(payload.size_bytes),
    width: dimension(payload.width),
    height: dimension(payload.height),
    url,
    thumb_url: text(payload.thumb_url),
    duration_ms: dimension(payload.duration_ms),
    waveform: text(payload.waveform),
    spoiler: payload.spoiler === true,
    encrypted: payload.encrypted === true,
    animated: payload.animated === true,
    description: text(payload.description),
  };
}

function readAttachments(value: unknown): Attachment[] {
  const listed: Attachment[] = [];
  for (const entry of entries(value)) {
    const attachment = readAttachment(entry);
    if (attachment !== null) {
      listed.push(attachment);
    }
  }
  return listed;
}

function readUsers(value: unknown): User[] {
  const listed: User[] = [];
  for (const entry of entries(value)) {
    const user = readUser(entry);
    if (user !== null) {
      listed.push(user);
    }
  }
  return listed;
}

function readReactions(value: unknown): ReactionSummary[] {
  const listed: ReactionSummary[] = [];
  for (const entry of entries(value)) {
    const payload = record(entry);
    const emoji = text(payload?.emoji);
    if (payload !== null && emoji !== null && count(payload.count) > 0) {
      listed.push({ emoji, count: count(payload.count), me: payload.me === true });
    }
  }
  return listed;
}

function readPoll(value: unknown): Poll | undefined {
  const payload = record(value);
  const question = text(payload?.question);
  if (payload === null || question === null) {
    return undefined;
  }
  const answers = entries(payload.answers).flatMap((entry) => {
    const answer = record(entry);
    const label = text(answer?.text);
    if (answer === null || label === null || typeof answer.answer_id !== "number") {
      return [];
    }
    return [
      {
        answer_id: answer.answer_id,
        text: label,
        votes: count(answer.votes),
        me_voted: answer.me_voted === true,
      },
    ];
  });
  return {
    question,
    answers,
    allow_multiselect: payload.allow_multiselect === true,
    voters: count(payload.voters),
  };
}

function readBookmarkKey(entry: unknown): BookmarkKey | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const messageId = text(payload?.message_id);
  if (payload === null || id === null || messageId === null) {
    return null;
  }
  return { id, message_id: messageId, attachment_id: text(payload.attachment_id) };
}

function readMessage(payload: Record<string, unknown>): Message | null {
  const id = text(payload.id);
  const channelId = text(payload.channel_id);
  const authorId = text(payload.author_id);
  if (id === null || channelId === null || authorId === null) {
    return null;
  }
  return {
    id,
    channel_id: channelId,
    author_id: authorId,
    content: text(payload.content) ?? "",
    edited: payload.edited === true,
    reply_to: text(payload.reply_to),
    pinned: payload.pinned === true,
    reactions: readReactions(payload.reactions),
    attachments: readAttachments(payload.attachments),
    mentions: readUsers(payload.mentions),
    mention_roles: entries(payload.mention_roles).filter(api.isId),
    mention_everyone: payload.mention_everyone === true,
    poll: readPoll(payload.poll),
    embeds: embedsOf(payload.embeds),
    embeds_suppressed: payload.embeds_suppressed === true,
    thread_id: text(payload.thread_id) ?? undefined,
    thread: (record(payload.thread) as ThreadInfo | null) ?? undefined,
    silent: payload.silent === true,
    expires_at: typeof payload.expires_at === "number" ? payload.expires_at : undefined,
    author_bot: payload.author_bot === true || undefined,
    app: (record(payload.app) as Message["app"] | null) ?? undefined,
    ...chatExtras(payload),
  };
}

function chatExtras(payload: Record<string, unknown>): Pick<Message, "stickers" | "forwarded"> {
  const stickers = entries(payload.stickers).filter(
    (entry): entry is api.StickerItem =>
      record(entry) !== null &&
      api.isId((entry as api.StickerItem).id) &&
      typeof (entry as api.StickerItem).url === "string" &&
      (entry as api.StickerItem).url.startsWith("/api/v1/stickers/"),
  );
  const forwarded = record(payload.forwarded);
  return {
    ...(stickers.length === 0 ? {} : { stickers }),
    ...(forwarded === null || typeof forwarded.content !== "string" || !api.isId(forwarded.message_id)
      ? {}
      : { forwarded: forwarded as api.ForwardedMessage }),
  };
}

function readDmMessage(entry: unknown): DmMessage | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const dmId = text(payload?.dm_id);
  const authorId = text(payload?.author_id);
  if (payload === null || id === null || dmId === null || authorId === null) {
    return null;
  }
  const notice = readNoticeKind(payload.system_notice_kind);
  const card = readSystemCard(payload.system_card);
  return {
    id,
    dm_id: dmId,
    author_id: authorId,
    content: text(payload.content) ?? "",
    edited: payload.edited === true,
    reply_to: text(payload.reply_to),
    pinned: payload.pinned === true,
    reactions: readReactions(payload.reactions),
    attachments: readAttachments(payload.attachments),
    mentions: readUsers(payload.mentions),
    mention_roles: [],
    mention_everyone: payload.mention_everyone === true,
    poll: readPoll(payload.poll),
    embeds: embedsOf(payload.embeds),
    embeds_suppressed: payload.embeds_suppressed === true,
    silent: payload.silent === true,
    expires_at: typeof payload.expires_at === "number" ? payload.expires_at : undefined,
    encrypted: readSealed(payload.encrypted),
    ...(notice === null ? {} : { system_notice_kind: notice }),
    ...(card === null ? {} : { system_card: card }),
    ...(record(payload.app) === null ? {} : { app: record(payload.app) as DmMessage["app"] }),
    ...chatExtras(payload),
  };
}

function readSystemCard(value: unknown): api.SystemCard | null {
  const card = record(value);
  if (card === null) {
    return null;
  }
  if (card.kind === "login_alert") {
    const sessionId = text(card.session_id);
    const state = card.state === "acknowledged" || card.state === "revoked" ? card.state : "pending";
    return sessionId === null ? null : { kind: "login_alert", session_id: sessionId, state };
  }
  if (card.kind === "health_report" && record(card.report) !== null) {
    return { kind: "health_report", report: card.report as api.HealthReport };
  }
  if (card.kind === "changelog" && typeof card.version === "string") {
    return { kind: "changelog", version: card.version, previous_version: text(card.previous_version) };
  }
  return null;
}

function applySystemCard(payload: Record<string, unknown>): void {
  const messageId = text(payload.message_id);
  const card = readSystemCard(payload.card);
  if (messageId === null || card === null) {
    return;
  }
  app.update((state) => ({
    ...state,
    dmMessages: state.dmMessages.map((message) => (message.id === messageId ? { ...message, system_card: card } : message)),
  }));
}

export function adoptSystemCard(messageId: Id, card: api.SystemCard): void {
  applySystemCard({ message_id: messageId, card });
}

export function completeOnboarding(): void {
  updateSettings({ ui: { onboarding_completed: true } });
}

function readNoticeKind(value: unknown): api.SystemNoticeKind | null {
  return value === "security" || value === "announcement" || value === "moderation" || value === "export"
    ? value
    : null;
}

function readReminder(entry: unknown): api.Reminder | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const messageId = text(payload?.message_id);
  if (payload === null || id === null || messageId === null || typeof payload.remind_at !== "number") {
    return null;
  }
  const channelId = text(payload.channel_id);
  const dmId = text(payload.dm_id);
  if ((channelId === null) === (dmId === null)) {
    return null;
  }
  const preview = record(payload.preview);
  const author = text(preview?.author_id);
  return {
    id,
    guild_id: text(payload.guild_id) ?? undefined,
    channel_id: channelId ?? undefined,
    dm_id: dmId ?? undefined,
    message_id: messageId,
    note: text(payload.note) ?? undefined,
    remind_at: payload.remind_at,
    fired: payload.fired === true,
    created_at: typeof payload.created_at === "number" ? payload.created_at : 0,
    preview:
      author === null || typeof preview?.excerpt !== "string"
        ? undefined
        : { author_id: author, excerpt: preview.excerpt },
  };
}

function readReminders(value: unknown): api.Reminder[] {
  return entries(value).flatMap((entry) => {
    const reminder = readReminder(entry);
    return reminder === null ? [] : [reminder];
  });
}

function seenKey(userId: Id): string {
  return `${INBOX_SEEN_KEY}:${userId}`;
}

function recallSeen(userId: Id | undefined): number {
  const stored = userId === undefined ? null : recall(seenKey(userId));
  const parsed = stored === null ? Number.NaN : Number(stored);
  return Number.isFinite(parsed) ? parsed : 0;
}

export function adoptReminder(reminder: api.Reminder): void {
  app.update((state) => {
    const known = state.reminders.find((entry) => entry.id === reminder.id);
    const merged: api.Reminder = {
      ...reminder,
      preview: reminder.preview ?? known?.preview,
      fired: reminder.fired || known?.fired === true,
    };
    return {
      ...state,
      reminders: [...state.reminders.filter((entry) => entry.id !== reminder.id), merged],
    };
  });
}

export function forgetReminder(reminderId: Id): void {
  if (get(app).reminders.some((entry) => entry.id === reminderId)) {
    app.update((state) => ({
      ...state,
      reminders: state.reminders.filter((entry) => entry.id !== reminderId),
    }));
  }
}

export function pendingReminder(state: AppState, messageId: Id): number | null {
  let soonest: number | null = null;
  for (const reminder of state.reminders) {
    if (!reminder.fired && reminder.message_id === messageId) {
      soonest = soonest === null ? reminder.remind_at : Math.min(soonest, reminder.remind_at);
    }
  }
  return soonest;
}

export function markRemindersSeen(): void {
  const state = get(app);
  const now = nowSeconds();
  if (state.user !== null) {
    remember(seenKey(state.user.id), String(now));
  }
  app.update((current) => ({ ...current, remindersSeenAt: now }));
}

export function inboxBadge(state: AppState): number {
  return inboxCount(
    state.readStates,
    new Set(state.dms.map((channel) => channel.id)),
    state.reminders,
    state.remindersSeenAt,
  );
}

export async function jumpToReminder(reminder: api.Reminder): Promise<void> {
  if (reminder.channel_id !== undefined) {
    await revealMessage(reminder.guild_id ?? null, reminder.channel_id, reminder.message_id);
  } else if (reminder.dm_id !== undefined) {
    await revealDmMessage(reminder.dm_id, reminder.message_id);
  }
}

export function reminderSummary(state: AppState, reminder: api.Reminder): string {
  const preview = reminder.preview;
  const excerpt =
    preview === undefined
      ? "Message supprimé ou inaccessible"
      : `${displayName(findUser(state, preview.author_id), preview.author_id)} : ${
          messageExcerpt(
            state,
            {
              id: reminder.message_id,
              dm_id: reminder.dm_id ?? reminder.channel_id ?? reminder.message_id,
              author_id: preview.author_id,
              content: preview.excerpt,
              edited: false,
            },
            NOTIFICATION_EXCERPT,
          ) || "pièce jointe"
        }`;
  return reminder.note === undefined ? excerpt : `${reminder.note} — ${excerpt}`;
}

function applyReminderTriggered(payload: Record<string, unknown>): void {
  const fired = readReminder(payload);
  if (fired === null) {
    return;
  }
  adoptReminder({ ...fired, fired: true });
  const state = get(app);
  const reminder = state.reminders.find((entry) => entry.id === fired.id) ?? fired;
  if (reminderDecision(state.settings, state.selfStatus, nowSeconds()) === "silent") {
    return;
  }
  if (state.notifications.sound) {
    playFx("chat.reminder");
  }
  if (state.notifications.desktop) {
    showSystemNotification({
      title: "Rappel",
      body: reminderSummary(state, reminder),
      tag: `rcord-reminder-${reminder.id}`,
      onActivate: () => void jumpToReminder(reminder),
    });
  }
}

export async function markConversationRead(kind: ConversationKind, conversationId: Id): Promise<void> {
  app.update((state) => ({
    ...markRead(state, conversationId),
    unreadMarkerId:
      kind === "channel" && state.activeChannelId === conversationId ? null : state.unreadMarkerId,
    dmUnreadMarkerId:
      kind === "dm" && state.activeDmId === conversationId ? null : state.dmUnreadMarkerId,
  }));
  await sendAck(kind, conversationId);
}

function embedsOf(value: unknown): Embed[] {
  return Array.isArray(value) ? (value as Embed[]) : [];
}

function embedChanges(payload: Record<string, unknown>): {
  embeds?: Embed[];
  embeds_suppressed?: boolean;
} {
  return Array.isArray(payload.embeds)
    ? { embeds: embedsOf(payload.embeds), embeds_suppressed: payload.embeds_suppressed === true }
    : {};
}

function readReadState(entry: unknown): ReadState | null {
  const payload = record(entry);
  const channelId = text(payload?.channel_id);
  if (payload === null || channelId === null) {
    return null;
  }
  return {
    channel_id: channelId,
    guild_id: text(payload.guild_id),
    last_read_message_id: text(payload.last_read_message_id),
    last_message_id: text(payload.last_message_id),
    mention_count: count(payload.mention_count),
    unread_count: count(payload.unread_count),
    manual: payload.manual === true,
  };
}

function readOverwrite(payload: Record<string, unknown>): ChannelOverwrite | null {
  const channelId = text(payload.channel_id);
  const targetId = text(payload.target_id);
  const kind = payload.target_kind;
  if (channelId === null || targetId === null || (kind !== "role" && kind !== "member")) {
    return null;
  }
  return {
    channel_id: channelId,
    target_id: targetId,
    target_kind: kind,
    allow: count(payload.allow),
    deny: count(payload.deny),
  };
}

function toMark(state: ReadState): ReadMark {
  const lastReadId = state.last_read_message_id;
  return {
    guildId: state.guild_id,
    lastReadId: lastReadId === null || lastReadId === "0" ? null : lastReadId,
    lastMessageId: state.last_message_id,
    mentionCount: state.mention_count,
    unreadCount: state.unread_count,
  };
}

function indexReadStates(listed: ReadState[]): Record<Id, ReadMark> {
  const indexed: Record<Id, ReadMark> = {};
  for (const state of listed) {
    indexed[state.channel_id] = toMark(state);
  }
  return indexed;
}

async function loadReadStates(): Promise<void> {
  const listed = await api.listReadStates();
  const parsed: ReadState[] = [];
  for (const entry of entries(listed)) {
    const state = readReadState(entry);
    if (state !== null) {
      parsed.push(state);
    }
  }
  app.update((current) => ({ ...current, readStates: indexReadStates(parsed) }));
}

function scheduleReadStateRefresh(): void {
  if (readStateTimer !== null || get(app).token === null) {
    return;
  }
  readStateTimer = setTimeout(() => {
    readStateTimer = null;
    if (get(app).token !== null) {
      void loadReadStates().catch(() => undefined);
    }
  }, READ_STATE_REFRESH_MS);
}

function withoutTyping(
  typing: Record<Id, Record<Id, number>>,
  conversationId: Id,
  userId: Id,
): Record<Id, Record<Id, number>> {
  const current = typing[conversationId];
  if (current === undefined || current[userId] === undefined) {
    return typing;
  }
  const next = { ...typing };
  const remaining = { ...current };
  delete remaining[userId];
  if (Object.keys(remaining).length === 0) {
    delete next[conversationId];
  } else {
    next[conversationId] = remaining;
  }
  return next;
}

function sweepTyping(): void {
  const now = Date.now();
  app.update((state) => {
    let changed = false;
    const typing: Record<Id, Record<Id, number>> = {};
    for (const [conversationId, writers] of Object.entries(state.typing)) {
      const alive: Record<Id, number> = {};
      for (const [userId, expiry] of Object.entries(writers)) {
        if (expiry > now) {
          alive[userId] = expiry;
        } else {
          changed = true;
        }
      }
      if (Object.keys(alive).length > 0) {
        typing[conversationId] = alive;
      }
    }
    return changed ? { ...state, typing } : state;
  });
  if (typingTimer !== null && Object.keys(get(app).typing).length === 0) {
    clearInterval(typingTimer);
    typingTimer = null;
  }
}

function applyTyping(payload: Record<string, unknown>): void {
  const conversationId = text(payload.channel_id);
  const userId = text(payload.user_id);
  if (conversationId === null || userId === null || userId === get(app).user?.id) {
    return;
  }
  app.update((state) => ({
    ...state,
    typing: {
      ...state.typing,
      [conversationId]: {
        ...(state.typing[conversationId] ?? {}),
        [userId]: Date.now() + TYPING_TTL_MS,
      },
    },
  }));
  if (typingTimer === null) {
    typingTimer = setInterval(sweepTyping, TYPING_SWEEP_MS);
  }
}

function stopTimers(): void {
  attention = null;
  if (typingTimer !== null) {
    clearInterval(typingTimer);
    typingTimer = null;
  }
  if (readStateTimer !== null) {
    clearTimeout(readStateTimer);
    readStateTimer = null;
  }
  if (highlightTimer !== null) {
    clearTimeout(highlightTimer);
    highlightTimer = null;
  }
  if (timeoutTimer !== null) {
    clearTimeout(timeoutTimer);
    timeoutTimer = null;
  }
  ackFlights.clear();
  ackTargets.clear();
}

function nowSeconds(): number {
  return Math.floor(Date.now() / 1000);
}

function liveTimeouts(listed: Record<Id, number>): Record<Id, number> {
  const now = Date.now();
  const alive: Record<Id, number> = {};
  for (const [userId, until] of Object.entries(listed)) {
    if (until * 1000 > now) {
      alive[userId] = until;
    }
  }
  return alive;
}

function scheduleTimeoutSweep(): void {
  if (timeoutTimer !== null) {
    clearTimeout(timeoutTimer);
    timeoutTimer = null;
  }
  const ends = Object.values(get(app).timeouts);
  if (ends.length === 0) {
    return;
  }
  const wait = Math.max(Math.min(...ends) * 1000 - Date.now(), 0) + TIMEOUT_GRACE_MS;
  timeoutTimer = setTimeout(() => {
    timeoutTimer = null;
    app.update((state) => {
      const timeouts = liveTimeouts(state.timeouts);
      return Object.keys(timeouts).length === Object.keys(state.timeouts).length
        ? state
        : { ...state, timeouts };
    });
    scheduleTimeoutSweep();
  }, Math.min(wait, TIMER_MAX_MS));
}

export function timeoutEnd(state: AppState, userId: Id): number | null {
  const until = state.timeouts[userId];
  return until !== undefined && until * 1000 > Date.now() ? until : null;
}

export function isCloseFriend(state: AppState, userId: Id): boolean {
  return state.closeFriends.includes(userId);
}

function notificationAlert(context: NotifyContext, authorId: Id): NotifyDecision {
  const state = get(app);
  if (inLocalSet(state, "ignored", authorId)) {
    return "silent";
  }
  return notificationDecision(
    state.settings,
    state.selfStatus,
    context,
    nowSeconds(),
    isCloseFriend(state, authorId),
  );
}

let alertWatcher: ((alert: { title: string; body: string }) => void) | null = null;

export function watchAlerts(watcher: (alert: { title: string; body: string }) => void): void {
  alertWatcher = watcher;
}

function announce(
  attentive: boolean,
  decision: NotifyDecision,
  notification: { title: string; body: string; tag: string; onActivate: () => void },
  mentioned = false,
): void {
  if (attentive || decision === "silent") {
    return;
  }
  const { notifications } = get(app);
  deliverAlert(decision, notifications, playFx, notification, mentioned);
  alertWatcher?.({ title: notification.title, body: notification.body });
}

function rewound(state: AppState, conversationId: Id, mark: ReadMark): AppState {
  const readStates = { ...state.readStates, [conversationId]: mark };
  const after = (messages: ReadonlyArray<{ id: Id }>): Id | null =>
    messages.find((message) => mark.lastReadId === null || compareIds(message.id, mark.lastReadId) > 0)?.id ?? null;
  if (state.activeChannelId === conversationId) {
    const first = after(state.messages);
    return { ...state, readStates, manualUnreadId: first, unreadMarkerId: first === null ? state.unreadMarkerId : (mark.lastReadId ?? "0") };
  }
  if (state.activeDmId === conversationId) {
    const first = after(state.dmMessages);
    return { ...state, readStates, dmManualUnreadId: first, dmUnreadMarkerId: first === null ? state.dmUnreadMarkerId : (mark.lastReadId ?? "0") };
  }
  return { ...state, readStates };
}

export function setReplyPing(ping: boolean): void {
  app.update((state) => ({ ...state, replyPing: ping }));
}

function markRead(state: AppState, conversationId: Id): AppState {
  const mark = state.readStates[conversationId];
  if (mark === undefined || (!isUnread(mark) && mark.mentionCount === 0 && mark.unreadCount === 0)) {
    return state;
  }
  return {
    ...state,
    readStates: {
      ...state.readStates,
      [conversationId]: {
        ...mark,
        lastReadId: latestId(mark.lastReadId, mark.lastMessageId),
        mentionCount: 0,
        unreadCount: 0,
      },
    },
  };
}

function readOrder(left: Id | null, right: Id | null): number {
  if (left === null || right === null) {
    return Number(left !== null) - Number(right !== null);
  }
  return compareIds(left, right);
}

export function receiveReadState(payload: unknown): void {
  const acked = readReadState(payload);
  if (acked !== null) {
    mergeReadState(acked);
  }
}

function mergeReadState(acked: ReadState): void {
  if (acked.manual === true) {
    ackTargets.delete(`channel:${acked.channel_id}`);
    ackTargets.delete(`dm:${acked.channel_id}`);
  }
  app.update((current) => {
    const local = current.readStates[acked.channel_id];
    let next = toMark(acked);
    const held =
      current.manualUnreadId !== null && current.activeChannelId === acked.channel_id
        ? true
        : current.dmManualUnreadId !== null && current.activeDmId === acked.channel_id;
    if (acked.manual === true) {
      return rewound(current, acked.channel_id, next);
    }
    if (held && local !== undefined) {
      next = { ...local, lastMessageId: latestId(next.lastMessageId, local.lastMessageId) };
    } else if (local !== undefined) {
      const lastMessageId = latestId(next.lastMessageId, local.lastMessageId);
      const order = readOrder(next.lastReadId, local.lastReadId);
      if (order < 0) {
        next = { ...local, lastMessageId };
      } else {
        next.lastMessageId = lastMessageId;
        if (order === 0 && isUnread(next)) {
          next.mentionCount = Math.max(next.mentionCount, local.mentionCount);
          next.unreadCount = Math.max(next.unreadCount, local.unreadCount);
        }
      }
    }
    return { ...current, readStates: { ...current.readStates, [acked.channel_id]: next } };
  });
}

async function sendAck(kind: ConversationKind, conversationId: Id): Promise<boolean> {
  const target = get(app).readStates[conversationId]?.lastReadId ?? null;
  const post = (messageId: Id | null): Promise<ReadState> =>
    kind === "channel"
      ? api.ackChannel(conversationId, messageId)
      : api.ackDm(conversationId, messageId);
  try {
    let acked: ReadState;
    try {
      acked = await post(target);
    } catch (failure) {
      const stale =
        target !== null &&
        failure instanceof api.ApiError &&
        (failure.status === 400 || failure.status === 404);
      if (!stale) {
        throw failure;
      }
      acked = await post(null);
    }
    const state = readReadState(acked);
    if (state !== null) {
      mergeReadState(state);
    }
    return true;
  } catch (failure) {
    if (failure instanceof api.ApiError && failure.status === 401 && get(app).token !== null) {
      dropSession("Session expirée, reconnectez-vous");
    }
    return false;
  }
}

function requestAck(kind: ConversationKind, conversationId: Id): void {
  const key = `${kind}:${conversationId}`;
  const flying = ackFlights.get(key);
  if (flying !== undefined) {
    flying.again = true;
    return;
  }
  const flight = { again: false };
  ackFlights.set(key, flight);
  void sendAck(kind, conversationId).then((delivered) => {
    if (ackFlights.get(key) === flight) {
      ackFlights.delete(key);
    }
    if (!delivered) {
      ackTargets.delete(key);
    }
    if (flight.again && get(app).token !== null) {
      requestAck(kind, conversationId);
    }
  });
}

function claimAck(kind: ConversationKind, conversationId: Id, mark: ReadMark): boolean {
  const key = `${kind}:${conversationId}`;
  if (mark.lastMessageId === null) {
    return true;
  }
  if (ackTargets.get(key) === mark.lastMessageId) {
    return false;
  }
  ackTargets.set(key, mark.lastMessageId);
  return true;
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

export function voiceInput(state: AppState): InputMode {
  return inputMode(state.audio, state.settings.ui);
}

function transmitting(state: AppState): boolean {
  const { voice } = state;
  return (
    !voice.muted &&
    !voice.deafened &&
    !voice.serverMuted &&
    (!voiceInput(state).pushToTalk || voice.pttHeld)
  );
}

export function playFx(id: SoundId): boolean {
  return playEffect(id, soundLevel(id));
}

export function setSoundFx(patch: SoundPrefsPatch): void {
  const soundfx = patchSoundPrefs(get(app).soundfx, patch);
  remember(SOUND_PREFS_KEY, JSON.stringify(soundfx));
  app.update((state) => ({ ...state, soundfx }));
}

export function previewSoundFx(id: SoundId): Promise<boolean> {
  return previewSound(id, previewGain(get(app).soundfx, id));
}

function applyLocalAudio(): void {
  const state = get(app);
  const { voiceStates } = state;
  if (voiceConnection === null || rtc === null) {
    return;
  }
  rtc.setMicrophoneEnabled(voiceConnection, transmitting(state));
  rtc.setVoiceActivation(voiceConnection, activationOf(state));
  const { voice } = state;
  rtc.setPlaybackEnabled(voiceConnection, !voice.deafened && !voice.serverDeafened);
  if (voiceConnection.mode !== "p2p") {
    return;
  }
  for (const userId of rtc.voicePeerIds(voiceConnection)) {
    rtc.setPeerSilenced(voiceConnection, userId, voiceStates[userId]?.serverMuted === true);
  }
}

function activationOf(state: AppState): VoiceActivation {
  const mode = voiceInput(state);
  return { enabled: mode.gate, threshold: mode.threshold, automatic: mode.auto };
}

function setSending(epoch: number, sending: boolean): void {
  if (epoch !== voiceEpoch || get(app).voice.sending === sending) {
    return;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, sending } }));
}

function syncVoiceFlags(): void {
  const { voice, screenSharing, cameraOn } = get(app);
  if (voice.connected && voice.channelId !== null) {
    gateway?.sendVoiceState(voice.guildId, voice.channelId, {
      muted: voice.muted,
      deafened: voice.deafened,
      streaming: screenSharing,
      video: cameraOn,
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
  const state = get(app);
  const { user, voice } = state;
  if (user === null) {
    return;
  }
  const audible = speaking && voice.connected && transmitting(state);
  setSpeaking(user.id, audible);
  gateway?.sendSpeaking(audible);
}

function speechThreshold(): number {
  const state = get(app);
  const mode = voiceInput(state);
  const wanted =
    voiceConnection !== null && rtc !== null && mode.gate ? rtc.voiceSensitivity(voiceConnection) : mode.threshold;
  return wanted / Math.max(gainOf(state.audio.inputVolume), 0.05);
}

function setPushToTalkHeld(held: boolean): void {
  if (get(app).voice.pttHeld === held) {
    return;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, pttHeld: held } }));
  applyLocalAudio();
  if (!held) {
    reportOwnSpeech(false);
  }
}

function ensurePushToTalk(): void {
  if (pushToTalk !== null || typeof window === "undefined") {
    return;
  }
  pushToTalk = installPushToTalk({
    enabled: () => {
      const state = get(app);
      return voiceInput(state).pushToTalk && state.voice.connected;
    },
    key: () => get(app).settings.ui.ptt_key,
    releaseMs: () => get(app).settings.ui.ptt_release_ms,
    onChange: setPushToTalkHeld,
    sound: (cue) => {
      playFx(cue === "ptt_on" ? "voice.ptt_on" : "voice.ptt_off");
    },
  });
}

function removePushToTalk(): void {
  pushToTalk?.uninstall();
  pushToTalk = null;
}

function paletteChannel(channel: Channel): PaletteChannel {
  return { id: channel.id, guild_id: channel.guild_id, name: channel.name, kind: channel.kind };
}

function indexChannels(guildId: Id, channels: Channel[]): void {
  const texts = channels.filter((channel) => channel.kind === "text").map(paletteChannel);
  app.update((state) => ({
    ...state,
    channelIndex: [...state.channelIndex.filter((entry) => entry.guild_id !== guildId), ...texts],
  }));
}

function indexChannel(channel: Channel): void {
  app.update((state) => {
    const others = state.channelIndex.filter((entry) => entry.id !== channel.id);
    return {
      ...state,
      channelIndex: channel.kind === "text" ? [...others, paletteChannel(channel)] : others,
    };
  });
}

function unindex(keep: (entry: PaletteChannel) => boolean): void {
  app.update((state) => {
    const channelIndex = state.channelIndex.filter(keep);
    return channelIndex.length === state.channelIndex.length ? state : { ...state, channelIndex };
  });
}

function trackChannelIndex(event: string, payload: Record<string, unknown>): void {
  if (event === "CHANNEL_CREATE" || event === "CHANNEL_UPDATE") {
    const channel = readChannel(payload);
    if (channel !== null) {
      indexChannel(channel);
    }
  } else if (event === "CHANNEL_DELETE") {
    const channelId = text(payload.id);
    if (channelId !== null) {
      unindex((entry) => entry.id !== channelId);
    }
  } else if (event === "GUILD_DELETE") {
    const guildId = text(payload.id);
    if (guildId !== null) {
      unindex((entry) => entry.guild_id !== guildId);
    }
  } else if (event === "GUILD_CREATE") {
    const guildId = text(record(payload.guild)?.id);
    if (guildId !== null) {
      const channels = entries(payload.channels).flatMap((entry) => {
        const channel = readChannel(record(entry) ?? {});
        return channel === null ? [] : [channel];
      });
      indexChannels(guildId, channels);
    }
  }
}

function scheduleSettingsClock(settings: UserSettings): void {
  if (settingsClockTimer !== null) {
    clearTimeout(settingsClockTimer);
    settingsClockTimer = null;
  }
  const now = nowSeconds();
  const next = nextMuteExpiry(settings, now);
  if (next === null) {
    return;
  }
  const wait = Math.min((next - now) * 1000 + TIMEOUT_GRACE_MS, TIMER_MAX_MS);
  settingsClockTimer = setTimeout(() => {
    settingsClockTimer = null;
    app.update((state) => ({ ...state, settingsClock: nowSeconds() }));
    scheduleSettingsClock(get(app).settings);
  }, wait);
}

let volumesDirty = false;
let volumeTimer: ReturnType<typeof setTimeout> | null = null;

function adoptVolumes(remote: Record<Id, number> | undefined): void {
  if (volumesDirty || remote === undefined) {
    return;
  }
  const next = readUserVolumes(remote);
  const current = get(app).userVolumes;
  if (sameVolumes(current, next)) {
    return;
  }
  remember(VOLUMES_KEY, JSON.stringify(next));
  app.update((state) => ({ ...state, userVolumes: next }));
  if (voiceConnection !== null && rtc !== null) {
    for (const userId of changedVolumeUsers(current, next)) {
      rtc.setPeerVolume(voiceConnection, userId, (next[userId] ?? 100) / 100);
    }
  }
}

function scheduleVolumeSync(): void {
  volumesDirty = true;
  remember(VOLUMES_OWNER_KEY, get(app).user?.id ?? "");
  if (volumeTimer !== null) {
    clearTimeout(volumeTimer);
  }
  volumeTimer = setTimeout(() => {
    volumeTimer = null;
    volumesDirty = false;
    if (get(app).user !== null) {
      updateSettings({ ui: { user_volumes: get(app).userVolumes } });
    }
  }, VOLUME_SYNC_DELAY_MS);
}

function showSettings(settings: UserSettings): void {
  if (get(app).user === null) {
    return;
  }
  const before = get(app).settings;
  adoptVolumes(settings.ui.user_volumes);
  app.update((state) => ({ ...state, settings, settingsClock: nowSeconds() }));
  const scale = settings.ui.font_scale;
  setAppearance({
    theme: settings.ui.theme,
    fontScale: isFontScale(scale) ? scale : undefined,
    accent: settings.ui.accent_color ?? null,
  });
  if (!voiceInput(get(app)).pushToTalk || settings.ui.ptt_key !== before.ui.ptt_key) {
    pushToTalk?.release();
  }
  applyLocalAudio();
  scheduleSettingsClock(settings);
}

function receiveSettings(settings: UserSettings | null, fromReady: boolean): void {
  if (settings === null || get(app).user === null) {
    return;
  }
  settingsConfirmed = settings;
  if (settingsInFlight || settingsQueued !== null) {
    return;
  }
  const chosenMotion = settings.ui.avatar_motion ?? null;
  if (chosenMotion !== null) {
    adoptAvatarMotion(chosenMotion);
  }
  const owner = get(app).user?.id ?? "";
  const syncedKey = `${VOLUMES_KEY}.synced:${owner}`;
  const merged = fromReady
    ? volumesAtReady(get(app).userVolumes, settings.ui.user_volumes ?? {}, {
        userId: owner,
        synced: recall(syncedKey) === "1",
        owner: recall(VOLUMES_OWNER_KEY),
      })
    : null;
  if (fromReady) {
    remember(syncedKey, "1");
    remember(VOLUMES_OWNER_KEY, owner);
  }
  const uploaded = {
    ...(merged?.upload === true ? { user_volumes: merged.volumes } : {}),
    ...(fromReady && chosenMotion === null && get(motion).pref === "always" ? { avatar_motion: "always" as const } : {}),
  };
  if (fromReady && settings.ui.updated_at === null) {
    const local = get(appearance);
    if (
      local.theme !== DEFAULT_UI.theme ||
      local.fontScale !== DEFAULT_UI.font_scale ||
      local.accent !== null
    ) {
      app.update((state) => ({ ...state, settings }));
      updateSettings({
        ui: { theme: local.theme, font_scale: local.fontScale, accent_color: local.accent, ...uploaded },
      });
      return;
    }
  }
  if (Object.keys(uploaded).length > 0) {
    app.update((state) => ({ ...state, settings }));
    updateSettings({ ui: uploaded });
    return;
  }
  if (!sameSettings(settings, get(app).settings) || fromReady) {
    showSettings(settings);
  }
}

function settingsFailure(failure: unknown): string {
  return explain(failure, {
    400: "Préférence refusée par le serveur : valeur hors des limites",
    403: "Réglage refusé : vous n'avez pas accès à ce salon",
    404: "Réglage refusé : serveur ou salon introuvable",
    422: "Préférence refusée par le serveur : valeur inconnue",
    429: "Trop de modifications des préférences, réessayez dans une minute",
  });
}

async function sendSettings(patch: UserSettingsPatch): Promise<void> {
  settingsInFlight = true;
  try {
    const saved = readSettings(await api.updateUserSettings(patch));
    if (saved !== null) {
      settingsConfirmed = saved;
    }
  } catch (failure) {
    settingsInFlight = false;
    settingsQueued = null;
    if (!sessionExpired(failure)) {
      app.update((state) => ({ ...state, error: settingsFailure(failure) }));
      showSettings(settingsConfirmed);
    }
    return;
  }
  const queued = settingsQueued;
  settingsQueued = null;
  if (queued !== null) {
    await sendSettings(queued);
    return;
  }
  settingsInFlight = false;
  if (get(app).user !== null && !sameSettings(settingsConfirmed, get(app).settings)) {
    showSettings(settingsConfirmed);
  }
}

export function chooseAvatarMotion(pref: AvatarMotion): void {
  setAvatarMotion(pref);
  if (get(app).user !== null) {
    updateSettings({ ui: { avatar_motion: pref } });
  }
}

export function updateSettings(patch: UserSettingsPatch): void {
  if (get(app).user === null) {
    return;
  }
  showSettings(applyPatch(get(app).settings, patch));
  if (settingsInFlight) {
    settingsQueued = settingsQueued === null ? patch : mergePatches(settingsQueued, patch);
    return;
  }
  void sendSettings(patch);
}

function channelGuild(state: AppState, channelId: Id): Id | null {
  return (
    state.channels.find((entry) => entry.id === channelId)?.guild_id ??
    state.channelIndex.find((entry) => entry.id === channelId)?.guild_id ??
    null
  );
}

export function notificationTarget(
  scope: NotificationScope,
  scopeId: Id | null,
): { scope: NotificationScope; scope_id: Id | null } {
  return { scope, scope_id: scope === "global" ? null : scopeId };
}

export function notificationSetting(
  state: AppState,
  scope: NotificationScope,
  scopeId: Id | null,
): NotificationSetting | null {
  return findSetting(state.settings, scope, notificationTarget(scope, scopeId).scope_id);
}

export function inheritedNotificationLevel(
  state: AppState,
  scope: NotificationScope,
  scopeId: Id | null,
): Inherited {
  const guildId = scope === "channel" && scopeId !== null ? channelGuild(state, scopeId) : null;
  return inheritedLevel(state.settings, scope, guildId);
}

export function scopeMuted(state: AppState, scope: NotificationScope, scopeId: Id | null): boolean {
  return isMuted(notificationSetting(state, scope, scopeId), state.settingsClock);
}

function changeNotification(
  scope: NotificationScope,
  scopeId: Id | null,
  change: Partial<Pick<NotificationSetting, "level" | "muted_until" | "suppress_everyone">>,
): void {
  const state = get(app);
  const target = notificationTarget(scope, scopeId);
  if (target.scope !== "global" && target.scope_id === null) {
    return;
  }
  const current = findSetting(state.settings, target.scope, target.scope_id);
  const inherited = inheritedNotificationLevel(state, scope, scopeId);
  const base: NotificationSetting = current ?? {
    ...target,
    level: inherited.level,
    muted_until: null,
    suppress_everyone: inherited.suppress,
  };
  updateSettings({ notifications: [{ ...base, ...change, ...target }] });
}

export function setNotificationLevel(
  scope: NotificationScope,
  scopeId: Id | null,
  level: NotificationLevel | "default",
): void {
  const target = notificationTarget(scope, scopeId);
  if (level !== "default") {
    changeNotification(scope, scopeId, { level });
    return;
  }
  if (findSetting(get(app).settings, target.scope, target.scope_id) !== null) {
    updateSettings({ reset: [target] });
  }
}

export function muteNotifications(scope: NotificationScope, scopeId: Id | null, choice: string): void {
  const picked = MUTE_CHOICES.find((entry) => entry.id === choice);
  if (picked !== undefined) {
    changeNotification(scope, scopeId, { muted_until: muteEnd(picked, nowSeconds()) });
  }
}

export function unmuteNotifications(scope: NotificationScope, scopeId: Id | null): void {
  if (notificationSetting(get(app), scope, scopeId) !== null) {
    changeNotification(scope, scopeId, { muted_until: null });
  }
}

export function setSuppressEveryone(
  scope: NotificationScope,
  scopeId: Id | null,
  suppress: boolean,
): void {
  changeNotification(scope, scopeId, { suppress_everyone: suppress });
}

export function chooseAppearance(change: {
  theme?: ThemeName;
  fontScale?: number;
  accent?: number | null;
}): void {
  if (get(app).user === null) {
    setAppearance({
      theme: change.theme,
      fontScale: isFontScale(change.fontScale) ? change.fontScale : undefined,
      accent: change.accent,
    });
    return;
  }
  const ui: api.UiSettingsPatch = {};
  if (change.theme !== undefined && change.theme !== get(app).settings.ui.theme) {
    ui.theme = change.theme;
  }
  if (change.accent !== undefined && change.accent !== (get(app).settings.ui.accent_color ?? null)) {
    ui.accent_color = change.accent;
  }
  if (
    isFontScale(change.fontScale) &&
    change.fontScale !== get(app).settings.ui.font_scale
  ) {
    ui.font_scale = change.fontScale;
  }
  if (Object.keys(ui).length > 0) {
    updateSettings({ ui });
  }
}

export function setPresenceStatus(status: PresenceStatus): void {
  const user = get(app).user;
  if (user === null || get(app).selfStatus === status) {
    return;
  }
  app.update((state) => ({
    ...state,
    selfStatus: status,
    presences: { ...state.presences, [user.id]: status },
  }));
  pendingPresence = gateway?.sendPresence(status) === true ? null : status;
}

function applyReady(payload: Record<string, unknown>): void {
  const presences: Record<Id, PresenceStatus> = {};
  const rich: Record<Id, RichPresence> = {};
  for (const entry of entries(payload.presences)) {
    const parsed = readPresence(entry);
    if (parsed !== null) {
      presences[parsed[0]] = parsed[1];
      rich[parsed[0]] = readRich(record(entry));
    }
  }
  const voiceStates = readVoiceStates(payload.voice_states, true);
  const calls = readCalls(payload.calls);
  const self = record(payload.user);
  const isInstanceAdmin = self?.is_instance_admin === true;
  const announced = isPresenceChoice(self?.status) ? self.status : "online";
  const chosen = pendingPresence ?? announced;
  const channelIndex = entries(payload.channels).flatMap((entry) => {
    const channel = readChannel(record(entry) ?? {});
    return channel === null || channel.kind !== "text" ? [] : [paletteChannel(channel)];
  });
  const emojis = groupEmojis(readEmojis(payload.emojis));
  const bookmarkKeys = entries(payload.bookmarks).flatMap((entry) => {
    const key = readBookmarkKey(entry);
    return key === null ? [] : [key];
  });
  const closeFriends = readCloseFriends(payload.close_friends);
  const reminders = readReminders(payload.reminders);
  const remindersSeenAt = recallSeen(get(app).user?.id);
  silenceUntilSettled();
  app.update((state) => {
    const merged = { ...presences };
    for (const relation of state.relationships) {
      const known = state.presences[relation.user.id];
      if (relation.kind === "friend" && known !== undefined && merged[relation.user.id] === undefined) {
        merged[relation.user.id] = known;
      }
    }
    if (state.user !== null) {
      merged[state.user.id] = chosen;
      rich[state.user.id] = readRich(self === null ? null : { ...self, status: "online" });
    }
    return {
      ...state,
      presences: merged,
      rich,
      voiceStates,
      calls,
      speaking: {},
      whisper: NO_WHISPER,
      typing: {},
      isInstanceAdmin,
      selfStatus: chosen,
      channelIndex,
      emojis,
      bookmarkKeys,
      closeFriends,
      reminders,
      remindersSeenAt,
      hiddenMutedGuilds: readIds(payload.hidden_muted_guilds),
      screeningPending: readIds(payload.screening_pending),
    };
  });
  if (pendingPresence !== null && gateway?.sendPresence(pendingPresence)) {
    pendingPresence = null;
  }
  void import("./channelLive").then((live) => live.attachChannelLive());
  resendActivities();
  const settings = readSettings(payload.settings);
  if (settings === null) {
    void api
      .getUserSettings()
      .then((fetched) => receiveSettings(readSettings(fetched), true))
      .catch(() => undefined);
  } else {
    receiveSettings(settings, true);
  }
  if (!Array.isArray(payload.read_states)) {
    scheduleReadStateRefresh();
    return;
  }
  const listed: ReadState[] = [];
  for (const entry of payload.read_states) {
    const parsed = readReadState(entry);
    if (parsed !== null) {
      listed.push(parsed);
    }
  }
  ackTargets.clear();
  app.update((state) => ({ ...state, readStates: indexReadStates(listed) }));
}

function announceStream(previous: VoicePresence | undefined, presence: VoicePresence | null): void {
  if (previous === undefined || presence === null || previous.channelId !== presence.channelId) {
    return;
  }
  if (!previous.streaming && presence.streaming) {
    playFx("stream.start");
  } else if (previous.streaming && !presence.streaming) {
    playFx("stream.stop");
  }
}

function applyVoiceState(payload: Record<string, unknown>): void {
  const parsed = readVoiceState(payload);
  if (parsed === null) {
    return;
  }
  const { userId } = parsed;
  const previous = get(app).voiceStates[userId];
  const stamped =
    parsed.presence !== null && parsed.presence.since === null
      ? { ...parsed.presence, since: rememberedSince(get(app), userId, parsed.presence) }
      : parsed.presence;
  const seatGuild = text(payload.guild_id);
  const seated = payload.bot === true && seatGuild !== null;
  const presence = seated ? seatBot(userId, seatGuild, stamped) : stamped;
  app.update((state) => {
    const voiceStates = { ...state.voiceStates };
    const speaking = { ...state.speaking };
    if (presence === null) {
      delete voiceStates[userId];
      delete speaking[userId];
    } else {
      voiceStates[userId] = presence;
      if (presence.muted || presence.serverMuted) {
        delete speaking[userId];
      }
    }
    return { ...state, voiceStates, speaking };
  });
  const { user } = get(app);
  pruneWatching(userId, presence);
  const revoked =
    userId === user?.id &&
    !rejoining &&
    previous !== undefined &&
    presence !== null &&
    presence.channelId === previous.channelId;
  if (revoked) {
    const { screenSharing, cameraOn } = get(app);
    if (screenSharing && previous.streaming && !presence.streaming) {
      void endScreenShare(false);
    }
    if (cameraOn && previous.video && !presence.video) {
      void endCamera(false);
    }
  }
  if (voiceConnection === null || voiceTarget === null || rtc === null) {
    return;
  }
  const here = presence !== null && presence.channelId === voiceTarget.channelId;
  const arrived = here && previous?.channelId !== voiceTarget.channelId;
  if (userId !== user?.id) {
    const current = get(app);
    const others = voiceTarget.guildId === null ? callOthers(current, current.calls[voiceTarget.channelId]) : 2;
    if (here) {
      if (arrived || voiceConnection.mode === "sfu") {
        rtc.addVoiceParticipant(voiceConnection, userId, presence.bot === true);
      }
      applyLocalAudio();
      if (arrived && others >= 2) {
        playFx("voice.join_other");
      } else if (!arrived) {
        announceStream(previous, presence);
      }
    } else {
      rtc.removeVoicePeer(voiceConnection, userId);
      if (previous?.channelId === voiceTarget.channelId && others >= 1) {
        playFx("voice.leave_other");
      }
    }
    return;
  }
  if (voiceStale) {
    return;
  }
  if (presence === null) {
    if (previous !== undefined && previous.channelId !== voiceTarget.channelId) {
      return;
    }
    resetVoice();
    app.update((state) => ({ ...state, voice: idleVoice() }));
    playFx("voice.disconnected");
    return;
  }
  if (!here && spawnedFor(presence.channelId, voiceTarget.channelId)) {
    voiceTarget = { guildId: presence.guildId, channelId: presence.channelId };
  } else if (!here) {
    const { muted, deafened } = get(app).voice;
    movedAt = Date.now();
    playFx("voice.moved");
    void run(() => enterVoice(presence.guildId, presence.channelId, { muted, deafened }));
    return;
  }
  app.update((state) => ({
    ...state,
    voice: {
      ...state.voice,
      serverMuted: presence.serverMuted,
      serverDeafened: presence.serverDeafened,
      suppressed: presence.suppressed === true,
    },
  }));
  applyLocalAudio();
  if (presence.serverMuted) {
    reportOwnSpeech(false);
  }
  if (!rejoining) {
    announceStream(previous, presence);
  }
}

function spawnedFor(channelId: Id, requested: Id): boolean {
  const { channels, user } = get(app);
  const spawned = channels.find((entry) => entry.id === channelId);
  const generator = channels.find((entry) => entry.id === requested);
  return (
    generator?.is_temp_voice_generator === true &&
    (spawned === undefined || spawned.temp_voice_owner_id === user?.id)
  );
}

function applyVoiceMode(payload: Record<string, unknown>): void {
  const channelId = text(payload.channel_id);
  const mode = payload.mode === "sfu" || payload.mode === "p2p" ? payload.mode : null;
  const target = voiceTarget;
  if (mode === null || target === null || channelId !== target.channelId) {
    return;
  }
  if (voiceConnection === null || voiceConnection.mode === mode) {
    return;
  }
  const { muted, deafened } = get(app).voice;
  void run(() => enterVoice(target.guildId, target.channelId, { muted, deafened }));
}

function setLinkStatus(epoch: number, status: PeerStatus): void {
  if (epoch !== voiceEpoch) {
    return;
  }
  if (status === "connected") {
    voiceRecoveries = 0;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, link: status } }));
}

function setTransport(epoch: number, report: TransportReport): void {
  if (epoch !== voiceEpoch) {
    return;
  }
  app.update((state) => ({ ...state, voice: { ...state.voice, ...report } }));
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return;
  }
  const { watching } = get(app);
  const routed = watching.map((entry) => {
    const stream = media.watchedStream(connection, entry.userId, entry.source);
    return stream === entry.stream ? entry : { ...entry, stream };
  });
  if (routed.some((entry, index) => entry !== watching[index])) {
    app.update((state) => ({ ...state, watching: routed }));
  }
}

function recoverVoice(epoch: number, failure: unknown): void {
  const target = voiceTarget;
  if (epoch !== voiceEpoch || target === null) {
    return;
  }
  if (voiceConnection !== null && rtc !== null && rtc.fallBackToRelay(voiceConnection)) {
    voiceRecoveries = 0;
    return;
  }
  const { muted, deafened } = get(app).voice;
  voiceRecoveries += 1;
  if (voiceRecoveries > VOICE_RECOVERY_LIMIT) {
    voiceRecoveries = 0;
    resetVoice();
    app.update((state) => ({
      ...state,
      voice: idleVoice(),
      error: `Relais vocal indisponible : ${describe(failure)}`,
    }));
    void api.leaveVoice().catch(() => undefined);
    return;
  }
  void run(() => enterVoice(target.guildId, target.channelId, { muted, deafened }));
}

function startQualityPolling(epoch: number): void {
  stopQualityPolling();
  qualityTimer = setInterval(() => {
    const connection = voiceConnection;
    const media = rtc;
    if (connection === null || media === null || epoch !== voiceEpoch) {
      return;
    }
    void media
      .readQuality(connection)
      .then((quality) => {
        if (epoch === voiceEpoch) {
          app.update((state) => ({ ...state, voice: { ...state.voice, quality } }));
        }
      })
      .catch(() => undefined);
  }, QUALITY_POLL_MS);
}

function applyVoiceSignal(payload: Record<string, unknown>): void {
  const userId = text(payload.user_id);
  const signal = readSignal(payload);
  const channelId = text(payload.channel_id);
  if (userId === null || signal === null || channelId !== voiceTarget?.channelId) {
    return;
  }
  if (pendingSignals !== null) {
    pendingSignals.push([userId, signal]);
  } else if (voiceConnection !== null && rtc !== null) {
    void rtc.handleVoiceSignal(voiceConnection, userId, signal);
  }
}

function applyWhisper(payload: Record<string, unknown>): void {
  const before = get(app).whisper;
  const next = whisperAfter(before, payload, get(app).user?.id ?? null);
  app.update((state) => ({ ...state, whisper: next }));
  if (voiceConnection !== null && rtc !== null) {
    rtc.setWhisperTargets(voiceConnection, next.targets);
  }
  if (next.from.length > before.from.length) {
    playFx("voice.whisper");
  }
}

export async function setWhisper(targets: Id[]): Promise<void> {
  whisperWanted = targets;
  const epoch = voiceEpoch;
  const sent = whisperQueue.then(() => run(() => api.setVoiceStream({ whisper_targets: targets })));
  whisperQueue = sent;
  const confirmed = await sent;
  if (confirmed !== undefined && epoch === voiceEpoch) {
    app.update((state) => ({ ...state, whisper: { ...state.whisper, targets } }));
    if (voiceConnection !== null && rtc !== null) {
      rtc.setWhisperTargets(voiceConnection, targets);
    }
  }
  if (whisperWanted === targets) {
    whisperWanted = null;
  }
}

export function toggleWhisper(userId: Id): void {
  void setWhisper(toggledTarget(whisperWanted ?? get(app).whisper.targets, userId));
}

function applyVoiceSpeaking(payload: Record<string, unknown>): void {
  const userId = text(payload.user_id);
  if (userId === null || userId === get(app).user?.id) {
    return;
  }
  setSpeaking(userId, payload.speaking === true);
}

function callOthers(state: AppState, call: DmCallState | undefined): number {
  const self = state.user?.id;
  return call === undefined ? 0 : call.participants.filter((member) => member.userId !== self).length;
}

function applyCall(payload: Record<string, unknown>, fresh: boolean): void {
  const call = readCall(payload);
  if (call === null) {
    return;
  }
  const before = get(app);
  const alone = inDmCall(before, call.dmId) && callOthers(before, before.calls[call.dmId]) === 0;
  app.update((state) => ({
    ...state,
    calls: { ...state.calls, [call.dmId]: call },
    callNotice: state.callNotice?.dmId === call.dmId ? null : state.callNotice,
  }));
  learnDm(call.dmId);
  const state = get(app);
  if (alone && inDmCall(state, call.dmId) && callOthers(state, call) > 0) {
    playFx("call.connected");
  }
  const self = state.user?.id;
  if (!fresh || self === undefined || !call.ringing.includes(self)) {
    return;
  }
  if (callAlert(state, call.callerId) === "silent" || !state.notifications.desktop || windowIsActive()) {
    return;
  }
  const caller = displayName(findUser(state, call.callerId), call.callerId);
  showSystemNotification({
    title: `Appel de ${caller}`,
    body: "Ouvrez la conversation pour répondre",
    tag: `call-${call.dmId}`,
    onActivate: () => void selectDm(call.dmId),
  });
}

function learnDm(dmId: Id): void {
  if (get(app).dms.some((entry) => entry.id === dmId)) {
    return;
  }
  void api
    .getDm(dmId)
    .then((value) => {
      const channel = readDmChannel(value);
      if (channel === null) {
        return;
      }
      app.update((state) =>
        state.dms.some((entry) => entry.id === channel.id)
          ? state
          : { ...state, dms: [channel, ...state.dms] },
      );
    })
    .catch(() => undefined);
}

function applyCallEnded(payload: Record<string, unknown>): void {
  const dmId = text(payload.dm_id);
  if (dmId === null) {
    return;
  }
  const reason = isCallEndReason(payload.reason) ? payload.reason : "left";
  const before = get(app);
  if (inDmCall(before, dmId) && callOthers(before, before.calls[dmId]) > 0) {
    playFx("call.ended");
  }
  app.update((state) => {
    const calls = { ...state.calls };
    const ended = calls[dmId];
    delete calls[dmId];
    const self = state.user?.id;
    const concerned =
      ended !== undefined &&
      self !== undefined &&
      (ended.callerId === self ||
        ended.ringing.includes(self) ||
        ended.participants.some((member) => member.userId === self));
    return { ...state, calls, callNotice: concerned ? { dmId, reason } : state.callNotice };
  });
}

function callAlert(state: AppState, callerId: Id): NotifyDecision {
  return notificationDecision(
    state.settings,
    state.selfStatus,
    { kind: "dm" },
    nowSeconds(),
    isCloseFriend(state, callerId),
  );
}

export function audibleRingingCalls(state: AppState): Array<DmCallState & { alert: NotifyDecision }> {
  if (!state.notifications.sound) {
    return [];
  }
  return ringingCalls(state).flatMap((call) => {
    const alert = callAlert(state, call.callerId);
    return alert === "silent" ? [] : [{ ...call, alert }];
  });
}

export function outgoingCalls(state: AppState): DmCallState[] {
  const self = state.user?.id;
  if (self === undefined || state.gatewayStatus !== "online") {
    return [];
  }
  return Object.values(state.calls).filter(
    (call) =>
      inDmCall(state, call.dmId) &&
      call.ringing.length > 0 &&
      !call.participants.some((member) => member.userId !== self),
  );
}

export function inDmCall(state: AppState, dmId: Id): boolean {
  return state.voice.connected && state.voice.guildId === null && state.voice.channelId === dmId;
}

export function ringingCalls(state: AppState): DmCallState[] {
  const self = state.user?.id;
  if (self === undefined || state.gatewayStatus !== "online") {
    return [];
  }
  return Object.values(state.calls).filter(
    (call) => call.ringing.includes(self) && !inDmCall(state, call.dmId),
  );
}

export function ringtoneAudible(state: AppState, dmId: Id): boolean {
  return (
    soundGain(state.soundfx, "call.incoming", { othersSpeaking: false, hour: 12 }) > 0 &&
    audibleRingingCalls(state).some((call) => call.dmId === dmId)
  );
}

export async function joinDmCall(dmId: Id, video: boolean): Promise<boolean> {
  if (!inDmCall(get(app), dmId)) {
    let joined: boolean;
    try {
      await enterVoice(null, dmId, { muted: false, deafened: false });
      joined = inDmCall(get(app), dmId);
    } catch (failure) {
      const direct = get(app).dms.find((entry) => entry.id === dmId)?.is_group === false;
      if (direct && failure instanceof api.ApiError && failure.status === 403) {
        explainWithNotice("call", dmId, failure);
      } else if (!sessionExpired(failure)) {
        app.update((state) => ({ ...state, error: describe(failure) }));
      }
      return false;
    }
    if (!joined) {
      return false;
    }
  }
  if (video) {
    return startCamera();
  }
  return true;
}

export async function ringDmCall(dmId: Id): Promise<boolean> {
  const outcome = await run(async () => {
    await api.ringDmCall(dmId);
    return true;
  });
  return outcome === true;
}

export async function declineDmCall(dmId: Id): Promise<void> {
  const self = get(app).user?.id;
  if (self === undefined) {
    return;
  }
  app.update((state) => {
    const call = state.calls[dmId];
    if (call === undefined) {
      return state;
    }
    const ringing = call.ringing.filter((userId) => userId !== self);
    return { ...state, calls: { ...state.calls, [dmId]: { ...call, ringing } } };
  });
  await api.declineDmCall(dmId).catch(() => undefined);
}

export function dismissCallNotice(): void {
  app.update((state) => ({ ...state, callNotice: null }));
}

function restoreVoice(): void {
  const { guildId, channelId, muted, deafened } = get(app).voice;
  if (!voiceStale || channelId === null) {
    return;
  }
  voiceStale = false;
  void run(() => enterVoice(guildId, channelId, { muted, deafened, restoring: true }));
}

function volumeGains(volumes: Record<Id, number>): Record<Id, number> {
  const gains: Record<Id, number> = {};
  for (const [userId, percent] of Object.entries(volumes)) {
    gains[userId] = percent / 100;
  }
  return gains;
}

async function enterVoice(guildId: Id | null, channelId: Id, flags: VoiceFlags): Promise<void> {
  const restoring = flags.restoring === true;
  voiceEpoch += 1;
  const epoch = voiceEpoch;
  whisperWanted = null;
  app.update((state) => ({ ...state, whisper: NO_WHISPER }));
  const previousTarget = voiceTarget;
  const previousSignals = pendingSignals;
  voiceTarget = { guildId, channelId };
  pendingSignals = previousTarget?.channelId === channelId ? (previousSignals ?? []) : [];
  rejoining = screenCapture !== null || cameraCapture !== null;
  const relayLoading = loadRelay();
  let media: RtcModule;
  let server: api.VoiceServer;
  try {
    media = await loadRtc();
    if (epoch !== voiceEpoch) {
      return;
    }
    server = await api.joinVoice(guildId, channelId);
  } catch (failure) {
    if (epoch === voiceEpoch) {
      voiceTarget = previousTarget;
      pendingSignals = previousSignals;
      rejoining = false;
    }
    throw failure;
  }
  if (epoch !== voiceEpoch) {
    return;
  }
  voiceTarget = { guildId, channelId: server.channel_id };
  const relayCode = await relayLoading;
  if (epoch !== voiceEpoch) {
    return;
  }
  closeVoice();
  const relay = relayFor(relayCode, server.channel_id);
  app.update((state) => {
    const voiceStates = { ...state.voiceStates };
    for (const userId of server.participants) {
      voiceStates[userId] = voiceStates[userId] ?? {
        guildId: server.guild_id,
        channelId: server.channel_id,
        muted: false,
        deafened: false,
        serverMuted: false,
        serverDeafened: false,
        streaming: false,
        video: false,
        since: null,
      };
    }
    return {
      ...state,
      voiceStates,
      voice: { ...idleVoice(), ...flags, mode: server.mode, canStream: state.voice.canStream },
    };
  });
  const joiningState = get(app);
  const { userVolumes, audioInputId, audioOutputId, user } = joiningState;
  const ownPresence = user === null ? undefined : joiningState.voiceStates[user.id];
  const joiningMode = voiceInput(joiningState);
  let connection: VoiceConnection;
  try {
    connection = await media.joinVoice({
      mode: server.mode,
      selfId: user?.id ?? "0",
      token: server.token,
      iceServers: server.ice_servers,
      turn: server.turn,
      participants: server.participants,
      volumes: volumeGains(userVolumes),
      inputDeviceId: audioInputId,
      outputDeviceId: audioOutputId,
      microphoneEnabled:
        !flags.muted &&
        !flags.deafened &&
        ownPresence?.serverMuted !== true &&
        !joiningMode.pushToTalk,
      playbackEnabled: !flags.deafened && ownPresence?.serverDeafened !== true,
      voiceActivation: activationOf(joiningState),
      processing: joiningMode.processing,
      inputGain: gainOf(joiningState.audio.inputVolume),
      outputGain: gainOf(joiningState.audio.outputVolume),
      streamVolumes: volumeGains(joiningState.streamVolumes),
      relay,
      sendSignal,
      onPeerStatus: setPeerStatus,
      onLinkStatus: (status) => setLinkStatus(epoch, status),
      onTransport: (report) => setTransport(epoch, report),
      onSending: (sending) => setSending(epoch, sending),
      negotiate: (request) => api.negotiateSfu(request),
      probeToken: () => api.probeToken(),
      onSfuFailure: (failure) => recoverVoice(epoch, failure),
      onPlaybackBlocked: (blocked) => {
        if (epoch === voiceEpoch) {
          app.update((state) => (state.streamSoundBlocked === blocked ? state : { ...state, streamSoundBlocked: blocked }));
        }
      },
    });
  } catch (failure) {
    if (epoch !== voiceEpoch) {
      throw failure;
    }
    rejoining = false;
    if (server.mode === "sfu") {
      recoverVoice(epoch, failure);
      return;
    }
    resetVoice();
    app.update((state) => ({ ...state, voice: idleVoice() }));
    void api.leaveVoice().catch(() => undefined);
    throw failure;
  }
  if (epoch !== voiceEpoch) {
    media.leaveVoice(connection);
    return;
  }
  voiceConnection = connection;
  void import("./voiceAddons").then((addons) => addons.attachVoice(connection));
  if (server.mode === "p2p") {
    voiceRecoveries = 0;
  }
  const answered = guildId === null && callOthers(get(app), get(app).calls[channelId]) > 0;
  if (answered && previousTarget?.channelId !== channelId && !restoring) {
    playFx("call.connected");
  } else if (guildId !== null && previousTarget?.channelId !== channelId && !restoring && Date.now() - movedAt > MOVED_JOIN_MS) {
    playFx("voice.join_self");
  }
  const microphone = media.hasMicrophone(connection);
  const muted = flags.muted || !microphone;
  const ownId = get(app).user?.id;
  const own = ownId === undefined ? undefined : get(app).voiceStates[ownId];
  app.update((state) => ({
    ...state,
    voice: {
      connected: true,
      muted,
      deafened: flags.deafened,
      serverMuted: own?.serverMuted === true,
      serverDeafened: own?.serverDeafened === true,
      suppressed: own?.suppressed === true,
      mode: server.mode,
      link: server.mode === "sfu" ? (state.voice.link ?? "connecting") : null,
      quality: null,
      endpoint: server.endpoint,
      guildId: server.guild_id,
      channelId: server.channel_id,
      ssrc: server.ssrc,
      microphone,
      peers: state.voice.peers,
      canStream: state.voice.canStream,
      pttHeld: false,
      transport: state.voice.transport,
      relayPeers: state.voice.relayPeers,
      videoReady: state.voice.videoReady,
      sending: state.voice.sending,
    },
  }));
  void refreshStreamPermission();
  speakingMonitor = media.watchSpeaking(connection.microphone, reportOwnSpeech, speechThreshold);
  const queued = pendingSignals ?? [];
  pendingSignals = null;
  for (const [userId, signal] of queued) {
    void media.handleVoiceSignal(connection, userId, signal);
  }
  const { voiceStates, screenSharing } = get(app);
  for (const userId of media.voicePeerIds(connection)) {
    if (voiceStates[userId]?.channelId !== server.channel_id) {
      media.removeVoicePeer(connection, userId);
    }
  }
  if (connection.mode === "sfu") {
    for (const [userId, presence] of Object.entries(voiceStates)) {
      if (presence.channelId === server.channel_id && userId !== ownId) {
        media.addVoiceParticipant(connection, userId, presence.bot === true);
      }
    }
  } else {
    const linked = new Set(media.voicePeerIds(connection));
    for (const [userId, presence] of Object.entries(voiceStates)) {
      if (presence.channelId === server.channel_id && userId !== ownId && !linked.has(userId)) {
        media.addVoiceParticipant(connection, userId, presence.bot === true);
      }
    }
  }
  applyLocalAudio();
  startQualityPolling(epoch);
  const { cameraOn, shareProfile } = get(app);
  if (muted || flags.deafened || screenSharing || cameraOn) {
    syncVoiceFlags();
  }
  await restoreVideo(media, connection, shareProfile);
}

async function restoreVideo(media: RtcModule, connection: VoiceConnection, profile: ShareProfile): Promise<void> {
  const screenTrack = screenCapture?.getVideoTracks()[0] ?? null;
  const cameraTrack = cameraCapture?.getVideoTracks()[0] ?? null;
  if (!media.supportsVideo(connection)) {
    rejoining = false;
    if (screenTrack !== null) {
      await endScreenShare(true);
    }
    if (cameraTrack !== null) {
      await endCamera(true);
    }
    app.update((state) => ({ ...state, watching: [], focusedStream: null }));
    return;
  }
  if (screenTrack !== null || cameraTrack !== null) {
    try {
      await api.setVoiceStream({ self_stream: screenTrack !== null, self_video: cameraTrack !== null });
    } catch (failure) {
      rejoining = false;
      await endScreenShare(false);
      await endCamera(false);
      app.update((state) => ({ ...state, error: shareFailure(failure) }));
    }
  }
  rejoining = false;
  if (screenCapture !== null && screenTrack !== null) {
    await media.publishVideo(connection, "screen", screenTrack, profile);
    const sound = screenCapture.getAudioTracks()[0] ?? null;
    if (sound !== null) {
      await media.publishScreenAudio(connection, sound).catch(() => false);
    }
  }
  if (cameraCapture !== null && cameraTrack !== null) {
    await media.publishVideo(connection, "camera", cameraTrack, "720p30");
  }
  const { watching, voiceStates } = get(app);
  if (watching.length === 0) {
    return;
  }
  const kept: WatchedStream[] = [];
  for (const entry of watching) {
    const presence = voiceStates[entry.userId];
    if (presence === undefined || !broadcasts(presence, entry.source)) {
      continue;
    }
    kept.push({ ...entry, stream: media.watchVideo(connection, entry.userId, entry.source, entry.quality) });
  }
  app.update((state) => ({ ...state, watching: kept }));
}

function broadcasts(presence: VoicePresence, source: api.VideoSource): boolean {
  return source === "screen" ? presence.streaming : presence.video;
}

export function gatewayLatency(): Promise<number | null> {
  return gateway === null ? Promise.resolve(null) : gateway.ping();
}

export function explainSlowmodeHold(channelId: Id, seconds: number): void {
  explainWithNotice("channel", channelId, new api.ApiError(429, 40031, "slowmode is active in this channel", seconds));
}

function explainWithNotice(kind: "channel" | "dm" | "call", id: Id, failure: unknown): void {
  void import("./failureExplain")
    .then((kit) => kit.explainFailure(kind, id, failure))
    .catch(() => app.update((current) => ({ ...current, error: describe(failure) })));
}

function dropSession(error: string | null): void {
  gateway?.close();
  gateway = null;
  stopTimers();
  resetVoice();
  removePushToTalk();
  if (settingsClockTimer !== null) {
    clearTimeout(settingsClockTimer);
    settingsClockTimer = null;
  }
  settingsConfirmed = DEFAULT_SETTINGS;
  settingsInFlight = false;
  settingsQueued = null;
  pendingPresence = null;
  sharedActivities = { list: [], inGuilds: false, sent: "[]|false" };
  if (activityTimer !== null) {
    clearTimeout(activityTimer);
    activityTimer = null;
  }
  outboxKey = null;
  if (outboxRetryTimer !== null) {
    clearTimeout(outboxRetryTimer);
    outboxRetryTimer = null;
  }
  api.configure({ token: null, refresh: null });
  remember(TOKEN_KEY, null);
  remember(REFRESH_KEY, null);
  remember(EXPIRY_KEY, null);
  scheduleRefresh(null);
  app.update((state) => ({
    ...initialState(),
    baseUrl: state.baseUrl,
    instance: state.instance,
    error,
  }));
}

function sessionExpired(failure: unknown): boolean {
  if (failure instanceof api.ApiError && failure.status === 401 && get(app).token !== null) {
    dropSession(SESSION_EXPIRED);
    return true;
  }
  return false;
}

function explain(failure: unknown, overrides: Partial<Record<number, string>>): string {
  if (failure instanceof api.ApiError) {
    const specific =
      CODE_FAILURES[failure.code ?? 0] ?? overrides[failure.status] ?? STATUS_MESSAGES[failure.status];
    if (specific !== undefined) {
      return specific;
    }
  }
  return describe(failure);
}

export async function run<T>(task: () => Promise<T>): Promise<T | undefined> {
  try {
    return await task();
  } catch (failure) {
    if (!sessionExpired(failure)) {
      app.update((state) => ({ ...state, error: describe(failure) }));
      if (!(failure instanceof api.UnreachableError)) {
        playFx("ui.error");
      }
    }
    return undefined;
  }
}

export async function attempt<T>(
  task: () => Promise<T>,
  overrides: Partial<Record<number, string>> = {},
): Promise<Attempt<T>> {
  try {
    return { ok: true, value: await task() };
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, error: SESSION_EXPIRED };
    }
    return { ok: false, error: explain(failure, overrides) };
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
    channelEphemerals: patchEphemeral(state.channelEphemerals, messageId, transform),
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
    channelEphemerals: dropEphemeral(state.channelEphemerals, messageId),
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
  const nickname = kind === "friend" ? (list.find((entry) => entry.user.id === user.id)?.nickname ?? null) : null;
  const next = [...others, { user, kind, nickname }];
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

function patchDmMessage(
  state: AppState,
  messageId: Id,
  transform: (message: DmMessage) => DmMessage,
): AppState {
  const apply = (message: DmMessage): DmMessage =>
    message.id === messageId ? transform(message) : message;
  return {
    ...state,
    dmMessages: state.dmMessages.map(apply),
    dmEphemerals: patchEphemeral(state.dmEphemerals, messageId, transform),
    dmPins: state.dmPins.map(apply),
    dmReplyTo: state.dmReplyTo === null ? null : apply(state.dmReplyTo),
    dmSearch: {
      ...state.dmSearch,
      hits: state.dmSearch.hits.map((hit) => ({ ...hit, message: apply(hit.message) })),
    },
  };
}

function dropDmMessage(state: AppState, messageId: Id): AppState {
  return {
    ...state,
    dmMessages: state.dmMessages.filter((message) => message.id !== messageId),
    dmEphemerals: dropEphemeral(state.dmEphemerals, messageId),
    dmPins: state.dmPins.filter((message) => message.id !== messageId),
    dmReplyTo: state.dmReplyTo?.id === messageId ? null : state.dmReplyTo,
    dmSearch: {
      ...state.dmSearch,
      total: state.dmSearch.hits.some((hit) => hit.message.id === messageId)
        ? Math.max(state.dmSearch.total - 1, 0)
        : state.dmSearch.total,
      hits: state.dmSearch.hits.filter((hit) => hit.message.id !== messageId),
    },
  };
}

function channelWindow(
  state: AppState,
  channelId: Id,
  listed: Message[],
  historyComplete: boolean,
  newerAvailable: boolean,
): Message[] {
  return weaveEphemerals(
    listed,
    keptEphemerals(state.channelEphemerals, channelId),
    { fromStart: historyComplete, toPresent: !newerAvailable },
    shownEphemerals(state.messages),
  );
}

function dmWindow(
  state: AppState,
  dmId: Id,
  listed: DmMessage[],
  historyComplete: boolean,
  newerAvailable: boolean,
): DmMessage[] {
  return weaveEphemerals(
    listed,
    keptEphemerals(state.dmEphemerals, dmId),
    { fromStart: historyComplete, toPresent: !newerAvailable },
    shownEphemerals(state.dmMessages),
  );
}

export function dismissEphemeral(messageId: Id): void {
  app.update((state) => dropDmMessage(dropMessage(state, messageId), messageId));
}

function updatePoll(state: AppState, messageId: Id, change: (poll: Poll) => Poll): AppState {
  const withPoll = <T extends { poll?: Poll }>(message: T): T =>
    message.poll === undefined ? message : { ...message, poll: change(message.poll) };
  return patchDmMessage(patchMessage(state, messageId, withPoll), messageId, withPoll);
}

export function setPoll(messageId: Id, poll: Poll): void {
  app.update((state) => updatePoll(state, messageId, () => poll));
}

function applyPollVote(payload: Record<string, unknown>): void {
  const messageId = text(payload.message_id);
  if (messageId === null) {
    return;
  }
  const voter = text(payload.user_id);
  const chosen = entries(payload.answer_ids).filter((entry) => typeof entry === "number");
  const tallies = new Map<number, number>();
  for (const entry of entries(payload.tallies)) {
    const tally = record(entry);
    if (tally !== null && typeof tally.answer_id === "number") {
      tallies.set(tally.answer_id, count(tally.votes));
    }
  }
  const voters = count(payload.voters);
  app.update((state) => {
    const mine = voter !== null && voter === state.user?.id;
    return updatePoll(state, messageId, (poll) => ({
      ...poll,
      voters,
      answers: poll.answers.map((answer) => ({
        ...answer,
        votes: tallies.get(answer.answer_id) ?? answer.votes,
        me_voted: mine ? chosen.includes(answer.answer_id) : answer.me_voted,
      })),
    }));
  });
}

function applyBookmark(payload: Record<string, unknown>, created: boolean): void {
  const key = readBookmarkKey(payload);
  if (key === null) {
    return;
  }
  app.update((state) => {
    const others = state.bookmarkKeys.filter((entry) => entry.id !== key.id);
    return { ...state, bookmarkKeys: created ? [key, ...others] : others };
  });
}

function forgetSaved(messageId: Id | null): void {
  if (messageId !== null && get(app).bookmarkKeys.some((key) => key.message_id === messageId)) {
    app.update((state) => ({
      ...state,
      bookmarkKeys: state.bookmarkKeys.filter((key) => key.message_id !== messageId),
    }));
  }
  if (messageId !== null && get(app).reminders.some((entry) => entry.message_id === messageId)) {
    app.update((state) => ({
      ...state,
      reminders: state.reminders.filter((entry) => entry.message_id !== messageId),
    }));
  }
}

export function savedKey(state: AppState, messageId: Id, attachmentId: Id | null): BookmarkKey | null {
  return (
    state.bookmarkKeys.find(
      (key) => key.message_id === messageId && key.attachment_id === attachmentId,
    ) ?? null
  );
}

function findDmMessage(state: AppState, messageId: Id): DmMessage | null {
  return (
    state.dmMessages.find((message) => message.id === messageId) ??
    state.dmPins.find((message) => message.id === messageId) ??
    null
  );
}

export function dmTitle(state: AppState, channel: DmChannel): string {
  if (channel.saved_notes === true) {
    return "Messages enregistrés";
  }
  if (channel.is_group && channel.name) {
    return channel.name;
  }
  const others = channel.recipients.filter((user) => user.id !== state.user?.id);
  const listed = others.length > 0 ? others : channel.recipients;
  return listed.map((user) => displayName(user)).join(", ");
}

function applyDmMessage(payload: Record<string, unknown>): void {
  const channel = readDmChannel(payload.channel);
  const message = readDmMessage(payload.message);
  if (channel === null || message === null) {
    return;
  }
  if (message.app?.ephemeral === true) {
    app.update((state) => {
      const shown =
        state.activeDmId === channel.id && !state.dmMessages.some((known) => known.id === message.id);
      return {
        ...state,
        dmEphemerals: keepEphemeral(state.dmEphemerals, channel.id, null, message),
        dmMessages: shown ? [...state.dmMessages, message] : state.dmMessages,
      };
    });
    return;
  }
  const before = get(app);
  const mine = message.author_id === before.user?.id;
  const active = before.activeDmId === channel.id;
  const attentive =
    active && before.mode === "home" && !before.dmNewerAvailable && isAttentive("dm", channel.id);
  const previous = before.readStates[channel.id] ?? emptyMark(null);
  const fresh =
    previous.lastMessageId === null || compareIds(message.id, previous.lastMessageId) > 0;
  app.update((state) => {
    const mark: ReadMark = {
      ...previous,
      guildId: null,
      lastMessageId: latestId(previous.lastMessageId, message.id),
    };
    if (mine || attentive) {
      mark.lastReadId = latestId(mark.lastReadId, message.id);
      mark.unreadCount = 0;
    } else if (fresh) {
      mark.unreadCount += 1;
    }
    const startsUnread =
      active &&
      !mine &&
      !attentive &&
      fresh &&
      state.dmUnreadMarkerId === null &&
      previous.unreadCount === 0;
    const known = state.dmMessages.some((existing) => existing.id === message.id);
    const append = active && !known && !state.dmNewerAvailable;
    return {
      ...state,
      dms: [channel, ...state.dms.filter((existing) => existing.id !== channel.id)],
      dmMessages: append ? [...state.dmMessages, message] : state.dmMessages,
      dmUnreadMarkerId: startsUnread
        ? (previous.lastMessageId ?? "0")
        : state.dmUnreadMarkerId,
      readStates: { ...state.readStates, [channel.id]: mark },
      typing: withoutTyping(state.typing, channel.id, message.author_id),
    };
  });
  if (mine || !fresh) {
    return;
  }
  if (attentive) {
    requestAck("dm", channel.id);
    return;
  }
  const decision = notificationAlert(
    { kind: "dm", dmId: channel.id, silent: message.silent === true },
    message.author_id,
  );
  if (decision === "silent") {
    return;
  }
  const state = get(app);
  const author = displayName(findUser(state, message.author_id), message.author_id);
  announce(false, decision, {
    title: channel.is_group ? `${author} — ${dmTitle(state, channel)}` : author,
    body: messageExcerpt(state, message, NOTIFICATION_EXCERPT),
    tag: `rcord-dm-${channel.id}`,
    onActivate: () => void selectDm(channel.id),
  });
}

function applyDmUpdate(payload: Record<string, unknown>): void {
  const messageId = text(payload.id);
  const content = text(payload.content);
  if (messageId === null || content === null) {
    return;
  }
  const mentions = Array.isArray(payload.mentions) ? readUsers(payload.mentions) : null;
  app.update((state) =>
    patchDmMessage(state, messageId, (message) => ({
      ...message,
      content,
      edited: payload.edited !== false,
      mentions: mentions ?? message.mentions,
      mention_everyone:
        typeof payload.mention_everyone === "boolean"
          ? payload.mention_everyone
          : message.mention_everyone,
      ...embedChanges(payload),
      app: (record(payload.app) as DmMessage["app"] | null) ?? message.app,
    })),
  );
}

function applyDmDelete(payload: Record<string, unknown>): void {
  const messageId = text(payload.id);
  const dmId = text(payload.dm_id);
  if (messageId === null) {
    return;
  }
  app.update((state) => dropDmMessage(state, messageId));
  if (dmId !== null && isUnread(get(app).readStates[dmId])) {
    scheduleReadStateRefresh();
  }
}

function applyDmReaction(payload: Record<string, unknown>, added: boolean): void {
  const messageId = text(payload.message_id);
  const userId = text(payload.user_id);
  const emoji = text(payload.emoji);
  if (messageId === null || userId === null || emoji === null) {
    return;
  }
  app.update((state) =>
    patchDmMessage(state, messageId, (message) => ({
      ...message,
      reactions: withReaction(message.reactions, emoji, added, userId === state.user?.id),
    })),
  );
}

function applyDmPinsUpdate(payload: Record<string, unknown>): void {
  const messageId = text(payload.message_id);
  const dmId = text(payload.dm_id);
  if (messageId === null || dmId === null) {
    return;
  }
  const pinned = payload.pinned === true;
  app.update((state) => patchDmMessage(state, messageId, (message) => ({ ...message, pinned })));
  const { dmPinsOpen, activeDmId } = get(app);
  if (dmPinsOpen && activeDmId === dmId) {
    void run(() => loadDmPins(dmId));
  }
}

function mentionsViewer(state: AppState, message: Message, guildId: Id | null): boolean | null {
  const userId = state.user?.id;
  if (userId === undefined) {
    return false;
  }
  if (
    message.mention_everyone === true ||
    (message.mentions ?? []).some((user) => user.id === userId)
  ) {
    return true;
  }
  const roles = message.mention_roles ?? [];
  if (roles.length === 0) {
    return false;
  }
  if (guildId === null || guildId !== state.activeGuildId) {
    return null;
  }
  const held = state.memberRoles[userId] ?? [];
  return roles.some((roleId) => held.includes(roleId));
}

function applyMessageCreate(payload: Record<string, unknown>): void {
  const message = readMessage(payload);
  if (message === null || message.thread_id !== undefined) {
    return;
  }
  const guildId = text(payload.guild_id);
  const channelId = message.channel_id;
  if (message.app?.ephemeral === true) {
    app.update((state) => {
      const shown =
        state.activeChannelId === channelId && !state.messages.some((known) => known.id === message.id);
      return {
        ...state,
        channelEphemerals: keepEphemeral(state.channelEphemerals, channelId, guildId, message),
        messages: shown ? [...state.messages, message] : state.messages,
      };
    });
    return;
  }
  const before = get(app);
  const mine = message.author_id === before.user?.id;
  const active = before.activeChannelId === channelId;
  const attentive =
    active &&
    before.mode === "guild" &&
    !before.newerAvailable &&
    isAttentive("channel", channelId);
  const previous = before.readStates[channelId] ?? emptyMark(guildId);
  const fresh =
    previous.lastMessageId === null || compareIds(message.id, previous.lastMessageId) > 0;
  const mentioned = mine ? false : mentionsViewer(before, message, guildId);
  app.update((state) => {
    const mark: ReadMark = {
      ...previous,
      guildId: previous.guildId ?? guildId,
      lastMessageId: latestId(previous.lastMessageId, message.id),
    };
    if (mine || attentive) {
      mark.lastReadId = latestId(mark.lastReadId, message.id);
      mark.mentionCount = attentive ? 0 : mark.mentionCount;
    } else if (fresh && mentioned === true) {
      mark.mentionCount += 1;
    }
    const startsUnread =
      active &&
      !mine &&
      !attentive &&
      fresh &&
      state.unreadMarkerId === null &&
      !isUnread(previous);
    const known = state.messages.some((existing) => existing.id === message.id);
    const append = active && !known && !state.newerAvailable;
    return {
      ...state,
      messages: append ? [...state.messages, message] : state.messages,
      unreadMarkerId: startsUnread ? (previous.lastMessageId ?? "0") : state.unreadMarkerId,
      readStates: { ...state.readStates, [channelId]: mark },
      typing: withoutTyping(state.typing, channelId, message.author_id),
    };
  });
  if (mine || !fresh) {
    return;
  }
  if (attentive) {
    requestAck("channel", channelId);
    return;
  }
  if (mentioned === null) {
    scheduleReadStateRefresh();
  }
  const selfId = before.user?.id;
  const personal = (message.mentions ?? []).some((user) => user.id === selfId);
  const everyone = message.mention_everyone === true;
  const roles = message.mention_roles ?? [];
  const held = selfId === undefined ? [] : (before.memberRoles[selfId] ?? []);
  const role =
    roles.length > 0 &&
    guildId !== null &&
    guildId === before.activeGuildId &&
    roles.some((roleId) => held.includes(roleId));
  const context: NotifyContext = {
    kind: "channel",
    guildId,
    channelId,
    personal,
    role,
    everyone,
    silent: message.silent === true,
  };
  const decision = notificationAlert(context, message.author_id);
  if (decision === "silent") {
    return;
  }
  const state = get(app);
  const author = message.app?.author_name ?? displayName(findUser(state, message.author_id), message.author_id);
  const channel =
    state.channels.find((entry) => entry.id === channelId) ??
    state.channelIndex.find((entry) => entry.id === channelId);
  announce(false, decision, {
    title:
      channel !== undefined
        ? `${author} dans #${channel.name}`
        : personal || role || everyone
          ? `${author} vous a mentionné`
          : `Nouveau message de ${author}`,
    body: messageExcerpt(state, message, NOTIFICATION_EXCERPT),
    tag: `rcord-mention-${channelId}`,
    onActivate: () => void revealMessage(guildId, channelId, message.id),
  }, personal || role || everyone);
}

function applyMessageUpdate(payload: Record<string, unknown>): void {
  const messageId = text(payload.id);
  const content = text(payload.content);
  if (messageId === null || content === null) {
    return;
  }
  const mentions = Array.isArray(payload.mentions) ? readUsers(payload.mentions) : null;
  const roles = Array.isArray(payload.mention_roles)
    ? payload.mention_roles.filter(api.isId)
    : null;
  const files = Array.isArray(payload.attachments) ? readAttachments(payload.attachments) : null;
  app.update((state) =>
    patchMessage(state, messageId, (message) => ({
      ...message,
      content,
      attachments: files ?? message.attachments,
      edited: payload.edited !== false,
      mentions: mentions ?? message.mentions,
      mention_roles: roles ?? message.mention_roles,
      mention_everyone:
        typeof payload.mention_everyone === "boolean"
          ? payload.mention_everyone
          : message.mention_everyone,
      ...embedChanges(payload),
      app: (record(payload.app) as Message["app"] | null) ?? message.app,
    })),
  );
}

function applyMessageDelete(payload: Record<string, unknown>): void {
  const messageId = text(payload.id);
  const channelId = text(payload.channel_id);
  if (messageId === null) {
    return;
  }
  app.update((state) => dropMessage(state, messageId));
  if (channelId !== null && isUnread(get(app).readStates[channelId])) {
    scheduleReadStateRefresh();
  }
}

function applyBulkDelete(payload: Record<string, unknown>): void {
  const messageIds = entries(payload.ids).filter(api.isId);
  const channelId = text(payload.channel_id);
  const dmId = text(payload.dm_id);
  if (messageIds.length === 0) {
    return;
  }
  for (const messageId of messageIds) {
    forgetSaved(messageId);
  }
  if (dmId !== null) {
    app.update((state) =>
      messageIds.reduce((next, messageId) => dropDmMessage(next, messageId), state),
    );
    if (isUnread(get(app).readStates[dmId])) {
      scheduleReadStateRefresh();
    }
    return;
  }
  app.update((state) => messageIds.reduce((next, messageId) => dropMessage(next, messageId), state));
  if (channelId !== null && isUnread(get(app).readStates[channelId])) {
    scheduleReadStateRefresh();
  }
}

function upsertOverwrite(state: AppState, overwrite: ChannelOverwrite): AppState {
  const editor = state.overwriteEditor;
  if (editor === null || editor.channelId !== overwrite.channel_id) {
    return state;
  }
  const others = editor.overwrites.filter((entry) => entry.target_id !== overwrite.target_id);
  const overwrites =
    overwrite.allow === 0 && overwrite.deny === 0 ? others : [...others, overwrite];
  return { ...state, overwriteEditor: { ...editor, overwrites } };
}

let accessTimer: ReturnType<typeof setTimeout> | null = null;

function scheduleAccessRefresh(): void {
  if (accessTimer !== null) {
    return;
  }
  accessTimer = setTimeout(() => {
    accessTimer = null;
    const guildId = get(app).activeGuildId;
    if (guildId === null || get(app).token === null) {
      return;
    }
    void Promise.all([api.listChannels(guildId), api.listGuildOverwrites(guildId)])
      .then(([channels, overwrites]) => {
        indexChannels(guildId, channels);
        app.update((state) =>
          state.activeGuildId === guildId
            ? {
                ...state,
                channels: sortChannels(channels),
                lockedChannels: lockedChannelIds(guildId, channels, overwrites),
              }
            : state,
        );
        const current = get(app);
        const lost =
          current.activeGuildId === guildId &&
          current.activeChannelId !== null &&
          !channels.some((channel) => channel.id === current.activeChannelId);
        if (lost) {
          const fallback = sortChannels(channels).find((channel) => channel.kind === "text");
          if (fallback !== undefined) {
            void selectChannel(fallback.id);
          }
        }
      })
      .catch(() => undefined);
  }, READ_STATE_REFRESH_MS);
}

function dropOverwrite(state: AppState, channelId: Id, targetId: Id): AppState {
  const editor = state.overwriteEditor;
  if (editor === null || editor.channelId !== channelId) {
    return state;
  }
  return {
    ...state,
    overwriteEditor: {
      ...editor,
      overwrites: editor.overwrites.filter((entry) => entry.target_id !== targetId),
    },
  };
}

function refreshChannelPermissions(): void {
  const channelId = get(app).activeChannelId;
  if (channelId !== null) {
    void run(() => loadChannelPermissions(channelId));
  }
  void refreshStreamPermission();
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
    const readStates = { ...state.readStates };
    delete readStates[channelId];
    const typing = { ...state.typing };
    delete typing[channelId];
    const overwriteEditor =
      state.overwriteEditor?.channelId === channelId ? null : state.overwriteEditor;
    const channelEphemerals = dropEphemeralConversation(state.channelEphemerals, channelId);
    const next = { ...state, channels, voiceChannelId, readStates, typing, overwriteEditor, channelEphemerals };
    if (state.activeChannelId !== channelId) {
      return next;
    }
    return { ...next, ...emptyChannelView(null), pinsOpen: false };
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

function applyGuildEmojis(guildId: Id, listed: CustomEmoji[]): void {
  app.update((state) => ({
    ...state,
    emojis: { ...state.emojis, [guildId]: listed.filter((emoji) => emoji.guild_id === guildId) },
  }));
}

function applyMemberProfile(profile: GuildMemberProfile | null): void {
  if (profile === null) {
    return;
  }
  app.update((state) => {
    if (state.activeGuildId !== profile.guild_id) {
      return state;
    }
    return {
      ...state,
      memberProfiles: { ...state.memberProfiles, [profile.user_id]: profile },
    };
  });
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
    const readStates: Record<Id, ReadMark> = {};
    for (const [conversationId, mark] of Object.entries(state.readStates)) {
      if (mark.guildId !== guildId) {
        readStates[conversationId] = mark;
      }
    }
    const emojis = { ...state.emojis };
    delete emojis[guildId];
    const next = {
      ...state,
      guilds: state.guilds.filter((guild) => guild.id !== guildId),
      voiceStates,
      readStates,
      emojis,
      channelEphemerals: dropEphemeralScope(state.channelEphemerals, guildId),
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

export function applyMemberRemove(payload: Record<string, unknown>): void {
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
    const timeouts = { ...state.timeouts };
    delete timeouts[userId];
    const memberProfiles = { ...state.memberProfiles };
    delete memberProfiles[userId];
    const departed = state.members.find((member) => member.id === userId);
    return {
      ...state,
      members: state.members.filter((member) => member.id !== userId),
      memberRoles,
      memberProfiles,
      timeouts,
      directory: departed ? { ...state.directory, [userId]: departed } : state.directory,
    };
  });
}

export function applyMemberUpdate(payload: Record<string, unknown>): void {
  const guildId = text(payload.guild_id);
  const userId = text(payload.user_id);
  if (guildId === null || userId === null) {
    return;
  }
  const roleIds = entries(payload.role_ids).filter(api.isId);
  const raw = payload.communication_disabled_until;
  const until = typeof raw === "number" && Number.isFinite(raw) ? raw : null;
  const { activeGuildId, user } = get(app);
  if (activeGuildId !== guildId) {
    return;
  }
  app.update((state) => {
    const timeouts = { ...state.timeouts };
    if (until !== null && until * 1000 > Date.now()) {
      timeouts[userId] = until;
    } else {
      delete timeouts[userId];
    }
    return {
      ...state,
      memberRoles: { ...state.memberRoles, [userId]: roleIds },
      timeouts,
    };
  });
  scheduleTimeoutSweep();
  if (userId === user?.id) {
    refreshChannelPermissions();
  }
}

export function upsertBan(state: AppState, ban: GuildBan, complete: boolean): AppState {
  const list = state.bans;
  if (list === null || list.guildId !== ban.guild_id) {
    return state;
  }
  const known = list.bans.some((entry) => entry.user.id === ban.user.id);
  if (known && !complete) {
    return state;
  }
  const bans = known
    ? list.bans.map((entry) => (entry.user.id === ban.user.id ? ban : entry))
    : [ban, ...list.bans];
  return { ...state, bans: { ...list, bans } };
}

export function dropBan(state: AppState, guildId: Id, userId: Id): AppState {
  const list = state.bans;
  if (list === null || list.guildId !== guildId) {
    return state;
  }
  if (!list.bans.some((entry) => entry.user.id === userId)) {
    return state;
  }
  return { ...state, bans: { ...list, bans: list.bans.filter((entry) => entry.user.id !== userId) } };
}

function applyBanChange(payload: Record<string, unknown>, added: boolean): void {
  const guildId = text(payload.guild_id);
  const user = readUser(payload.user);
  if (guildId === null || user === null) {
    return;
  }
  if (added) {
    const ban: GuildBan = {
      guild_id: guildId,
      user,
      moderator_id: null,
      reason: null,
      created_at: nowSeconds(),
    };
    app.update((state) => upsertBan(state, ban, false));
  } else {
    app.update((state) => dropBan(state, guildId, user.id));
  }
}

export function readAuditEntry(entry: unknown): AuditLogEntry | null {
  const payload = record(entry);
  const id = text(payload?.id);
  const guildId = text(payload?.guild_id);
  const action = text(payload?.action_type);
  if (payload === null || id === null || guildId === null || action === null) {
    return null;
  }
  return {
    id,
    guild_id: guildId,
    actor_id: text(payload.actor_id),
    target_id: text(payload.target_id),
    action_type: action as AuditActionType,
    changes: payload.changes ?? null,
    reason: text(payload.reason),
    created_at: count(payload.created_at),
  };
}

export function withActors(known: Id[], entries: AuditLogEntry[]): Id[] {
  const actors = [...known];
  for (const entry of entries) {
    if (entry.actor_id !== null && !actors.includes(entry.actor_id)) {
      actors.push(entry.actor_id);
    }
  }
  return actors;
}

function applyAuditEntry(payload: Record<string, unknown>): void {
  const entry = readAuditEntry(payload);
  if (entry === null) {
    return;
  }
  app.update((state) => {
    const audit = state.audit;
    if (audit === null || audit.guildId !== entry.guild_id) {
      return state;
    }
    if (audit.actionType !== null && audit.actionType !== entry.action_type) {
      return state;
    }
    if (audit.actorId !== null && audit.actorId !== entry.actor_id) {
      return state;
    }
    if (audit.entries.some((existing) => existing.id === entry.id)) {
      return state;
    }
    return {
      ...state,
      audit: {
        ...audit,
        entries: [entry, ...audit.entries],
        actors: withActors(audit.actors, [entry]),
      },
    };
  });
}

function applyRoleUpsert(payload: Record<string, unknown>): void {
  const role = readRole(payload);
  const { activeGuildId, user, memberRoles } = get(app);
  if (role !== null) {
    scheduleReadStateRefresh();
  }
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

function applyOverwriteChange(payload: Record<string, unknown>, removed: boolean): void {
  const channelId = text(payload.channel_id);
  const targetId = text(payload.target_id);
  if (channelId === null) {
    return;
  }
  const overwrite = removed ? null : readOverwrite(payload);
  if (overwrite !== null) {
    app.update((state) => upsertOverwrite(state, overwrite));
  } else if (removed && targetId !== null) {
    app.update((state) => dropOverwrite(state, channelId, targetId));
  }
  refreshAccess(channelId);
}

function refreshAccess(channelId: Id): void {
  scheduleAccessRefresh();
  scheduleReadStateRefresh();
  const { activeChannelId, channels } = get(app);
  const active = channels.find((entry) => entry.id === activeChannelId);
  if (active !== undefined && (active.id === channelId || active.parent_id === channelId)) {
    refreshChannelPermissions();
  }
}

function applyPermissionsSync(payload: Record<string, unknown>): void {
  const channelId = text(payload.channel_id);
  if (channelId === null) {
    return;
  }
  refreshAccess(channelId);
  if (get(app).overwriteEditor?.channelId === channelId) {
    void openOverwriteEditor(channelId);
  }
}

function applyDispatch(event: string, data: unknown): void {
  if (typeof data !== "object" || data === null) {
    return;
  }
  const payload = data as Record<string, unknown>;
  const id = text(payload.id);
  trackChannelIndex(event, payload);
  relayDispatch(event, payload);
  if (event === "THREAD_CREATE" || event === "THREAD_UPDATE") {
    const starter = text(payload.starter_message_id);
    if (starter !== null) {
      app.update((state) =>
        patchMessage(state, starter, (message) => ({ ...message, thread: payload as ThreadInfo })),
      );
    }
  } else if (event === "GUILD_EVENT_REMINDER") {
    void import("./eventReminders").then((loaded) => loaded.remindEvent(payload));
  } else if (event === "DM_UPDATE") {
    const channel = readDmChannel(payload);
    if (channel !== null) {
      app.update((state) => ({
        ...state,
        dms: state.dms.some((entry) => entry.id === channel.id)
          ? state.dms.map((entry) => (entry.id === channel.id ? channel : entry))
          : [channel, ...state.dms],
      }));
    }
  } else if (event === "DM_DELETE") {
    if (get(app).activeDmId === id) {
      showFriends();
    }
    app.update((state) => ({
      ...state,
      dms: state.dms.filter((entry) => entry.id !== id),
      dmEphemerals: id === null ? state.dmEphemerals : dropEphemeralConversation(state.dmEphemerals, id),
    }));
  } else if (event === "READY") {
    applyReady(payload);
    restoreVoice();
    void run(loadSocial);
    scheduleOutboxFlush();
  } else if (event === "USER_SETTINGS_UPDATE") {
    receiveSettings(readSettings(payload), false);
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
    if (text(payload.user_id) === get(app).user?.id && text(payload.guild_id) === get(app).activeGuildId) {
      scheduleAccessRefresh();
    }
  } else if (event === "GUILD_MEMBER_PROFILE_UPDATE") {
    applyMemberProfile(readMemberProfile(payload));
  } else if (event === "GUILD_EMOJIS_UPDATE") {
    const guildId = text(payload.guild_id);
    if (guildId !== null) {
      applyGuildEmojis(guildId, readEmojis(payload.emojis));
    }
  } else if (event === "GUILD_BAN_ADD" || event === "GUILD_BAN_REMOVE") {
    applyBanChange(payload, event === "GUILD_BAN_ADD");
  } else if (event === "AUDIT_LOG_ENTRY_CREATE") {
    applyAuditEntry(payload);
  } else if (event === "MESSAGE_DELETE_BULK") {
    applyBulkDelete(payload);
  } else if (event === "GUILD_ROLE_CREATE" || event === "GUILD_ROLE_UPDATE") {
    applyRoleUpsert(payload);
    if (text(payload.guild_id) === get(app).activeGuildId) {
      scheduleAccessRefresh();
    }
  } else if (event === "GUILD_ROLE_DELETE") {
    applyRoleDelete(payload);
    if (text(payload.guild_id) === get(app).activeGuildId) {
      scheduleAccessRefresh();
    }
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
    applyOverwriteChange(payload, event === "CHANNEL_OVERWRITE_DELETE");
  } else if (event === "CHANNEL_PERMISSIONS_SYNC") {
    applyPermissionsSync(payload);
  } else if (event === "USER_UPDATE") {
    const user = readUser(payload);
    if (user !== null) {
      app.update((state) => replaceUser(state, user));
    }
  } else if (event === "RESUMED") {
    restoreVoice();
    scheduleOutboxFlush();
    resendActivities();
  } else if (event === "VOICE_STATE_UPDATE") {
    applyVoiceState(payload);
  } else if (event === "VOICE_MODE_UPDATE") {
    applyVoiceMode(payload);
  } else if (event === "VOICE_SIGNAL") {
    applyVoiceSignal(payload);
  } else if (event === "VOICE_SPEAKING") {
    applyVoiceSpeaking(payload);
  } else if (event === "VOICE_WHISPER_UPDATE") {
    applyWhisper(payload);
  } else if (event === "VOICE_SOUNDBOARD") {
    applySoundboard(payload);
  } else if (event === "CALL_RINGING" || event === "CALL_UPDATE") {
    applyCall(payload, event === "CALL_RINGING");
  } else if (event === "CALL_ENDED") {
    applyCallEnded(payload);
  } else if (event === "REACTION_ADD") {
    applyReaction(payload, true);
  } else if (event === "REACTION_REMOVE") {
    applyReaction(payload, false);
  } else if (event === "CHANNEL_PINS_UPDATE") {
    applyPinsUpdate(payload);
  } else if (event === "FRIEND_UPDATE") {
    applyFriendUpdate(payload);
  } else if (event === "FRIEND_NICKNAME_UPDATE") {
    const target = text(payload.user_id);
    const nickname = text(payload.nickname);
    app.update((state) => ({
      ...state,
      relationships: state.relationships.map((entry) => (entry.user.id === target ? { ...entry, nickname } : entry)),
    }));
  } else if (event === "CLOSE_FRIENDS_UPDATE") {
    const closeFriends = readCloseFriends(payload.close_friends);
    app.update((state) => ({ ...state, closeFriends }));
  } else if (event === "REMINDER_CREATE") {
    const reminder = readReminder(payload);
    if (reminder !== null) {
      adoptReminder(reminder);
    }
  } else if (event === "REMINDER_DELETE") {
    if (id !== null) {
      forgetReminder(id);
    }
  } else if (event === "REMINDER_TRIGGERED") {
    applyReminderTriggered(payload);
  } else if (event === "DM_MESSAGE_CREATE") {
    applyDmMessage(payload);
  } else if (event === "DM_MESSAGE_UPDATE") {
    applyDmUpdate(payload);
  } else if (event === "DM_MESSAGE_DELETE") {
    applyDmDelete(payload);
    forgetSaved(id);
  } else if (event === "POLL_VOTE_UPDATE") {
    applyPollVote(payload);
  } else if (event === "BOOKMARK_CREATE" || event === "BOOKMARK_DELETE") {
    applyBookmark(payload, event === "BOOKMARK_CREATE");
  } else if (event === "SYSTEM_CARD_UPDATE") {
    applySystemCard(payload);
  } else if (event === "DM_REACTION_ADD") {
    applyDmReaction(payload, true);
  } else if (event === "DM_REACTION_REMOVE") {
    applyDmReaction(payload, false);
  } else if (event === "DM_PINS_UPDATE") {
    applyDmPinsUpdate(payload);
  } else if (event === "TYPING_START") {
    applyTyping(payload);
  } else if (event === "MESSAGE_ACK") {
    const acked = readReadState(payload);
    if (acked !== null) {
      mergeReadState(acked);
    }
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
    const joined: Record<Id, PresenceStatus> = {};
    for (const entry of entries(payload.presences)) {
      const parsed = readPresence(entry);
      if (parsed !== null) {
        joined[parsed[0]] = parsed[1];
      }
    }
    const speakers = readVoiceStates(payload.voice_states);
    if (Array.isArray(payload.emojis)) {
      applyGuildEmojis(guild.id, readEmojis(payload.emojis));
    }
    setScreeningPending(guild.id, payload.screening_pending === true);
    app.update((state) => {
      const presences = { ...state.presences, ...joined };
      const voiceStates: Record<Id, VoicePresence> = {};
      for (const [userId, presence] of Object.entries(state.voiceStates)) {
        if (presence.guildId !== guild.id) {
          voiceStates[userId] = presence;
        }
      }
      Object.assign(voiceStates, speakers);
      if (state.guilds.some((existing) => existing.id === guild.id)) {
        return { ...state, presences, voiceStates };
      }
      return { ...state, presences, voiceStates, guilds: [...state.guilds, guild] };
    });
    scheduleReadStateRefresh();
  } else if (event === "MESSAGE_CREATE") {
    applyMessageCreate(payload);
  } else if (event === "MESSAGE_UPDATE") {
    applyMessageUpdate(payload);
  } else if (event === "MESSAGE_REACTION_REMOVE_ALL") {
    const cleared = text(payload.message_id);
    if (cleared !== null) {
      app.update((state) => patchMessage(state, cleared, (message) => ({ ...message, reactions: [] })));
    }
  } else if (event === "GUILD_STICKERS_UPDATE" || event === "GIF_FAVORITES_UPDATE") {
    void import("./chatActions").then((kit) => kit.applyChatEvent(event, payload));
  } else if (event === "MESSAGE_DELETE") {
    applyMessageDelete(payload);
    forgetSaved(id);
  } else if (event === "PRESENCE_UPDATE") {
    const parsed = readPresence(payload);
    if (parsed === null) {
      return;
    }
    const [userId, status] = parsed;
    app.update((state) => {
      const self = state.user?.id === userId;
      const own = self && pendingPresence === null;
      const shown = readRich(self ? { ...payload, status: "online" } : payload);
      return {
        ...state,
        presences: { ...state.presences, [userId]: status },
        rich: { ...state.rich, [userId]: shown },
        selfStatus: own ? status : state.selfStatus,
      };
    });
  }
}

function trackGateway(status: GatewayStatus): void {
  if (status !== "online" && voiceConnection !== null) {
    voiceStale = true;
  }
  app.update((state) => ({
    ...state,
    gatewayStatus: status,
    gatewayEverOnline: state.gatewayEverOnline || status === "online",
  }));
}

async function renewGateway(reason: string): Promise<void> {
  const now = Date.now();
  if (now - gatewayRenewedAt < GATEWAY_RENEW_GAP_MS) {
    dropSession(reason);
    return;
  }
  gatewayRenewedAt = now;
  const outcome = await api.refreshSession();
  const fresh = api.getToken();
  if (get(app).user === null) {
    return;
  }
  if (outcome === "renewed" && fresh !== null) {
    openGateway(fresh);
  } else if (outcome === "unavailable") {
    gatewayRenewedAt = 0;
    setTimeout(() => {
      if (get(app).user !== null) {
        void renewGateway(reason);
      }
    }, GATEWAY_RETRY_MS);
  } else {
    dropSession(reason);
  }
}

function openGateway(token: string): void {
  gateway?.close();
  gateway = new GatewayConnection(api.gatewayUrl(), token, {
    onStatus: trackGateway,
    onDispatch: applyDispatch,
    onSessionReplaced: () => {
      pendingReload = run(reloadState);
    },
    onFatal: (reason) => void renewGateway(reason),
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
    const messages = await api.listDmMessages(activeDmId, {}, HISTORY_PAGE);
    app.update((state) =>
      state.activeDmId === activeDmId
        ? {
            ...state,
            dmMessages: dmWindow(state, activeDmId, messages, messages.length < HISTORY_PAGE, false),
            dmHistoryComplete: messages.length < HISTORY_PAGE,
            dmNewerAvailable: false,
          }
        : state,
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
  const preferred = stillThere
    ? null
    : preferredGuild(
        pendingPlace,
        guilds.map((guild) => guild.id),
      );
  const next = stillThere ? current : (preferred ?? guilds[0]?.id ?? null);
  if (next !== null && (!stillThere || get(app).channels.length === 0)) {
    await openGuild(next, preferred !== null && pendingPlace?.kind === "guild" ? pendingPlace.channelId : null);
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

function indexTimeouts(listed: api.MemberTimeout[]): Record<Id, number> {
  const indexed: Record<Id, number> = {};
  for (const entry of listed) {
    if (api.isId(entry.user_id) && typeof entry.communication_disabled_until === "number") {
      indexed[entry.user_id] = entry.communication_disabled_until;
    }
  }
  return liveTimeouts(indexed);
}

async function syncGuild(guildId: Id, preferredChannelId: Id | null): Promise<void> {
  const [channels, members, roles, memberRoles, timeouts, profiles, overwrites] = await Promise.all([
    api.listChannels(guildId),
    api.listMembers(guildId),
    api.listRoles(guildId),
    api.listMemberRoles(guildId),
    api.listTimeouts(guildId),
    api.listMemberProfiles(guildId),
    api.listGuildOverwrites(guildId).catch((): ChannelOverwrite[] => []),
  ]);
  indexChannels(guildId, channels);
  if (get(app).activeGuildId !== guildId) {
    return;
  }
  const ordered = sortChannels(channels);
  app.update((state) => ({
    ...state,
    channels: ordered,
    lockedChannels: lockedChannelIds(guildId, channels, overwrites),
    members: sortMembers(members),
    roles: sortRoles(roles),
    memberRoles: indexMemberRoles(memberRoles),
    memberProfiles: indexProfiles(
      profiles.flatMap((entry) => {
        const profile = readMemberProfile(entry);
        return profile === null ? [] : [profile];
      }),
    ),
    timeouts: indexTimeouts(timeouts),
    voiceChannelId: ordered.some((channel) => channel.id === state.voiceChannelId)
      ? state.voiceChannelId
      : null,
  }));
  scheduleTimeoutSweep();
  const texts = ordered.filter((channel) => channel.kind === "text");
  const target = texts.find((channel) => channel.id === preferredChannelId) ?? texts[0];
  if (target !== undefined) {
    await openChannel(target.id);
  } else {
    app.update((state) => ({ ...state, ...emptyChannelView(null), pinsOpen: false }));
  }
}

async function openGuild(guildId: Id, preferredChannelId: Id | null = null): Promise<void> {
  searchEpoch += 1;
  app.update((state) => ({
    ...state,
    ...emptyGuildView(),
    mode: "guild",
    activeGuildId: guildId,
  }));
  showBotSeats();
  await syncGuild(guildId, preferredChannelId);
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
      ? { ...state, channelPermissions: previewed(state, channelId, access.permissions) }
      : state,
  );
}

export function adoptRolePreview(preview: RolePreviewState | null): void {
  app.update((state) => ({
    ...state,
    rolePreview: preview,
    channelPermissions:
      preview !== null && state.activeChannelId !== null
        ? (preview.channels[state.activeChannelId] ?? 0)
        : state.channelPermissions,
  }));
  const channelId = get(app).activeChannelId;
  if (preview === null && channelId !== null) {
    void loadChannelPermissions(channelId).catch(() => undefined);
  }
}

function unreadMarker(mark: ReadMark | undefined, unread: boolean): Id | null {
  return mark !== undefined && unread ? (mark.lastReadId ?? "0") : null;
}

function withLatest(
  state: AppState,
  conversationId: Id,
  guildId: Id | null,
  newestId: Id | undefined,
): Record<Id, ReadMark> {
  const mark = state.readStates[conversationId];
  if (newestId === undefined) {
    return state.readStates;
  }
  if (mark !== undefined && latestId(mark.lastMessageId, newestId) === mark.lastMessageId) {
    return state.readStates;
  }
  const base = mark ?? emptyMark(guildId);
  return { ...state.readStates, [conversationId]: { ...base, lastMessageId: newestId } };
}

function behindPresent(state: AppState, conversationId: Id, newestId: Id | undefined): boolean {
  const latest = state.readStates[conversationId]?.lastMessageId ?? null;
  return latest !== null && newestId !== undefined && compareIds(latest, newestId) > 0;
}

async function openChannel(channelId: Id): Promise<void> {
  app.update((state) => {
    const mark = state.readStates[channelId];
    return {
      ...state,
      ...emptyChannelView(channelId),
      unreadMarkerId: unreadMarker(mark, isUnread(mark)),
    };
  });
  const [messages, access] = await Promise.all([
    api.listMessages(channelId, {}, HISTORY_PAGE),
    api.channelPermissions(channelId),
  ]);
  app.update((state) =>
    state.activeChannelId === channelId
      ? {
          ...state,
          messages: channelWindow(state, channelId, messages, messages.length < HISTORY_PAGE, false),
          historyComplete: messages.length < HISTORY_PAGE,
          newerAvailable: false,
          channelPermissions: previewed(state, channelId, access.permissions),
          readStates: withLatest(
            state,
            channelId,
            state.activeGuildId,
            messages[messages.length - 1]?.id,
          ),
        }
      : state,
  );
  if (get(app).pinsOpen && get(app).activeChannelId === channelId) {
    await loadPins(channelId);
  }
}

async function loadNewer(channelId: Id): Promise<void> {
  const { messages, newerAvailable, activeChannelId } = get(app);
  const stored = withoutEphemerals(messages);
  const newest = stored[stored.length - 1];
  if (!newerAvailable || activeChannelId !== channelId || newest === undefined) {
    return;
  }
  const newer = await api.listMessages(channelId, { after: newest.id }, HISTORY_PAGE);
  app.update((state) => {
    if (state.activeChannelId !== channelId) {
      return state;
    }
    const kept = withoutEphemerals(state.messages);
    const known = new Set(kept.map((message) => message.id));
    const merged = [...kept, ...newer.filter((message) => !known.has(message.id))];
    const last = merged[merged.length - 1]?.id;
    const behind =
      newer.length >= HISTORY_PAGE ||
      (newer.length > 0 && behindPresent(state, channelId, last));
    return {
      ...state,
      messages: channelWindow(state, channelId, merged, state.historyComplete, behind),
      newerAvailable: behind,
    };
  });
}

async function loadOlder(channelId: Id): Promise<boolean> {
  const { messages, historyComplete, activeChannelId } = get(app);
  const oldest = withoutEphemerals(messages)[0];
  if (historyComplete || activeChannelId !== channelId || oldest === undefined) {
    return false;
  }
  const older = await api.listMessages(channelId, { before: oldest.id }, HISTORY_PAGE);
  app.update((state) => {
    if (state.activeChannelId !== channelId) {
      return state;
    }
    const kept = withoutEphemerals(state.messages);
    const known = new Set(kept.map((message) => message.id));
    const fresh = older.filter((message) => !known.has(message.id));
    const complete = older.length < HISTORY_PAGE;
    return {
      ...state,
      messages: channelWindow(state, channelId, [...fresh, ...kept], complete, state.newerAvailable),
      historyComplete: complete,
    };
  });
  return older.length > 0;
}

async function startSession(token: string, user: User): Promise<void> {
  remember(TOKEN_KEY, token);
  api.configure({ account: user.id });
  remember(ACTIVE_KEY, user.id);
  installAudioUnlock();
  outboxKey = outboxStorageKey(api.getBaseUrl(), user.id);
  const outbox = loadOutbox(outboxKey);
  app.update((state) => ({
    ...state,
    token,
    user,
    channelEphemerals: state.user?.id === user.id ? state.channelEphemerals : emptyEphemerals<Message>(),
    dmEphemerals: state.user?.id === user.id ? state.dmEphemerals : emptyEphemerals<DmMessage>(),
    error: null,
    mfaChallenge: null,
    presences: { ...state.presences, [user.id]: "online" },
    outbox,
  }));
  ensurePushToTalk();
  openGateway(token);
  void api
    .getAccount()
    .then(applyAccount)
    .catch(() => undefined);
  pendingPlace = linkedMessage !== null ? null : (startPlace ?? readStoredPlace(recall(placeStorageKey(user.id))));
  startPlace = null;
  const loading = Promise.all([loadGuilds(), loadSocial()]);
  pendingReload = loading.catch(() => undefined);
  try {
    await loading;
  } finally {
    const place = pendingPlace;
    pendingPlace = null;
    if (get(inviteLanding)?.stage === "login") {
      await confirmInvite();
    }
    const linked = linkedMessage;
    if (linked !== null) {
      linkedMessage = null;
      window.history.replaceState(null, "", "/");
      void import("./linkNav").then((loaded) => loaded.followLink(linked));
    } else if (place !== null && get(inviteLanding) === null) {
      await restorePlace(place);
    }
  }
}

let linkedMessage = typeof window === "undefined" ? null : messagePathTarget(window.location.pathname);
let startPlace: Place | null = typeof window === "undefined" ? null : placeOfPath(window.location.pathname);
let pendingPlace: Place | null = null;

async function restorePlace(place: Place): Promise<void> {
  const state = get(app);
  if (place.kind === "home") {
    showFriends();
    return;
  }
  if (place.kind === "dm") {
    if (state.dms.some((entry) => entry.id === place.dmId)) {
      await selectDm(place.dmId);
    } else {
      showFriends();
    }
    return;
  }
  if (!state.guilds.some((guild) => guild.id === place.guildId)) {
    return;
  }
  if (state.activeGuildId !== place.guildId) {
    await selectGuild(place.guildId);
  }
  const opened = get(app);
  const channel = opened.channels.find((entry) => entry.id === place.channelId);
  if (channel !== undefined && channel.kind === "text" && opened.activeChannelId !== channel.id) {
    await selectChannel(channel.id);
  }
}

let writtenPlace = "";

export function rememberPlace(state: AppState): void {
  const userId = state.user?.id;
  const place = placeOfState(state);
  if (userId === undefined || place === null || pendingPlace !== null) {
    return;
  }
  const path = placePath(place);
  const slot = `${userId}|${path}`;
  if (slot !== writtenPlace) {
    writtenPlace = slot;
    remember(placeStorageKey(userId), JSON.stringify(place));
  }
  if (
    api.SERVED_ORIGIN !== null &&
    typeof window !== "undefined" &&
    get(inviteLanding) === null &&
    shouldWritePath(window.location.pathname) &&
    window.location.pathname !== path
  ) {
    window.history.replaceState(window.history.state, "", path);
  }
}

function applyAccount(account: Account): void {
  app.update((state) => {
    if (state.user?.id !== account.user.id) {
      return state;
    }
    return {
      ...replaceUser(state, account.user),
      account,
      isInstanceAdmin: account.is_instance_admin,
    };
  });
}

function authFailure(mode: "login" | "register", failure: unknown, withCode = false): string {
  if (!(failure instanceof api.ApiError)) {
    return describe(failure);
  }
  if (CODE_FAILURES[failure.code ?? 0] !== undefined) {
    return CODE_FAILURES[failure.code ?? 0];
  }
  if (failure.status === 429) {
    if (mode === "register") {
      return "Trop d'inscriptions récentes sur ce serveur, réessayez plus tard";
    }
    return withCode
      ? "Trop d'essais faux sur ce compte (mot de passe ou code) : vérifiez-les, ou réessayez dans 15 minutes au plus ; si ce n'est pas vous, changez votre mot de passe"
      : "Trop de demandes de connexion depuis ce poste : attendez quelques minutes avant de réessayer";
  }
  if (failure.status === 403 && failure.code === api.HTTPS_REQUIRED_CODE) {
    return "Ce serveur ne répond qu'en HTTPS : utilisez son adresse https://";
  }
  if (mode === "login") {
    if (failure.status === 401 && failure.code === api.MFA_INVALID_CODE) {
      return "Code de vérification invalide";
    }
    if (failure.status === 403) {
      return "Compte désactivé";
    }
    return failure.status === 401 ? "Nom d'utilisateur ou mot de passe incorrect" : describe(failure);
  }
  if (failure.status === 403) {
    return get(app).instance?.registration_mode === "closed"
      ? "Les inscriptions sont fermées sur ce serveur"
      : "Inscription refusée : code d'invitation invalide, expiré ou épuisé";
  }
  if (failure.status === 400) {
    return /taken/i.test(failure.message)
      ? "Ce nom d'utilisateur est déjà pris"
      : "Nom d'utilisateur : 2 à 32 lettres, chiffres, « _ », « - » ou « . » ; mot de passe : 12 à 128 caractères";
  }
  return describe(failure);
}

export async function loadInstance(serverUrl: string): Promise<void> {
  instanceEpoch += 1;
  const epoch = instanceEpoch;
  let info: InstanceInfo | null = null;
  let reachable = true;
  try {
    info = await api.fetchInstance(serverUrl);
  } catch (failure) {
    info = null;
    reachable = !(failure instanceof TypeError);
  }
  if (epoch === instanceEpoch) {
    app.update((state) => ({ ...state, instance: info, instanceReachable: reachable }));
  }
}

export function restoreSession(): Promise<void> {
  const storedUrl = api.SERVED_ORIGIN === null ? recall(BASE_URL_KEY) : null;
  const storedToken = recall(TOKEN_KEY);
  if (storedUrl !== null) {
    try {
      api.configure({ baseUrl: storedUrl });
      app.update((state) => ({ ...state, baseUrl: api.getBaseUrl() }));
    } catch (failure) {
      remember(BASE_URL_KEY, null);
      remember(TOKEN_KEY, null);
      app.update((state) => ({
        ...state,
        error: `Adresse mémorisée oubliée (${storedUrl}) : ${describe(failure)}`,
      }));
      return Promise.resolve();
    }
  }
  if (storedToken === null || get(app).user !== null) {
    return Promise.resolve();
  }
  api.configure({ token: storedToken, refresh: recall(REFRESH_KEY), account: recall(ACTIVE_KEY) });
  app.update((state) => ({ ...state, token: storedToken }));
  scheduleRefresh(storedExpiry() ?? 0);
  restoreAttempts = 0;
  return resumeStoredSession(storedToken, api.getBaseUrl());
}

function stillRestoring(storedToken: string, baseUrl: string): boolean {
  return (
    get(app).user === null &&
    recall(TOKEN_KEY) === storedToken &&
    api.getToken() === storedToken &&
    api.getBaseUrl() === baseUrl
  );
}

async function resumeStoredSession(storedToken: string, baseUrl: string): Promise<void> {
  try {
    const user = await api.me();
    restoreAttempts = 0;
    await startSession(api.getToken() ?? storedToken, user);
  } catch (failure) {
    if (failure instanceof api.UnreachableError && stillRestoring(storedToken, baseUrl)) {
      const wait = RESTORE_RETRY_MS[Math.min(restoreAttempts, RESTORE_RETRY_MS.length - 1)];
      restoreAttempts += 1;
      app.update((state) => ({
        ...state,
        error: "Serveur injoignable : nouvelle tentative de connexion automatique dans quelques secondes",
      }));
      setTimeout(() => {
        if (stillRestoring(storedToken, baseUrl)) {
          void resumeStoredSession(storedToken, baseUrl);
        }
      }, wait);
      return;
    }
    if (!sessionExpired(failure)) {
      app.update((state) => ({ ...state, error: describe(failure) }));
    }
  }
}

export async function signIn(
  mode: "login" | "register",
  baseUrl: string,
  username: string,
  password: string,
  inviteCode: string | null = null,
  totpCode: string | null = null,
): Promise<boolean> {
  const outcome = await run(async () => {
    api.configure({ baseUrl });
    remember(BASE_URL_KEY, api.getBaseUrl());
    app.update((state) => ({ ...state, baseUrl: api.getBaseUrl() }));
    const name = username.trim();
    const code = compactCode(totpCode ?? "");
    let session: api.Session;
    const server = api.getBaseUrl();
    try {
      session =
        mode === "register"
          ? await api.register(name, password, inviteCode)
          : await api.login(name, password, code === "" ? undefined : code, recallDevice(server, name));
    } catch (failure) {
      if (mode === "login" && mfaRequired(failure)) {
        app.update((state) => ({ ...state, mfaChallenge: name, error: null }));
        return false;
      }
      throw new Error(authFailure(mode, failure, code !== ""));
    }
    rememberDevice(server, name, session.device_token);
    keepSession(session);
    await startSession(session.token, session.user);
    if (recall(VAULT_KEY) !== null || recall(ADDING_KEY) !== null) {
      void import("./accounts").then((accounts) => accounts.enroll(session));
    }
    return true;
  });
  return outcome === true;
}

function mfaRequired(failure: unknown): boolean {
  return (
    failure instanceof api.ApiError && failure.status === 401 && failure.code === api.MFA_REQUIRED_CODE
  );
}

export function leaveSession(): void {
  dropSession(null);
}

export async function enterSession(session: api.Session): Promise<void> {
  api.configure({
    token: session.token,
    refresh: api.SERVED_ORIGIN === null ? (session.refresh_token ?? null) : null,
  });
  keepSession(session);
  await startSession(session.token, session.user);
}

export function dismissMfaChallenge(): void {
  if (get(app).mfaChallenge !== null) {
    app.update((state) => ({ ...state, mfaChallenge: null }));
  }
}

export async function signOut(): Promise<void> {
  const leaving = get(app).user?.id;
  try {
    await api.logout();
  } catch {
    api.configure({ token: null });
  }
  if (leaving !== undefined && recall(VAULT_KEY) !== null) {
    void import("./accounts").then((accounts) => accounts.forgetSignedOut(leaving));
  }
  dropSession(null);
}

export async function switchServer(serverUrl: string): Promise<string | null> {
  let target: string;
  try {
    target = api.normalizeBaseUrl(serverUrl);
    await api.fetchInstance(target);
  } catch (failure) {
    return describe(failure);
  }
  if (target === api.getBaseUrl()) {
    return null;
  }
  const signedIn = get(app).user !== null;
  if (signedIn) {
    try {
      await api.logout();
    } catch {
      api.configure({ token: null });
    }
  }
  api.configure({ baseUrl: target });
  remember(BASE_URL_KEY, api.getBaseUrl());
  app.update((state) => ({ ...state, baseUrl: api.getBaseUrl(), instance: null }));
  if (signedIn) {
    dropSession(null);
  }
  await loadInstance(api.getBaseUrl());
  return null;
}

export function holdPushToTalk(held: boolean): void {
  if (held) {
    pushToTalk?.press();
  } else {
    pushToTalk?.lift();
  }
}

export async function refreshGuilds(): Promise<void> {
  await run(loadGuilds);
}

export function failureText(failure: unknown): string {
  return describe(failure);
}

export function codeFailure(failure: unknown): string | null {
  if (!(failure instanceof api.ApiError)) {
    return null;
  }
  const known = CODE_FAILURES[failure.code ?? 0];
  if (known !== undefined) {
    return known;
  }
  return failure.status === 403 ? "Action refusée : il vous manque la permission nécessaire." : null;
}

export function showDiscover(): void {
  app.update((state) => ({ ...state, mode: "discover", profileCard: null }));
}

export function adoptGuild(guild: Guild): void {
  app.update((state) => {
    if (state.guilds.some((existing) => existing.id === guild.id)) {
      return state;
    }
    return { ...state, guilds: [...state.guilds, guild] };
  });
}

export async function addGuild(
  name: string,
  template: api.GuildTemplate | null = null,
  icon: File | null = null,
): Promise<Attempt<Guild>> {
  return attempt(async () => {
    let guild = await api.createGuild(name, template);
    if (icon !== null) {
      guild = await api.uploadGuildArtwork(guild.id, "icon", icon).catch(() => guild);
    }
    adoptGuild(guild);
    await openGuild(guild.id);
    return guild;
  });
}

function pendingInvite(): InviteLanding | null {
  if (typeof window === "undefined") {
    return null;
  }
  const visited = invitePathCode(window.location.pathname);
  if (visited !== null) {
    return { code: visited, stage: "card", error: null };
  }
  let held: string | null;
  try {
    held = sessionStorage.getItem(PENDING_INVITE_KEY);
  } catch {
    held = null;
  }
  return held !== null && isInviteCode(held) ? { code: held, stage: "login", error: null } : null;
}

export const inviteLanding = writable<InviteLanding | null>(pendingInvite());

function holdInvite(code: string | null): void {
  try {
    if (code === null) {
      sessionStorage.removeItem(PENDING_INVITE_KEY);
    } else {
      sessionStorage.setItem(PENDING_INVITE_KEY, code);
    }
  } catch {
    return;
  }
}

export function openInviteLanding(code: string): void {
  if (isInviteCode(code)) {
    inviteLanding.set({ code, stage: "card", error: null });
  }
}

export function closeInviteLanding(): void {
  holdInvite(null);
  if (invitePathCode(window.location.pathname) !== null) {
    window.history.replaceState(null, "", "/");
  }
  inviteLanding.set(null);
}

export function requestInviteLogin(): void {
  const current = get(inviteLanding);
  if (current !== null) {
    holdInvite(current.code);
    inviteLanding.set({ ...current, stage: "login", error: null });
  }
}

export function showInviteCard(): void {
  inviteLanding.update((current) => (current === null ? null : { ...current, stage: "card" }));
}

export async function redeemInvite(input: string): Promise<InviteOutcome> {
  const code = inviteCodeFrom(input);
  if (code === null) {
    return { ok: false, invalid: true, error: INVITE_INVALID };
  }
  try {
    const accepted = await api.joinInvite(code);
    const joined = accepted.guild;
    const guilds = joined === undefined ? await api.listGuilds() : null;
    app.update((state) => {
      if (guilds !== null) {
        return { ...state, guilds };
      }
      return joined === undefined || state.guilds.some((guild) => guild.id === joined.id)
        ? state
        : { ...state, guilds: [...state.guilds, joined] };
    });
    await openGuild(accepted.guild_id);
    if (accepted.joined === true) {
      onboardingPanel.set({ guildId: accepted.guild_id, mode: "welcome" });
    }
    return { ok: true, guildId: accepted.guild_id };
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, invalid: false, error: SESSION_EXPIRED };
    }
    if (failure instanceof api.ApiError && (failure.status === 404 || failure.status === 410)) {
      return { ok: false, invalid: true, error: INVITE_INVALID };
    }
    if (failure instanceof api.ApiError && failure.status === 403) {
      return { ok: false, invalid: false, error: CODE_FAILURES[failure.code ?? 0] ?? "Vous ne pouvez pas rejoindre ce serveur" };
    }
    return { ok: false, invalid: false, error: describe(failure) };
  }
}

export async function acceptInvite(input: string): Promise<boolean> {
  const outcome = await redeemInvite(input);
  if (!outcome.ok) {
    app.update((state) => (state.user === null ? state : { ...state, error: outcome.error }));
  }
  return outcome.ok;
}

export async function confirmInvite(): Promise<void> {
  const current = get(inviteLanding);
  if (current === null || current.stage === "joining" || get(app).user === null) {
    return;
  }
  inviteLanding.set({ ...current, stage: "joining", error: null });
  const outcome = await redeemInvite(current.code);
  if (get(inviteLanding)?.code !== current.code) {
    return;
  }
  if (outcome.ok) {
    closeInviteLanding();
    return;
  }
  holdInvite(null);
  inviteLanding.set({ code: current.code, stage: "card", error: outcome.error });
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
  app.update((state) => ({ ...state, mode: "home", profileCard: null }));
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
  return arrangeChannels(placements);
}

export async function arrangeChannels(placements: api.ChannelPlacement[]): Promise<boolean> {
  const guildId = get(app).activeGuildId;
  if (guildId === null || placements.length === 0) {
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

export async function loadNewerMessages(): Promise<void> {
  const channelId = get(app).activeChannelId;
  if (channelId !== null) {
    await run(() => loadNewer(channelId));
  }
}

export async function showLatestMessages(): Promise<void> {
  const channelId = get(app).activeChannelId;
  if (channelId !== null) {
    await run(() => openChannel(channelId));
  }
}

function highlight(kind: ConversationKind, messageId: Id | null): void {
  app.update((state) =>
    kind === "channel"
      ? { ...state, highlightedMessageId: messageId }
      : { ...state, dmHighlightedMessageId: messageId },
  );
  if (highlightTimer !== null) {
    clearTimeout(highlightTimer);
    highlightTimer = null;
  }
  if (messageId === null) {
    return;
  }
  highlightTimer = setTimeout(() => {
    highlightTimer = null;
    app.update((state) => ({
      ...state,
      highlightedMessageId:
        state.highlightedMessageId === messageId ? null : state.highlightedMessageId,
      dmHighlightedMessageId:
        state.dmHighlightedMessageId === messageId ? null : state.dmHighlightedMessageId,
    }));
  }, HIGHLIGHT_MS);
}

function detachedWindow(
  state: AppState,
  conversationId: Id,
  listed: Array<{ id: Id }>,
  messageId: Id,
): { historyComplete: boolean; newerAvailable: boolean } {
  const index = listed.findIndex((message) => message.id === messageId);
  const last = listed[listed.length - 1]?.id;
  const mark = state.readStates[conversationId];
  const following = index < 0 ? 0 : listed.length - 1 - index;
  const newerAvailable =
    mark === undefined || mark.lastMessageId === null
      ? following > 0
      : behindPresent(state, conversationId, last);
  return { historyComplete: index === 0, newerAvailable };
}

export async function jumpToMessage(channelId: Id, messageId: Id): Promise<void> {
  await run(async () => {
    const current = get(app);
    const loaded =
      current.activeChannelId === channelId &&
      current.messages.some((message) => message.id === messageId);
    if (!loaded) {
      const switching = current.activeChannelId !== channelId;
      if (switching) {
        app.update((state) => {
          const mark = state.readStates[channelId];
          return {
            ...state,
            ...emptyChannelView(channelId),
            unreadMarkerId: unreadMarker(mark, isUnread(mark)),
          };
        });
      }
      const [around, access] = await Promise.all([
        api.listMessages(channelId, { around: messageId }, HISTORY_PAGE),
        switching ? api.channelPermissions(channelId) : Promise.resolve(null),
      ]);
      app.update((state) => {
        if (state.activeChannelId !== channelId) {
          return state;
        }
        const span = detachedWindow(state, channelId, around, messageId);
        return {
          ...state,
          ...span,
          messages: channelWindow(state, channelId, around, span.historyComplete, span.newerAvailable),
          channelPermissions:
            access === null ? state.channelPermissions : previewed(state, channelId, access.permissions),
        };
      });
      if (switching && get(app).pinsOpen && get(app).activeChannelId === channelId) {
        await loadPins(channelId);
      }
    }
    const after = get(app);
    const found =
      after.activeChannelId === channelId &&
      after.messages.some((message) => message.id === messageId);
    highlight("channel", found ? messageId : null);
  });
}

export async function revealMessage(
  guildId: Id | null,
  channelId: Id,
  messageId: Id,
): Promise<void> {
  await run(async () => {
    const state = get(app);
    if (guildId !== null && state.activeGuildId !== guildId) {
      if (!state.guilds.some((guild) => guild.id === guildId)) {
        return;
      }
      await openGuild(guildId, channelId);
    } else if (state.mode !== "guild") {
      app.update((current) => ({ ...current, mode: "guild" }));
    }
  });
  if (get(app).mode === "guild") {
    await jumpToMessage(channelId, messageId);
  }
}

export async function openChannelLink(channelId: Id): Promise<void> {
  const state = get(app);
  const channel = state.channels.find((entry) => entry.id === channelId);
  if (channel === undefined || channel.kind !== "text") {
    return;
  }
  if (state.mode !== "guild") {
    app.update((current) => ({ ...current, mode: "guild" }));
  }
  await selectChannel(channelId);
}

export function acknowledgeChannel(): void {
  const { activeChannelId: channelId, readStates, newerAvailable, mode, manualUnreadId } = get(app);
  if (channelId === null || mode !== "guild" || newerAvailable || manualUnreadId !== null) {
    return;
  }
  const mark = readStates[channelId];
  if (mark === undefined || !isUnread(mark) || !claimAck("channel", channelId, mark)) {
    return;
  }
  app.update((state) => markRead(state, channelId));
  requestAck("channel", channelId);
}

export async function markChannelRead(): Promise<void> {
  const channelId = get(app).activeChannelId;
  if (channelId === null) {
    return;
  }
  app.update((state) => ({ ...markRead(state, channelId), unreadMarkerId: null, manualUnreadId: null }));
  await sendAck("channel", channelId);
}

function pendingRead(mark: ReadMark | undefined): boolean {
  return mark !== undefined && (isUnread(mark) || mark.mentionCount > 0 || mark.unreadCount > 0);
}

export function markOpenConversationRead(): boolean {
  const state = get(app);
  if (state.user === null) {
    return false;
  }
  if (state.mode === "guild" && state.activeChannelId !== null) {
    if (!pendingRead(state.readStates[state.activeChannelId]) && state.unreadMarkerId === null) {
      return false;
    }
    void markChannelRead();
    return true;
  }
  if (state.mode === "home" && state.activeDmId !== null) {
    if (!pendingRead(state.readStates[state.activeDmId]) && state.dmUnreadMarkerId === null) {
      return false;
    }
    void markDmRead();
    return true;
  }
  return false;
}

export function editLastMessage(kind: ConversationKind): boolean {
  const state = get(app);
  const selfId = state.user?.id;
  if (selfId === undefined) {
    return false;
  }
  const listed: Array<Message | DmMessage> =
    kind === "channel"
      ? state.mode === "guild"
        ? state.messages.filter((message) => message.channel_id === state.activeChannelId)
        : []
      : state.mode === "home"
        ? state.dmMessages.filter((message) => message.dm_id === state.activeDmId)
        : [];
  const own = lastEditable(listed, selfId) ?? undefined;
  if (own === undefined) {
    return false;
  }
  editNonce += 1;
  const nonce = editNonce;
  app.update((current) => ({ ...current, editRequest: { messageId: own.id, nonce } }));
  return true;
}

export function settleEditRequest(nonce: number): void {
  app.update((state) =>
    state.editRequest?.nonce === nonce ? { ...state, editRequest: null } : state,
  );
}

export async function goToChannel(guildId: Id, channelId: Id): Promise<void> {
  const state = get(app);
  if (!state.guilds.some((guild) => guild.id === guildId)) {
    return;
  }
  if (state.activeGuildId !== guildId || state.channels.length === 0) {
    await run(() => openGuild(guildId, channelId));
    return;
  }
  if (state.mode !== "guild") {
    app.update((current) => ({ ...current, mode: "guild", profileCard: null }));
  }
  await selectChannel(channelId);
}

export function notifyTyping(): void {
  const channelId = get(app).activeChannelId;
  if (channelId !== null) {
    void api.sendTyping(channelId).catch(() => undefined);
  }
}

export function uploadLimit(): number {
  const { account, instance } = get(app);
  return account?.max_file_bytes ?? instance?.max_file_bytes ?? api.UPLOAD_MAX_BYTES;
}

function tooLarge(): string {
  return `Fichier trop volumineux (${formatBytes(uploadLimit())} au maximum) ou espace de stockage épuisé`;
}

function uploadFailure(failure: unknown): string {
  if (failure instanceof api.ApiError) {
    if (failure.status === 413) {
      return tooLarge();
    }
    if (failure.status === 403) {
      return "Vous n'avez pas la permission de joindre des fichiers ici";
    }
    if (failure.status === 429) {
      return "Trop d'envois, réessayez dans un instant";
    }
    if (failure.status === api.UPLOAD_ABORTED) {
      return "Envoi annulé";
    }
  }
  return describe(failure);
}

export function startUpload(
  target: UploadTarget,
  file: File,
  onProgress: (fraction: number) => void,
  voice: VoiceNote | null = null,
  spoiler = false,
): UploadTask {
  const refused = (error: string): UploadTask => ({
    done: Promise.resolve({ attachment: null, error }),
    abort: () => undefined,
  });
  if (file.size === 0) {
    return refused("Fichier vide");
  }
  if (file.size > uploadLimit()) {
    explainWithNotice(
      "channelId" in target ? "channel" : "dm",
      "channelId" in target ? target.channelId : target.dmId,
      new api.ApiError(413, null, "payload too large"),
    );
    return refused(`Fichier trop volumineux (${formatBytes(uploadLimit())} au maximum)`);
  }
  let handle: api.UploadHandle;
  try {
    handle = api.uploadFile(target, file, onProgress, voice, spoiler);
  } catch (failure) {
    return refused(describe(failure));
  }
  const done = handle.done.then(
    (uploaded): UploadOutcome => {
      const attachment = readAttachment(uploaded);
      return attachment === null
        ? { attachment: null, error: "Réponse illisible du serveur" }
        : { attachment, error: null };
    },
    (failure: unknown): UploadOutcome => {
      if (failure instanceof api.ApiError && failure.status === 401 && get(app).token !== null) {
        dropSession("Session expirée, reconnectez-vous");
      }
      if (failure instanceof api.ApiError && failure.status === 413) {
        explainWithNotice(
          "channelId" in target ? "channel" : "dm",
          "channelId" in target ? target.channelId : target.dmId,
          failure,
        );
      }
      return { attachment: null, error: uploadFailure(failure) };
    },
  );
  return { done, abort: handle.abort };
}

export function discardUpload(attachmentId: Id): void {
  void api.deleteUpload(attachmentId).catch(() => undefined);
}

export async function refreshAttachments(messageId: Id): Promise<boolean> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  try {
    const listed = readAttachments(await api.listAttachments(target.channel_id, messageId));
    app.update((state) =>
      patchMessage(state, messageId, (message) => ({ ...message, attachments: listed })),
    );
    return true;
  } catch {
    return false;
  }
}

export async function fetchReactors(messageId: Id, emoji: string): Promise<Reactors | null> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return null;
  }
  try {
    const listed = await api.listReactionUsers(target.channel_id, messageId, emoji);
    return describeReactors(listed);
  } catch {
    return null;
  }
}

function describeReactors(listed: api.ReactionUsers): Reactors {
  const state = get(app);
  const users = readUsers(listed.users);
  return {
    count: Math.max(count(listed.count), users.length),
    names: users.map((user) => displayName(findUser(state, user.id) ?? user)),
  };
}

export function setReplyTarget(message: Message | null): void {
  app.update((state) => ({ ...state, replyTo: message }));
}

function withOwnMessage(
  state: AppState,
  conversationId: Id,
  guildId: Id | null,
  messageId: Id,
): Record<Id, ReadMark> {
  const mark = state.readStates[conversationId] ?? emptyMark(guildId);
  return {
    ...state.readStates,
    [conversationId]: {
      ...mark,
      lastMessageId: latestId(mark.lastMessageId, messageId),
      lastReadId: latestId(mark.lastReadId, messageId),
      unreadCount: mark.guildId === null && guildId === null ? 0 : mark.unreadCount,
    },
  };
}

function showChannelMessage(channelId: Id, replyId: Id | null, message: Message): void {
  app.update((state) => {
    const known = state.messages.some((existing) => existing.id === message.id);
    const replyTo = replyId !== null && state.replyTo?.id === replyId ? null : state.replyTo;
    const readStates = withOwnMessage(state, channelId, channelGuild(state, channelId), message.id);
    if (state.activeChannelId !== channelId || known || state.newerAvailable) {
      return { ...state, replyTo, readStates };
    }
    return { ...state, replyTo, readStates, messages: [...state.messages, message] };
  });
  const { newerAvailable, activeChannelId } = get(app);
  if (newerAvailable && activeChannelId === channelId) {
    void run(() => openChannel(channelId));
  }
}

function showDirectMessage(dmId: Id, replyId: Id | null, message: DmMessage): void {
  app.update((state) => {
    const known = state.dmMessages.some((existing) => existing.id === message.id);
    const dmReplyTo =
      replyId !== null && state.dmReplyTo?.id === replyId ? null : state.dmReplyTo;
    const readStates = withOwnMessage(state, dmId, null, message.id);
    if (state.activeDmId !== dmId || known || state.dmNewerAvailable) {
      return { ...state, dmReplyTo, readStates };
    }
    return { ...state, dmReplyTo, readStates, dmMessages: [...state.dmMessages, message] };
  });
  const { dmNewerAvailable, dms, activeDmId } = get(app);
  const channel = dms.find((entry) => entry.id === dmId);
  if (dmNewerAvailable && channel !== undefined && activeDmId === dmId) {
    void run(() => openDm(channel));
  }
}

function outboxPending(state: AppState): boolean {
  return state.outbox.some((item) => item.status !== "failed");
}

function persistOutbox(): void {
  if (outboxKey !== null) {
    saveOutbox(outboxKey, get(app).outbox);
  }
}

function updateOutbox(transform: (items: OutboxItem[]) => OutboxItem[]): void {
  app.update((state) => ({ ...state, outbox: transform(state.outbox) }));
  persistOutbox();
}

function patchOutboxItem(key: string, change: Partial<OutboxItem>): void {
  updateOutbox((items) => items.map((item) => (item.key === key ? { ...item, ...change } : item)));
}

function conversationAnchor(state: AppState, target: OutboxTarget): Id | null {
  const listed: Array<{ id: Id }> =
    target.kind === "channel"
      ? state.activeChannelId === target.id
        ? state.messages
        : []
      : state.activeDmId === target.id
        ? state.dmMessages
        : [];
  return latestId(state.readStates[target.id]?.lastMessageId ?? null, listed[listed.length - 1]?.id ?? null);
}

function queueMessage(
  target: OutboxTarget,
  body: string,
  text: string,
  replyId: Id | null,
  attachmentIds: Id[],
  uncertain: boolean,
  anchor: Id | null,
  options: api.SendOptions,
): boolean {
  const state = get(app);
  if (outboxFull(state.outbox)) {
    app.update((current) => ({
      ...current,
      error: "Trop de messages en attente de réseau : attendez la reconnexion avant d'en écrire d'autres",
    }));
    return false;
  }
  const item: OutboxItem = {
    key: newOutboxKey(),
    target,
    body,
    text,
    replyId,
    attachmentIds,
    silent: options.silent === true,
    ttlSecs: options.ttlSecs ?? null,
    ping: options.ping === true,
    anchor,
    uncertain,
    status: "waiting",
    error: null,
    createdAt: Date.now(),
  };
  app.update((current) => ({
    ...current,
    replyTo: target.kind === "channel" && replyId !== null && current.replyTo?.id === replyId ? null : current.replyTo,
    dmReplyTo: target.kind === "dm" && replyId !== null && current.dmReplyTo?.id === replyId ? null : current.dmReplyTo,
  }));
  updateOutbox((items) => [...items, item]);
  return true;
}

async function deliverOutboxItem(item: OutboxItem, claimed: Set<Id>): Promise<"delivered" | "offline" | string> {
  const selfId = get(app).user?.id;
  const cursor = item.anchor === null ? {} : { after: item.anchor };
  const matches = (message: { id: Id; author_id: Id; content: string }): boolean =>
    message.author_id === selfId &&
    message.content.trim() === item.body.trim() &&
    !claimed.has(message.id) &&
    (item.anchor === null || compareIds(message.id, item.anchor) > 0);
  try {
    if (item.target.kind === "channel") {
      const channelId = item.target.id;
      if (item.uncertain) {
        const found = (await api.listMessages(channelId, cursor, HISTORY_PAGE)).find(matches);
        if (found !== undefined) {
          claimed.add(found.id);
          showChannelMessage(channelId, item.replyId, found);
          return "delivered";
        }
      }
      const sent = await api.sendMessage(channelId, item.body, item.replyId, item.attachmentIds, {
        silent: item.silent,
        ttlSecs: item.ttlSecs,
        ping: item.ping === true,
      });
      holdSlowmode(channelId, slowmodeOf(get(app), channelId));
      claimed.add(sent.id);
      showChannelMessage(channelId, item.replyId, sent);
      return "delivered";
    }
    const dmId = item.target.id;
    if (item.uncertain) {
      const found = (await api.listDmMessages(dmId, cursor, HISTORY_PAGE)).find(matches);
      if (found !== undefined) {
        claimed.add(found.id);
        showDirectMessage(dmId, item.replyId, found);
        return "delivered";
      }
    }
    const sent = await api.sendDmMessage(dmId, item.body, item.replyId, item.attachmentIds, {
      silent: item.silent,
      ttlSecs: item.ttlSecs,
      ping: item.ping === true,
    });
    claimed.add(sent.id);
    showDirectMessage(dmId, item.replyId, sent);
    return "delivered";
  } catch (failure) {
    if (failure instanceof api.UnreachableError) {
      return "offline";
    }
    if (sessionExpired(failure)) {
      return SESSION_EXPIRED;
    }
    return describe(failure);
  }
}

async function drainOutbox(): Promise<void> {
  const claimed = new Set<Id>();
  for (;;) {
    const state = get(app);
    const item = state.outbox.find((entry) => entry.status !== "failed");
    if (state.user === null || item === undefined || item.status !== "waiting") {
      return;
    }
    const key = item.key;
    patchOutboxItem(key, { status: "sending", error: null });
    const outcome = await deliverOutboxItem(item, claimed);
    if (get(app).user === null) {
      return;
    }
    if (outcome === "delivered") {
      updateOutbox((items) => items.filter((entry) => entry.key !== key));
      continue;
    }
    if (outcome === "offline") {
      patchOutboxItem(key, { status: "waiting", uncertain: true });
      retryOutboxSoon();
      return;
    }
    patchOutboxItem(key, { status: "failed", error: outcome, uncertain: false });
    return;
  }
}

async function flushOutbox(): Promise<void> {
  if (outboxFlushing) {
    outboxAgain = true;
    return;
  }
  outboxFlushing = true;
  try {
    do {
      outboxAgain = false;
      await drainOutbox();
    } while (outboxAgain);
  } finally {
    outboxFlushing = false;
  }
}

function retryOutboxSoon(): void {
  if (outboxRetryTimer !== null) {
    return;
  }
  outboxRetryTimer = setTimeout(() => {
    outboxRetryTimer = null;
    const state = get(app);
    if (state.user !== null && state.gatewayStatus === "online" && outboxPending(state)) {
      void flushOutbox();
    }
  }, OUTBOX_RETRY_MS);
}

function scheduleOutboxFlush(): void {
  setTimeout(() => {
    void pendingReload
      .catch(() => undefined)
      .then(() => {
        const state = get(app);
        if (state.outbox.length > 0 && state.gatewayStatus === "online") {
          void flushOutbox();
        }
      });
  }, 0);
}

export function retryOutboxItem(key: string): void {
  const item = get(app).outbox.find((entry) => entry.key === key);
  if (item === undefined || item.status === "sending") {
    return;
  }
  if (item.status === "failed") {
    patchOutboxItem(key, { status: "waiting", error: null });
  }
  void flushOutbox();
}

export function cancelOutboxItem(key: string): void {
  const item = get(app).outbox.find((entry) => entry.key === key);
  if (item === undefined || item.status === "sending") {
    return;
  }
  updateOutbox((items) => items.filter((entry) => entry.key !== key));
  if (get(app).gatewayStatus === "online") {
    void flushOutbox();
  }
}

export async function postMessage(
  content: string,
  attachmentIds: Id[] = [],
  options: api.SendOptions = {},
): Promise<boolean> {
  const state = get(app);
  const { activeChannelId: channelId, replyTo } = state;
  const flagged = stripSilentPrefix(content.trim());
  const text = flagged.text;
  const sending: api.SendOptions = {
    silent: options.silent === true || flagged.silent,
    ttlSecs: options.ttlSecs ?? null,
  };
  const body = tokenizeMentions(text, mentionDirectory(state));
  if (channelId === null || (body === "" && attachmentIds.length === 0)) {
    return false;
  }
  const replyId = replyTo !== null && replyTo.channel_id === channelId ? replyTo.id : null;
  sending.ping = replyId !== null && state.replyPing;
  const target: OutboxTarget = { kind: "channel", id: channelId, guildId: state.activeGuildId };
  const anchor = conversationAnchor(state, target);
  if (state.gatewayStatus !== "online" || outboxPending(state)) {
    const queued = queueMessage(target, body, text, replyId, attachmentIds, false, anchor, sending);
    if (queued && state.gatewayStatus === "online") {
      void flushOutbox();
    }
    return queued;
  }
  let message: Message;
  try {
    message = await api.sendMessage(channelId, body, replyId, attachmentIds, sending);
  } catch (failure) {
    if (failure instanceof api.UnreachableError) {
      const queued = queueMessage(target, body, text, replyId, attachmentIds, true, anchor, sending);
      retryOutboxSoon();
      return queued;
    }
    if (failure instanceof api.ApiError && failure.retryAfter !== null) {
      holdSlowmode(channelId, failure.retryAfter);
      explainWithNotice("channel", channelId, failure);
    } else if (failure instanceof api.ApiError && failure.status !== 401) {
      explainWithNotice("channel", channelId, failure);
    } else if (!sessionExpired(failure)) {
      app.update((current) => ({ ...current, error: describe(failure) }));
    }
    return false;
  }
  holdSlowmode(channelId, slowmodeOf(state, channelId));
  showChannelMessage(channelId, replyId, message);
  return true;
}

export function slowmodeOf(state: AppState, channelId: Id): number {
  const channel = state.channels.find((entry) => entry.id === channelId);
  const exempt =
    channelId !== state.activeChannelId ||
    grantsAny(state.channelPermissions, MANAGE_CHANNELS | MANAGE_MESSAGES);
  return channel === undefined || exempt ? 0 : (channel.slowmode_secs ?? 0);
}

function withEmojiTokens(state: AppState, text: string): string {
  const groups = usableEmojis(state.emojis, state.guilds, state.activeGuildId);
  return tokenizeEmojis(text, (name) => {
    const found = findCustom(groups, name);
    return found === null ? null : customToken(found);
  });
}

export async function reviseMessage(messageId: Id, content: string): Promise<boolean> {
  const target = findMessage(get(app), messageId);
  const body = tokenizeMentions(
    withEmojiTokens(get(app), content.trim()),
    mentionDirectory(get(app)),
  );
  if (target === null || (body === "" && (target.attachments ?? []).length === 0)) {
    return false;
  }
  const outcome = await run(async () => {
    const updated = await api.editMessage(target.channel_id, messageId, body);
    app.update((state) =>
      patchMessage(state, messageId, (message) => ({
        ...message,
        content: updated?.content ?? body,
        edited: true,
        mentions: updated?.mentions ?? message.mentions,
        mention_roles: updated?.mention_roles ?? message.mention_roles,
        mention_everyone: updated?.mention_everyone ?? message.mention_everyone,
        embeds: embedsOf(updated?.embeds),
      })),
    );
    return true;
  });
  return outcome === true;
}

export async function hideEmbeds(messageId: Id): Promise<boolean> {
  const state = get(app);
  const target = findMessage(state, messageId);
  const direct = target === null ? findDmMessage(state, messageId) : null;
  if (target === null && direct === null) {
    return false;
  }
  const hidden = { embeds: [], embeds_suppressed: true };
  const outcome = await run(async () => {
    if (target !== null) {
      await api.suppressEmbeds(target.channel_id, messageId);
      app.update((next) => patchMessage(next, messageId, (message) => ({ ...message, ...hidden })));
    } else if (direct !== null) {
      await api.suppressDmEmbeds(direct.dm_id, messageId);
      app.update((next) => patchDmMessage(next, messageId, (message) => ({ ...message, ...hidden })));
    }
    return true;
  });
  return outcome === true;
}

export function setShowEmbeds(shown: boolean): void {
  remember(EMBEDS_KEY, shown ? EMBEDS_ON : EMBEDS_OFF);
  app.update((state) => ({ ...state, showEmbeds: shown }));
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

export async function bulkDeleteMessages(channelId: Id, messageIds: Id[]): Promise<Attempt<number>> {
  if (messageIds.length < api.BULK_DELETE_MIN || messageIds.length > api.BULK_DELETE_MAX) {
    return {
      ok: false,
      error: `Sélectionnez entre ${api.BULK_DELETE_MIN} et ${api.BULK_DELETE_MAX} messages`,
    };
  }
  const outcome = await attempt(() => api.bulkDeleteMessages(channelId, messageIds), {
    400: `Sélection refusée : choisissez entre ${api.BULK_DELETE_MIN} et ${api.BULK_DELETE_MAX} messages du même salon`,
    403: "Vous n'avez plus la permission de gérer les messages de ce salon",
    404: "Salon introuvable : il a peut-être été supprimé",
    429: "Trop de suppressions à la suite, réessayez dans un instant",
  });
  if (!outcome.ok) {
    return outcome;
  }
  const deleted = entries(outcome.value?.ids).filter(api.isId);
  app.update((state) => deleted.reduce((next, messageId) => dropMessage(next, messageId), state));
  return { ok: true, value: deleted.length };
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

export async function runSearch(
  query: string,
  sort: SearchSort,
  filters: SearchFilters = get(app).search.filters ?? {},
  label = get(app).search.label,
): Promise<void> {
  const guildId = get(app).activeGuildId;
  const trimmed = query.trim();
  if (guildId === null || (trimmed === "" && Object.keys(filters).length === 0)) {
    return;
  }
  searchEpoch += 1;
  const epoch = searchEpoch;
  app.update((state) => ({
    ...state,
    search: { open: true, query: trimmed, sort, loading: true, total: 0, hits: [], filters, label },
  }));
  const results = await run(() =>
    api.searchMessages(guildId, { query: trimmed, sort, limit: SEARCH_PAGE, offset: 0, filters }),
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
      filters: search.filters,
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

export async function sendFriendRequest(username: string): Promise<Attempt<Relationship>> {
  const name = username.trim();
  if (name === "") {
    return { ok: false, error: "Saisissez un nom d'utilisateur." };
  }
  let relation: Relationship;
  try {
    relation = await api.requestFriendByName(name);
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, error: SESSION_EXPIRED };
    }
    return {
      ok: false,
      error:
        failure instanceof api.ApiError
          ? friendRequestFailure(failure.status, failure.code, failure.message)
          : describe(failure),
    };
  }
  app.update((state) => ({
    ...state,
    error: null,
    relationships: upsertRelationship(state.relationships, relation.user, relation.kind),
  }));
  return { ok: true, value: relation };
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
    const known = state.dms.some((existing) => existing.id === channel.id);
    const mark = state.readStates[channel.id];
    return {
      ...state,
      mode: "home",
      profileCard: null,
      dms: known ? state.dms : [channel, ...state.dms],
      ...emptyDmConversation(channel.id),
      dmUnreadMarkerId: unreadMarker(mark, (mark?.unreadCount ?? 0) > 0),
    };
  });
  const messages = await api.listDmMessages(channel.id, {}, HISTORY_PAGE);
  app.update((state) =>
    state.activeDmId === channel.id
      ? {
          ...state,
          dmMessages: dmWindow(state, channel.id, messages, messages.length < HISTORY_PAGE, false),
          dmHistoryComplete: messages.length < HISTORY_PAGE,
          dmNewerAvailable: false,
          readStates: withLatest(state, channel.id, null, messages[messages.length - 1]?.id),
        }
      : state,
  );
}

export async function openDirectMessage(userId: Id): Promise<boolean> {
  try {
    const channel = await api.openDm([userId]);
    await openDm(channel);
    return true;
  } catch (failure) {
    if (sessionExpired(failure)) {
      return false;
    }
    if (failure instanceof api.ApiError && failure.status === 403) {
      void import("./failureExplain")
        .then((kit) => kit.explainDmRefusal(userId, failure))
        .catch(() => app.update((current) => ({ ...current, error: describe(failure) })));
    } else {
      app.update((current) => ({ ...current, error: describe(failure) }));
    }
    return false;
  }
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

export async function showDmChannel(channel: DmChannel): Promise<boolean> {
  return (await run(async () => {
    await openDm(channel);
    return true;
  })) === true;
}

export function secretDm(state: AppState, dmId: Id): boolean {
  return state.dms.some((entry) => entry.id === dmId && entry.is_encrypted === true);
}

export function adoptDirectMessage(message: DmMessage): void {
  showDirectMessage(message.dm_id, message.reply_to ?? null, message);
}

export function sendGatewayOp(op: number, data: unknown): boolean {
  return gateway?.sendOp(op, data) === true;
}

export async function selectDm(dmId: Id): Promise<void> {
  const channel = get(app).dms.find((entry) => entry.id === dmId);
  if (channel === undefined) {
    return;
  }
  await run(() => openDm(channel));
}

export function showFriends(): void {
  app.update((state) => ({
    ...state,
    mode: "home",
    homeView: "friends",
    ...emptyDmConversation(null),
  }));
}

export function showSaved(): void {
  app.update((state) => ({
    ...state,
    mode: "home",
    homeView: "saved",
    ...emptyDmConversation(null),
  }));
}

export async function revealDmMessage(dmId: Id, messageId: Id): Promise<void> {
  const state = get(app);
  if (state.mode !== "home" || state.activeDmId !== dmId) {
    const channel = state.dms.find((entry) => entry.id === dmId);
    if (channel === undefined) {
      return;
    }
    await run(() => openDm(channel));
  }
  await jumpToDmMessage(messageId);
}

export async function postPoll(target: PollTarget, draft: PollDraft): Promise<boolean> {
  const sent = await run(() => api.sendPoll(target, draft));
  if (sent === undefined) {
    return false;
  }
  if (target.kind === "channel" && "channel_id" in sent) {
    showChannelMessage(target.channelId, null, sent);
  } else if (target.kind === "dm" && "dm_id" in sent) {
    showDirectMessage(target.dmId, null, sent);
  }
  return true;
}

export function setDmReplyTarget(message: DmMessage | null): void {
  app.update((state) => ({ ...state, dmReplyTo: message }));
}

export async function postDirectMessage(
  content: string,
  attachmentIds: Id[] = [],
  options: api.SendOptions = {},
): Promise<boolean> {
  const state = get(app);
  const { activeDmId: dmId, dmReplyTo } = state;
  const flagged = stripSilentPrefix(content.trim());
  const text = flagged.text;
  const sending: api.SendOptions = {
    silent: options.silent === true || flagged.silent,
    ttlSecs: options.ttlSecs ?? null,
  };
  const body = tokenizeMentions(text, dmMentionDirectory(state));
  if (dmId === null || (body === "" && attachmentIds.length === 0) || secretDm(state, dmId)) {
    return false;
  }
  const replyId = dmReplyTo !== null && dmReplyTo.dm_id === dmId ? dmReplyTo.id : null;
  sending.ping = replyId !== null && state.replyPing;
  const target: OutboxTarget = { kind: "dm", id: dmId };
  const anchor = conversationAnchor(state, target);
  if (state.gatewayStatus !== "online" || outboxPending(state)) {
    const queued = queueMessage(target, body, text, replyId, attachmentIds, false, anchor, sending);
    if (queued && state.gatewayStatus === "online") {
      void flushOutbox();
    }
    return queued;
  }
  let message: DmMessage;
  try {
    message = await api.sendDmMessage(dmId, body, replyId, attachmentIds, sending);
  } catch (failure) {
    if (failure instanceof api.UnreachableError) {
      const queued = queueMessage(target, body, text, replyId, attachmentIds, true, anchor, sending);
      retryOutboxSoon();
      return queued;
    }
    if (failure instanceof api.ApiError && failure.status !== 401) {
      explainWithNotice("dm", dmId, failure);
    } else if (!sessionExpired(failure)) {
      app.update((current) => ({ ...current, error: describe(failure) }));
    }
    return false;
  }
  showDirectMessage(dmId, replyId, message);
  return true;
}

export async function reviseDirectMessage(messageId: Id, content: string): Promise<boolean> {
  const target = findDmMessage(get(app), messageId);
  const body = tokenizeMentions(
    withEmojiTokens(get(app), content.trim()),
    dmMentionDirectory(get(app)),
  );
  if (target === null || (body === "" && (target.attachments ?? []).length === 0) || secretDm(get(app), target.dm_id)) {
    return false;
  }
  const outcome = await run(async () => {
    const updated = await api.editDmMessage(target.dm_id, messageId, body);
    app.update((state) =>
      patchDmMessage(state, messageId, (message) => ({
        ...message,
        content: updated?.content ?? body,
        edited: true,
        mentions: updated?.mentions ?? message.mentions,
        mention_everyone: updated?.mention_everyone ?? message.mention_everyone,
        embeds: embedsOf(updated?.embeds),
      })),
    );
    return true;
  });
  return outcome === true;
}

export async function removeDirectMessage(messageId: Id): Promise<boolean> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteDmMessage(target.dm_id, messageId);
    app.update((state) => dropDmMessage(state, messageId));
    return true;
  });
  return outcome === true;
}

export async function toggleDmReaction(messageId: Id, emoji: string): Promise<void> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return;
  }
  const active = (target.reactions ?? []).some((entry) => entry.emoji === emoji && entry.me);
  await run(async () => {
    const listed = active
      ? await api.removeDmReaction(target.dm_id, messageId, emoji)
      : await api.addDmReaction(target.dm_id, messageId, emoji);
    const reactions = readReactions(listed);
    app.update((state) =>
      patchDmMessage(state, messageId, (message) => ({ ...message, reactions })),
    );
  });
}

async function loadDmPins(dmId: Id): Promise<void> {
  const dmPins = await api.listDmPins(dmId);
  app.update((state) =>
    state.activeDmId === dmId && state.dmPinsOpen ? { ...state, dmPins } : state,
  );
}

export async function toggleDmPin(messageId: Id): Promise<void> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return;
  }
  const pinned = target.pinned !== true;
  await run(async () => {
    await api.setDmPinned(target.dm_id, messageId, pinned);
    app.update((state) => patchDmMessage(state, messageId, (message) => ({ ...message, pinned })));
    const { dmPinsOpen, activeDmId } = get(app);
    if (dmPinsOpen && activeDmId === target.dm_id) {
      await loadDmPins(target.dm_id);
    }
  });
}

export async function openDmPins(): Promise<void> {
  const dmId = get(app).activeDmId;
  if (dmId === null) {
    return;
  }
  app.update((state) => ({ ...state, dmPinsOpen: true, dmPins: [] }));
  await run(() => loadDmPins(dmId));
}

export function closeDmPins(): void {
  app.update((state) => ({ ...state, dmPinsOpen: false, dmPins: [] }));
}

export async function loadOlderDmMessages(): Promise<void> {
  const { activeDmId: dmId, dmMessages, dmHistoryComplete } = get(app);
  const oldest = withoutEphemerals(dmMessages)[0];
  if (dmId === null || dmHistoryComplete || oldest === undefined) {
    return;
  }
  await run(async () => {
    const older = await api.listDmMessages(dmId, { before: oldest.id }, HISTORY_PAGE);
    app.update((state) => {
      if (state.activeDmId !== dmId) {
        return state;
      }
      const kept = withoutEphemerals(state.dmMessages);
      const known = new Set(kept.map((message) => message.id));
      const fresh = older.filter((message) => !known.has(message.id));
      const complete = older.length < HISTORY_PAGE;
      return {
        ...state,
        dmMessages: dmWindow(state, dmId, [...fresh, ...kept], complete, state.dmNewerAvailable),
        dmHistoryComplete: complete,
      };
    });
  });
}

export async function loadNewerDmMessages(): Promise<void> {
  const { activeDmId: dmId, dmMessages, dmNewerAvailable } = get(app);
  const stored = withoutEphemerals(dmMessages);
  const newest = stored[stored.length - 1];
  if (dmId === null || !dmNewerAvailable || newest === undefined) {
    return;
  }
  await run(async () => {
    const newer = await api.listDmMessages(dmId, { after: newest.id }, HISTORY_PAGE);
    app.update((state) => {
      if (state.activeDmId !== dmId) {
        return state;
      }
      const kept = withoutEphemerals(state.dmMessages);
      const known = new Set(kept.map((message) => message.id));
      const merged = [...kept, ...newer.filter((message) => !known.has(message.id))];
      const last = merged[merged.length - 1]?.id;
      const behind =
        newer.length >= HISTORY_PAGE || (newer.length > 0 && behindPresent(state, dmId, last));
      return {
        ...state,
        dmMessages: dmWindow(state, dmId, merged, state.dmHistoryComplete, behind),
        dmNewerAvailable: behind,
      };
    });
  });
}

export async function showLatestDmMessages(): Promise<void> {
  const { activeDmId, dms } = get(app);
  const channel = dms.find((entry) => entry.id === activeDmId);
  if (channel !== undefined) {
    await run(() => openDm(channel));
  }
}

export async function jumpToDmMessage(messageId: Id): Promise<void> {
  await run(async () => {
    const { activeDmId: dmId, dmMessages } = get(app);
    if (dmId === null) {
      return;
    }
    if (!dmMessages.some((message) => message.id === messageId)) {
      const around = await api.listDmMessages(dmId, { around: messageId }, HISTORY_PAGE);
      app.update((state) => {
        if (state.activeDmId !== dmId) {
          return state;
        }
        const span = detachedWindow(state, dmId, around, messageId);
        return {
          ...state,
          dmMessages: dmWindow(state, dmId, around, span.historyComplete, span.newerAvailable),
          dmHistoryComplete: span.historyComplete,
          dmNewerAvailable: span.newerAvailable,
        };
      });
    }
    const after = get(app);
    const found =
      after.activeDmId === dmId && after.dmMessages.some((message) => message.id === messageId);
    highlight("dm", found ? messageId : null);
  });
}

export function acknowledgeDm(): void {
  const { activeDmId: dmId, readStates, dmNewerAvailable, mode, dmManualUnreadId } = get(app);
  if (dmId === null || mode !== "home" || dmNewerAvailable || dmManualUnreadId !== null) {
    return;
  }
  const mark = readStates[dmId];
  if (mark === undefined || (mark.unreadCount === 0 && !isUnread(mark))) {
    return;
  }
  if (!claimAck("dm", dmId, mark)) {
    return;
  }
  app.update((state) => markRead(state, dmId));
  requestAck("dm", dmId);
}

export async function markDmRead(): Promise<void> {
  const dmId = get(app).activeDmId;
  if (dmId === null) {
    return;
  }
  app.update((state) => ({ ...markRead(state, dmId), dmUnreadMarkerId: null, dmManualUnreadId: null }));
  await sendAck("dm", dmId);
}

export function notifyDmTyping(): void {
  const dmId = get(app).activeDmId;
  if (dmId !== null) {
    void api.sendDmTyping(dmId).catch(() => undefined);
  }
}

export async function refreshDmAttachments(messageId: Id): Promise<boolean> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  try {
    const listed = readAttachments(await api.listDmAttachments(target.dm_id, messageId));
    app.update((state) =>
      patchDmMessage(state, messageId, (message) => ({ ...message, attachments: listed })),
    );
    return true;
  } catch {
    return false;
  }
}

export async function fetchDmReactors(messageId: Id, emoji: string): Promise<Reactors | null> {
  const target = findDmMessage(get(app), messageId);
  if (target === null) {
    return null;
  }
  try {
    return describeReactors(await api.listDmReactionUsers(target.dm_id, messageId, emoji));
  } catch {
    return null;
  }
}

export async function openOverwriteEditor(channelId: Id): Promise<void> {
  app.update((state) => ({
    ...state,
    overwriteEditor: { channelId, loading: true, overwrites: [] },
  }));
  const listed = await run(() => api.listOverwrites(channelId));
  app.update((state) => {
    if (state.overwriteEditor?.channelId !== channelId) {
      return state;
    }
    const overwrites: ChannelOverwrite[] = [];
    for (const entry of entries(listed)) {
      const payload = record(entry);
      const overwrite = payload === null ? null : readOverwrite(payload);
      if (overwrite !== null) {
        overwrites.push(overwrite);
      }
    }
    return { ...state, overwriteEditor: { channelId, loading: false, overwrites } };
  });
}

export function closeOverwriteEditor(): void {
  app.update((state) => ({ ...state, overwriteEditor: null }));
}

export async function saveOverwrite(
  channelId: Id,
  targetId: Id,
  targetKind: OverwriteTarget,
  allow: number,
  deny: number,
): Promise<boolean> {
  const outcome = await run(async () => {
    const saved = await api.putOverwrite(channelId, targetId, targetKind, allow, deny);
    const overwrite: ChannelOverwrite = {
      channel_id: channelId,
      target_id: targetId,
      target_kind: targetKind,
      allow: count(saved?.allow ?? allow),
      deny: count(saved?.deny ?? deny),
    };
    app.update((state) => upsertOverwrite(state, overwrite));
    return true;
  });
  if (outcome === true && get(app).activeChannelId === channelId) {
    refreshChannelPermissions();
  }
  return outcome === true;
}

export async function resetOverwrite(channelId: Id, targetId: Id): Promise<boolean> {
  const outcome = await run(async () => {
    await api.deleteOverwrite(channelId, targetId);
    app.update((state) => dropOverwrite(state, channelId, targetId));
    return true;
  });
  if (outcome === true && get(app).activeChannelId === channelId) {
    refreshChannelPermissions();
  }
  return outcome === true;
}

export async function enableNotifications(): Promise<void> {
  const permission = await requestNotificationPermission();
  app.update((state) => {
    const notifications: NotificationSettings = {
      permission,
      desktop: true,
      sound: state.notifications.sound,
    };
    savePreferences({ desktop: notifications.desktop, sound: notifications.sound });
    return { ...state, notifications };
  });
}

export function setNotificationPreference(key: "desktop" | "sound", enabled: boolean): void {
  app.update((state) => {
    const notifications: NotificationSettings = {
      permission: notificationPermission(),
      desktop: key === "desktop" ? enabled : state.notifications.desktop,
      sound: key === "sound" ? enabled : state.notifications.sound,
    };
    savePreferences({ desktop: notifications.desktop, sound: notifications.sound });
    return { ...state, notifications };
  });
}

export function testNotificationSound(): Promise<boolean> {
  return previewSoundFx("chat.message");
}

function readIds(value: unknown): Id[] {
  return Array.from(new Set(entries(value).filter(api.isId)));
}

function readCloseFriends(value: unknown): Id[] {
  return Array.from(new Set(entries(value).filter(api.isId)));
}

function adoptCloseFriends(value: unknown): void {
  if (!Array.isArray(value)) {
    return;
  }
  const closeFriends = readCloseFriends(value);
  app.update((state) => ({ ...state, closeFriends }));
}

export async function setCloseFriend(userId: Id, close: boolean): Promise<boolean> {
  const outcome = await run(async () => {
    const listed = close ? await api.addCloseFriend(userId) : await api.removeCloseFriend(userId);
    adoptCloseFriends(listed);
    return true;
  });
  return outcome === true;
}

export function toggleCloseFriend(userId: Id): Promise<boolean> {
  return setCloseFriend(userId, !isCloseFriend(get(app), userId));
}

export async function setCustomStatus(status: CustomStatus | null): Promise<boolean> {
  const outcome = await run(async () => {
    const view = await api.updateStatus({ custom_status: status });
    const userId = get(app).user?.id;
    if (userId !== undefined) {
      app.update((state) => ({
        ...state,
        rich: { ...state.rich, [userId]: readRich({ ...view, status: "online" }) },
      }));
    }
    return true;
  });
  return outcome === true;
}

function flushActivities(): void {
  activityTimer = null;
  const payload = JSON.stringify(sharedActivities.list);
  const key = `${payload}|${sharedActivities.inGuilds}`;
  if (key === sharedActivities.sent) {
    return;
  }
  const sent = gateway?.sendPresenceUpdate({
    activities: sharedActivities.list,
    activities_in_guilds: sharedActivities.inGuilds,
  });
  if (sent === true) {
    sharedActivities = { ...sharedActivities, sent: key };
  }
}

function resendActivities(): void {
  sharedActivities = { ...sharedActivities, sent: sharedActivities.list.length === 0 ? `[]|${sharedActivities.inGuilds}` : "" };
  if (sharedActivities.list.length > 0) {
    flushActivities();
  }
}

export function shareActivities(list: UserActivity[], inGuilds: boolean): void {
  sharedActivities = { ...sharedActivities, list: list.slice(0, 2), inGuilds };
  if (activityTimer === null) {
    activityTimer = setTimeout(flushActivities, ACTIVITY_SETTLE_MS);
  }
}

export function richOf(state: AppState, userId: Id): RichPresence {
  return state.rich[userId] ?? NO_RICH;
}

export function setReceiveSystemAnnouncements(allowed: boolean): void {
  updateSettings({ ui: { receive_system_announcements: allowed } });
}

export function setDndAllowCloseFriends(allowed: boolean): void {
  updateSettings({ ui: { dnd_allow_close_friends: allowed } });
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
    account: state.account?.user.id === user.id ? { ...state.account, user } : state.account,
    members: state.members.map(swap),
    relationships: state.relationships.map((entry) => ({ ...entry, user: swap(entry.user) })),
    dms: state.dms.map((channel) => ({ ...channel, recipients: channel.recipients.map(swap) })),
    directory: { ...state.directory, [user.id]: user },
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

export function openProfile(userId: Id, x: number, y: number, intent?: "timeout"): void {
  app.update((state) => ({ ...state, profileCard: { userId, x, y, intent } }));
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
  if (voiceConnection !== null && rtc !== null) {
    rtc.setPeerVolume(voiceConnection, userId, bounded / 100);
  }
  scheduleVolumeSync();
}

function streamPresence(presence: VoicePresence | null, source: api.VideoSource) {
  const channelId = voiceTarget?.channelId ?? null;
  return {
    present: presence !== null,
    sameChannel: presence !== null && presence.channelId === channelId,
    broadcasting: presence !== null && broadcasts(presence, source),
  };
}

function markHeld(key: string, held: boolean, stream: MediaStream | null): void {
  app.update((state) => ({
    ...state,
    watching: state.watching.map((entry) =>
      streamKey(entry.userId, entry.source) === key
        ? { ...entry, held, stream: stream ?? entry.stream }
        : entry,
    ),
  }));
}

function endHold(key: string): void {
  const hold = streamHolds.get(key);
  if (hold !== undefined) {
    clearTimeout(hold.timer);
    streamHolds.delete(key);
  }
}

function dropWatched(keys: string[]): void {
  if (keys.length === 0) {
    return;
  }
  const gone = get(app).watching.filter((entry) => keys.includes(streamKey(entry.userId, entry.source)));
  for (const entry of gone) {
    endHold(streamKey(entry.userId, entry.source));
    if (voiceConnection !== null && rtc !== null) {
      rtc.unwatchVideo(voiceConnection, entry.userId, entry.source);
    }
  }
  app.update((state) => forgetWatched(state, state.watching.filter((entry) => gone.includes(entry))));
}

function resumeStream(entry: WatchedStream): void {
  const key = streamKey(entry.userId, entry.source);
  endHold(key);
  const stream =
    voiceConnection === null || rtc === null
      ? null
      : rtc.watchVideo(voiceConnection, entry.userId, entry.source, entry.quality);
  markHeld(key, false, stream);
}

function expireHold(key: string): void {
  if (!streamHolds.has(key)) {
    return;
  }
  const entry = get(app).watching.find((candidate) => streamKey(candidate.userId, candidate.source) === key);
  if (entry === undefined) {
    endHold(key);
    return;
  }
  const presence = get(app).voiceStates[entry.userId] ?? null;
  const since = streamHolds.get(key)?.since ?? null;
  const decision = holdDecision(streamPresence(presence, entry.source), since, Date.now());
  if (decision === "resume" || decision === "keep") {
    resumeStream(entry);
  } else {
    dropWatched([key]);
  }
}

function holdStream(entry: WatchedStream): void {
  const key = streamKey(entry.userId, entry.source);
  if (!streamHolds.has(key)) {
    streamHolds.set(key, {
      since: Date.now(),
      timer: setTimeout(() => expireHold(key), STREAM_HOLD_MS),
    });
  }
  if (!entry.held) {
    markHeld(key, true, null);
  }
}

function pruneWatching(userId: Id, presence: VoicePresence | null): void {
  const now = Date.now();
  const gone: string[] = [];
  for (const entry of get(app).watching) {
    if (entry.userId !== userId) {
      continue;
    }
    const key = streamKey(entry.userId, entry.source);
    const decision = holdDecision(streamPresence(presence, entry.source), streamHolds.get(key)?.since ?? null, now);
    if (decision === "drop") {
      gone.push(key);
    } else if (decision === "hold") {
      holdStream(entry);
    } else if (decision === "resume") {
      resumeStream(entry);
    }
  }
  dropWatched(gone);
}

function forgetWatched(state: AppState, gone: WatchedStream[]): AppState {
  const watching = state.watching.filter((entry) => !gone.includes(entry));
  const focused = watching.some((entry) => streamKey(entry.userId, entry.source) === state.focusedStream);
  return {
    ...state,
    watching,
    focusedStream: focused
      ? state.focusedStream
      : watching.length > 0
        ? streamKey(watching[0].userId, watching[0].source)
        : null,
  };
}

function shareFailure(failure: unknown): string {
  if (failure instanceof Error && failure.name === "ScreenShareError") {
    return failure.message;
  }
  if (failure instanceof api.ApiError && failure.status === 403) {
    return "Vous n'avez pas la permission de diffuser de la vidéo dans ce salon (permission « Partager son écran »)";
  }
  if (failure instanceof DOMException && failure.name === "NotAllowedError") {
    return "Capture refusée par le navigateur";
  }
  return describe(failure);
}

async function refreshStreamPermission(): Promise<void> {
  const { channelId, guildId } = get(app).voice;
  if (channelId === null) {
    return;
  }
  if (guildId === null) {
    app.update((state) =>
      state.voice.channelId === channelId
        ? { ...state, voice: { ...state.voice, canStream: true } }
        : state,
    );
    return;
  }
  try {
    const access = await api.channelPermissions(channelId);
    app.update((state) =>
      state.voice.channelId === channelId
        ? { ...state, voice: { ...state.voice, canStream: grants(access.permissions, STREAM) } }
        : state,
    );
  } catch {
    return;
  }
}

async function beginBroadcast(
  source: api.VideoSource,
  capture: (media: RtcModule) => Promise<MediaStream>,
  profile: ShareProfile,
): Promise<MediaStream | null> {
  const media = rtc;
  if (voiceConnection === null || media === null || !get(app).voice.connected) {
    app.update((state) => ({ ...state, error: "Rejoignez un salon vocal avant de diffuser" }));
    return null;
  }
  let stream: MediaStream;
  shareFailureKind = null;
  try {
    stream = await capture(media);
  } catch (failure) {
    shareFailureKind = failure instanceof Error && "kind" in failure && typeof failure.kind === "string" ? failure.kind : null;
    noteBroadcastError(shareFailure(failure));
    return null;
  }
  try {
    await api.setVoiceStream(source === "screen" ? { self_stream: true } : { self_video: true });
  } catch (failure) {
    media.stopStream(stream);
    noteBroadcastError(shareFailure(failure));
    return null;
  }
  clearBroadcastError();
  const track = stream.getVideoTracks()[0] ?? null;
  const connection = voiceConnection;
  if (connection !== null && track !== null) {
    await media.publishVideo(connection, source, track, profile).catch(() => false);
  }
  return stream;
}

let broadcastError: string | null = null;

function noteBroadcastError(text: string): void {
  broadcastError = text;
  app.update((state) => ({ ...state, error: text }));
}

function clearBroadcastError(): void {
  const text = broadcastError;
  broadcastError = null;
  if (text !== null) {
    app.update((state) => (state.error === text ? { ...state, error: null } : state));
  }
}

export type ScreenShareOptions = {
  fps?: number;
  audio?: boolean;
  surface?: "any" | "monitor" | "browser";
  remember?: boolean;
  onRetry?: () => void;
};

let shareFailureKind: string | null = null;

export function screenShareFailureKind(): string | null {
  return shareFailureKind;
}

export function dismissShareAudioNotice(): void {
  app.update((state) => (state.shareAudioNotice === null ? state : { ...state, shareAudioNotice: null }));
}

export async function enableStreamSound(): Promise<boolean> {
  if (voiceConnection === null || rtc === null) {
    return false;
  }
  return rtc.resumePlayback(voiceConnection);
}

function releaseNativeShare(): void {
  const share = nativeShare;
  nativeShare = null;
  if (share !== null) {
    void share.stop();
  }
}

function rememberShareChoice(profile: ShareProfile, audio: boolean): void {
  const { audio: prefs } = get(app);
  if (prefs.shareProfile !== profile || prefs.shareAudio !== audio) {
    setAudioPrefs({ shareProfile: profile, shareAudio: audio });
  }
}

export async function startScreenShare(profile: ShareProfile, options: ScreenShareOptions = {}): Promise<boolean> {
  if (get(app).screenSharing) {
    return true;
  }
  app.update((state) => ({ ...state, shareProfile: profile }));
  const withAudio = options.audio ?? get(app).audio.shareAudio;
  if (options.audio !== undefined && options.remember !== false) {
    rememberShareChoice(profile, withAudio);
  }
  let notice: string | null = null;
  const stream = await beginBroadcast(
    "screen",
    async (media) => {
      const captured = await media.captureScreen(profile, withAudio, options.fps, {
        surface: options.surface ?? "any",
        onRetry: options.onRetry,
      });
      notice = media.missingAudio(withAudio, captured) ? media.audioIssueText("no_track") : null;
      return captured;
    },
    profile,
  );
  if (stream === null) {
    return false;
  }
  screenCapture = stream;
  for (const track of stream.getVideoTracks()) {
    track.addEventListener("ended", () => void endScreenShare(true), { once: true });
  }
  await adoptScreenStream(stream, notice);
  return true;
}

export async function startNativeScreenShare(choice: ShareChoice, source: SourceRef): Promise<boolean> {
  if (get(app).screenSharing) {
    return true;
  }
  app.update((state) => ({ ...state, shareProfile: choice.profile }));
  rememberShareChoice(choice.profile, choice.audio);
  const opened: { share: NativeShare | null; notice: string | null } = { share: null, notice: null };
  const stream = await beginBroadcast(
    "screen",
    async () => {
      const module = await import("./desktopCapture");
      const share = await module.startNativeShare(choice, source, () => void endScreenShare(true));
      opened.share = share;
      opened.notice = share.audioIssue === null ? null : module.audioIssueText(share.audioIssue);
      return share.stream;
    },
    choice.profile,
  );
  if (stream === null) {
    await opened.share?.stop();
    return false;
  }
  nativeShare = opened.share;
  screenCapture = stream;
  await adoptScreenStream(stream, opened.notice);
  return true;
}

async function adoptScreenStream(stream: MediaStream, notice: string | null): Promise<void> {
  const sound = stream.getAudioTracks()[0] ?? null;
  if (sound !== null && voiceConnection !== null && rtc !== null) {
    await rtc.publishScreenAudio(voiceConnection, sound).catch(() => false);
  }
  app.update((state) => ({
    ...state,
    screenSharing: true,
    screenAudio: sound !== null,
    shareAudioNotice: notice,
    localVideo: { ...state.localVideo, screen: stream },
  }));
  previewStop?.();
  previewStop = null;
  if (get(app).voice.guildId !== null) {
    void import("./streamPreview").then((preview) => {
      if (get(app).localVideo.screen === stream && previewStop === null) {
        previewStop = preview.startPreviewPublisher(stream);
      }
    });
  }
}

export function voiceStatsPeers(): Array<{ userId: Id | null; link: RTCPeerConnection }> {
  return voiceConnection === null || rtc === null ? [] : rtc.statsPeers(voiceConnection);
}

async function decorateCamera(raw: MediaStream): Promise<MediaStream> {
  const { audio } = get(app);
  if (audio.cameraEffect === "none") {
    return raw;
  }
  try {
    return await (await import("./cameraEffects")).decorate(raw, audio);
  } catch {
    return raw;
  }
}

export async function endScreenShare(notify: boolean): Promise<void> {
  const stream = screenCapture;
  screenCapture = null;
  const share = nativeShare;
  nativeShare = null;
  previewStop?.();
  previewStop = null;
  const wasSharing = get(app).screenSharing;
  app.update((state) => ({
    ...state,
    screenSharing: false,
    screenAudio: false,
    shareAudioNotice: null,
    localVideo: { ...state.localVideo, screen: null },
  }));
  if (voiceConnection !== null && rtc !== null) {
    await rtc.publishScreenAudio(voiceConnection, null).catch(() => false);
    await rtc.publishVideo(voiceConnection, "screen", null, get(app).shareProfile).catch(() => false);
  }
  rtc?.stopStream(stream);
  if (share !== null) {
    await share.stop();
  }
  if (notify && wasSharing && get(app).voice.connected) {
    await api.setVoiceStream({ self_stream: false }).catch(() => undefined);
  }
}

export async function changeShareProfile(profile: ShareProfile): Promise<void> {
  app.update((state) => ({ ...state, shareProfile: profile }));
  const track = screenCapture?.getVideoTracks()[0] ?? null;
  if (track === null) {
    return;
  }
  if (nativeShare !== null) {
    const { resolution, fps } = pickerDefaults(profile);
    await nativeShare.retarget(assembleShareProfile(resolution, fps, get(app).screenAudio));
  } else if (rtc !== null) {
    await track.applyConstraints(rtc.captureConstraints(profile)).catch(() => undefined);
  }
  if (voiceConnection !== null && rtc !== null) {
    await rtc.publishVideo(voiceConnection, "screen", track, profile).catch(() => false);
  }
}

export async function startCamera(): Promise<boolean> {
  if (get(app).cameraOn) {
    return true;
  }
  const cameraId = get(app).audio.cameraId;
  const stream = await beginBroadcast(
    "camera",
    (media) => media.captureCamera(cameraId).then(decorateCamera),
    "720p30",
  );
  if (stream === null) {
    return false;
  }
  cameraCapture = stream;
  for (const track of stream.getVideoTracks()) {
    track.addEventListener("ended", () => void endCamera(true), { once: true });
  }
  app.update((state) => ({
    ...state,
    cameraOn: true,
    localVideo: { ...state.localVideo, camera: stream },
  }));
  return true;
}

export async function endCamera(notify: boolean): Promise<void> {
  const stream = cameraCapture;
  cameraCapture = null;
  const wasOn = get(app).cameraOn;
  app.update((state) => ({
    ...state,
    cameraOn: false,
    localVideo: { ...state.localVideo, camera: null },
  }));
  if (voiceConnection !== null && rtc !== null) {
    await rtc.publishVideo(voiceConnection, "camera", null, "720p30").catch(() => false);
  }
  rtc?.stopStream(stream);
  if (notify && wasOn && get(app).voice.connected) {
    await api.setVoiceStream({ self_video: false }).catch(() => undefined);
  }
}

export function watchStream(userId: Id, source: api.VideoSource): boolean {
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return false;
  }
  const current = get(app);
  if (source === "camera" && inLocalSet(current, "videoBlocked", userId)) {
    return false;
  }
  const existing = current.watching.find((entry) => entry.userId === userId && entry.source === source);
  const evicted = evictedForWatch(
    current.watching.map((entry) => streamKey(entry.userId, entry.source)),
    current.focusedStream,
    streamKey(userId, source),
  );
  const dropped = current.watching.find((entry) => streamKey(entry.userId, entry.source) === evicted);
  if (dropped !== undefined) {
    stopWatching(dropped.userId, dropped.source);
  }
  const quality = existing?.quality ?? "auto";
  const stream = media.watchVideo(connection, userId, source, quality);
  if (stream === null) {
    app.update((state) => ({
      ...state,
      error: "Aucun chemin vidéo vers ce participant : ni le relais SFU ni le relais du serveur ne sont utilisables",
    }));
    return false;
  }
  const key = streamKey(userId, source);
  app.update((state) => ({
    ...state,
    watching: [
      ...state.watching.filter((entry) => streamKey(entry.userId, entry.source) !== key),
      { userId, source, quality, stream, held: false },
    ],
    focusedStream: key,
  }));
  return true;
}

export function stopWatching(userId: Id, source: api.VideoSource): void {
  endHold(streamKey(userId, source));
  if (voiceConnection !== null && rtc !== null) {
    rtc.unwatchVideo(voiceConnection, userId, source);
  }
  app.update((state) =>
    forgetWatched(
      state,
      state.watching.filter((entry) => entry.userId === userId && entry.source === source),
    ),
  );
}

export function setStreamQuality(
  userId: Id,
  source: api.VideoSource,
  quality: api.StreamQuality,
): void {
  if (voiceConnection !== null && rtc !== null) {
    rtc.watchVideo(voiceConnection, userId, source, quality);
  }
  app.update((state) => ({
    ...state,
    watching: state.watching.map((entry) =>
      entry.userId === userId && entry.source === source ? { ...entry, quality } : entry,
    ),
  }));
}

export function setStreamVolumeOf(userId: Id, percent: number): void {
  const bounded = Math.min(Math.max(Math.round(Number.isFinite(percent) ? percent : 100), 0), STREAM_VOLUME_MAX);
  app.update((state) => {
    const streamVolumes = { ...state.streamVolumes, [userId]: bounded };
    remember(STREAM_VOLUMES_KEY, JSON.stringify(streamVolumes));
    return { ...state, streamVolumes };
  });
  if (voiceConnection !== null && rtc !== null) {
    rtc.setStreamVolume(voiceConnection, userId, bounded / 100);
  }
}

export function canPlaySounds(state: AppState): boolean {
  const { voice } = state;
  return (
    voice.connected &&
    voice.microphone &&
    !voice.muted &&
    !voice.deafened &&
    !voice.serverMuted &&
    !voice.serverDeafened
  );
}

function setSoundboard(update: (soundboard: SoundboardState) => SoundboardState): void {
  app.update((state) => ({ ...state, soundboard: update(state.soundboard) }));
}

const BADGE_MAX_MS = 5_000;

function showBadge(userId: Id, name: string, emoji: string | null, durationMs: number): void {
  const lasting = Math.min(Math.max(durationMs, 1_200), BADGE_MAX_MS);
  const previous = badgeTimers.get(userId);
  if (previous !== undefined) {
    clearTimeout(previous);
  }
  badgeTimers.set(
    userId,
    setTimeout(() => {
      badgeTimers.delete(userId);
      setSoundboard((soundboard) => {
        const badges = { ...soundboard.badges };
        delete badges[userId];
        return { ...soundboard, badges };
      });
    }, lasting),
  );
  setSoundboard((soundboard) => ({
    ...soundboard,
    badges: { ...soundboard.badges, [userId]: { name, emoji, until: Date.now() + lasting } },
  }));
}

const hushTimers = new Map<Id, ReturnType<typeof setTimeout>>();

function releaseHush(userId: Id): void {
  const timer = hushTimers.get(userId);
  if (timer !== undefined) {
    clearTimeout(timer);
    hushTimers.delete(userId);
  }
  if (voiceConnection !== null && rtc !== null) {
    rtc.setPeerHushed(voiceConnection, userId, false);
  }
}

function hushClip(userId: Id, durationMs: number): void {
  const connection = voiceConnection;
  if (connection === null || rtc === null) {
    return;
  }
  rtc.setPeerHushed(connection, userId, true);
  const previous = hushTimers.get(userId);
  if (previous !== undefined) {
    clearTimeout(previous);
  }
  hushTimers.set(
    userId,
    setTimeout(() => {
      hushTimers.delete(userId);
      if (voiceConnection === connection && rtc !== null) {
        rtc.setPeerHushed(connection, userId, false);
      }
    }, Math.min(Math.max(durationMs, 0), BADGE_MAX_MS) + CLIP_TAIL_MS),
  );
}

function applySoundboard(payload: Record<string, unknown>): void {
  const userId = text(payload.user_id);
  const name = typeof payload.name === "string" ? payload.name : null;
  const duration = typeof payload.duration_ms === "number" ? payload.duration_ms : null;
  if (userId === null || name === null || duration === null) {
    return;
  }
  if (inLocalSet(get(app), "soundboardMuted", userId)) {
    hushClip(userId, duration);
    return;
  }
  showBadge(userId, name, typeof payload.emoji === "string" ? payload.emoji : null, duration);
}

export async function loadSounds(guildId: Id): Promise<void> {
  setSoundboard((soundboard) => ({ ...soundboard, loading: { ...soundboard.loading, [guildId]: true } }));
  const listed = await run(() => api.listSounds(guildId));
  setSoundboard((soundboard) => ({
    ...soundboard,
    loading: { ...soundboard.loading, [guildId]: false },
    sounds: listed === undefined ? soundboard.sounds : { ...soundboard.sounds, [guildId]: listed },
  }));
}

export type SoundChoice = { builtin: string } | { sound: api.GuildSound };

export async function playSound(choice: SoundChoice): Promise<boolean> {
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null || !canPlaySounds(get(app))) {
    app.update((state) => ({
      ...state,
      error: "Rejoignez un salon vocal, micro et son actifs, pour jouer un son",
    }));
    return false;
  }
  const board = await import("./soundboard");
  const known = "builtin" in choice ? board.builtinSound(choice.builtin) !== null : true;
  const buffer =
    "builtin" in choice
      ? await board.builtinBuffer(choice.builtin)
      : await board.soundBuffer(`sound:${choice.sound.id}`, () => api.soundAudio(choice.sound.guild_id, choice.sound.id));
  if (buffer === null || !known) {
    app.update((state) => ({ ...state, error: "Ce son n'a pas pu être lu" }));
    return false;
  }
  const event = await run(() =>
    api.playSoundboard("builtin" in choice ? { builtin: choice.builtin } : { sound_id: choice.sound.id }),
  );
  if (event === undefined || voiceConnection !== connection) {
    return false;
  }
  showBadge(event.user_id, event.name, event.emoji, event.duration_ms);
  const volume = ("sound" in choice ? choice.sound.volume : 1) * (get(app).audio.soundboardVolume / 100);
  return media.playOutgoingSound(connection, buffer, volume, board.SOUND_MAX_SECONDS);
}

export async function addSound(
  guildId: Id,
  file: File,
  name: string,
  emoji: string,
  volume: number,
): Promise<boolean> {
  const created = await run(() => api.uploadSound(guildId, file, name, emoji, volume));
  if (created === undefined) {
    return false;
  }
  setSoundboard((soundboard) => ({
    ...soundboard,
    sounds: {
      ...soundboard.sounds,
      [guildId]: [...(soundboard.sounds[guildId] ?? []).filter((sound) => sound.id !== created.id), created],
    },
  }));
  return true;
}

export async function removeSound(guildId: Id, soundId: Id): Promise<boolean> {
  const removed = await run(async () => {
    await api.deleteSound(guildId, soundId);
    return true;
  });
  if (removed !== true) {
    return false;
  }
  (await import("./soundboard")).forgetSound(`sound:${soundId}`);
  setSoundboard((soundboard) => ({
    ...soundboard,
    sounds: {
      ...soundboard.sounds,
      [guildId]: (soundboard.sounds[guildId] ?? []).filter((sound) => sound.id !== soundId),
    },
  }));
  return true;
}

export function focusStream(userId: Id, source: api.VideoSource): void {
  app.update((state) => ({ ...state, focusedStream: streamKey(userId, source) }));
}

export async function streamStats(userId: Id, source: api.VideoSource): Promise<VideoStats | null> {
  return voiceConnection === null || rtc === null ? null : rtc.readVideoStats(voiceConnection, userId, source);
}

export function nativeCaptureStats(): Promise<NativeShareStats | null> {
  return nativeShare === null ? Promise.resolve(null) : nativeShare.stats();
}

export async function broadcastStats(source: api.VideoSource): Promise<LayerStats[]> {
  return voiceConnection === null || rtc === null ? [] : rtc.readPublishStats(voiceConnection, source);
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
  const before = get(app);
  const call = before.voice.guildId === null && before.voice.channelId !== null ? before.calls[before.voice.channelId] : undefined;
  const hangUp = joined && callOthers(before, call) > 0;
  const userId = get(app).user?.id;
  resetVoice();
  app.update((state) => {
    const speaking = { ...state.speaking };
    if (userId !== undefined) {
      delete speaking[userId];
    }
    return { ...state, speaking, voice: idleVoice() };
  });
  if (hangUp) {
    playFx("call.ended");
  } else if (joined) {
    playFx("voice.leave_self");
    void api.leaveVoice().catch(() => undefined);
  }
}

export function toggleMute(): void {
  const { voice } = get(app);
  if (!voice.connected || !voice.microphone || voiceConnection === null) {
    return;
  }
  const muted = !voice.muted;
  app.update((state) => ({ ...state, voice: { ...state.voice, muted } }));
  applyLocalAudio();
  syncVoiceFlags();
  playFx(muted ? "voice.mute" : "voice.unmute");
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
  app.update((state) => ({ ...state, voice: { ...state.voice, deafened } }));
  applyLocalAudio();
  syncVoiceFlags();
  playFx(deafened ? "voice.deafen" : "voice.undeafen");
  if (deafened) {
    reportOwnSpeech(false);
  }
}

function topRolePosition(state: AppState, userId: Id): number {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (guild?.owner_id === userId) {
    return Number.POSITIVE_INFINITY;
  }
  const positions = rolesOf(state, userId)
    .filter((role) => !isEveryoneRole(role))
    .map((role) => role.position);
  return positions.length === 0 ? Number.NEGATIVE_INFINITY : Math.max(...positions);
}

export function delegableRoles(state: AppState): Role[] {
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined || !grants(guildPermissions(state), MANAGE_GUILD)) {
    return [];
  }
  const top = topRolePosition(state, self);
  return state.roles
    .filter((role) => !isEveryoneRole(role) && role.position < top)
    .sort((left, right) => right.position - left.position);
}

export function mayRename(state: AppState, userId: Id): boolean {
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined || state.mode !== "guild") {
    return false;
  }
  if (userId === self) {
    return true;
  }
  if (guild.owner_id === userId || !grants(guildPermissions(state), MANAGE_NICKNAMES)) {
    return false;
  }
  return guild.owner_id === self || topRolePosition(state, self) > topRolePosition(state, userId);
}

export function voiceModerationRights(state: AppState, userId: Id): VoiceModerationRights {
  const none = { mute: false, deafen: false, move: false };
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined) {
    return none;
  }
  if (state.voiceStates[userId]?.guildId !== guild.id) {
    return none;
  }
  if (userId !== self) {
    if (guild.owner_id === userId) {
      return none;
    }
    if (guild.owner_id !== self && topRolePosition(state, self) <= topRolePosition(state, userId)) {
      return none;
    }
  }
  const granted = guildPermissions(state);
  return {
    mute: grants(granted, MUTE_MEMBERS),
    deafen: grants(granted, DEAFEN_MEMBERS),
    move: grants(granted, MOVE_MEMBERS),
  };
}

export async function moderateVoice(userId: Id, patch: api.VoiceModeration): Promise<boolean> {
  const { voiceStates, activeGuildId } = get(app);
  const guildId = voiceStates[userId]?.guildId ?? activeGuildId;
  if (guildId === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.moderateVoice(guildId, userId, patch);
    return true;
  });
  return outcome === true;
}

export function memberPermissions(state: AppState, userId: Id): number {
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (guild === undefined) {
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

export function memberModerationRights(state: AppState, userId: Id): MemberModerationRights {
  const none = { kick: false, ban: false, timeout: false, untimeout: false };
  const self = state.user?.id;
  const guild = state.guilds.find((entry) => entry.id === state.activeGuildId);
  if (self === undefined || guild === undefined || state.mode !== "guild") {
    return none;
  }
  if (userId === self || guild.owner_id === userId) {
    return none;
  }
  if (!state.members.some((member) => member.id === userId)) {
    return none;
  }
  if (guild.owner_id !== self && topRolePosition(state, self) <= topRolePosition(state, userId)) {
    return none;
  }
  const granted = guildPermissions(state);
  const silencer = grants(granted, MODERATE_MEMBERS);
  return {
    kick: grants(granted, KICK_MEMBERS),
    ban: grants(granted, BAN_MEMBERS),
    timeout: silencer && (memberPermissions(state, userId) & ADMINISTRATOR) === 0,
    untimeout: silencer,
  };
}

export function canModerateGuild(state: AppState): boolean {
  return grantsAny(guildPermissions(state), MODERATION_PERMISSIONS);
}

function noGuild<T>(): Attempt<T> {
  return { ok: false, error: "Aucun serveur sélectionné" };
}

export function closeGuildModeration(): void {
  app.update((state) => ({ ...state, bans: null, audit: null, reports: null }));
}

export function openReport(target: ReportTarget): void {
  app.update((state) => ({ ...state, reportTarget: target, profileCard: null }));
}

export function closeReport(): void {
  app.update((state) => (state.reportTarget === null ? state : { ...state, reportTarget: null }));
}

export async function submitReport(reason: string): Promise<Attempt<Report>> {
  const target = get(app).reportTarget;
  if (target === null) {
    return { ok: false, error: "Aucun signalement en cours" };
  }
  const body: api.ReportRequest =
    target.kind === "user"
      ? { target_user_id: target.userId, reason: reason.trim() }
      : { target_message_id: target.messageId, channel_id: target.channelId, reason: reason.trim() };
  return attempt(() => api.createReport(target.guildId, body), {
    400: "Indiquez une raison de 1 à 512 caractères",
    404: "Le message ou le membre signalé est introuvable",
    429: "Trop de signalements, réessayez plus tard",
  });
}

export const AVATAR_MAX_BYTES = 8 * 1024 * 1024;

export async function loadAccount(): Promise<Attempt<Account>> {
  const outcome = await attempt(() => api.getAccount());
  if (outcome.ok) {
    applyAccount(outcome.value);
  }
  return outcome;
}

function renewDevice(deviceToken: string | null | undefined): void {
  const username = get(app).user?.username;
  if (username !== undefined) {
    rememberDevice(api.getBaseUrl(), username, deviceToken);
  }
}

export function changePassword(current: string, next: string): Promise<Attempt<number>> {
  return attempt(async () => {
    const changed = await api.changePassword(current, next);
    renewDevice(changed.device_token);
    return changed.revoked_sessions;
  }, {
    400: "Le nouveau mot de passe doit contenir entre 8 et 128 caractères",
    403: "Mot de passe actuel incorrect",
    429: "Trop de tentatives, réessayez dans quelques minutes",
  });
}

export async function deleteOwnAccount(password: string): Promise<Attempt<void>> {
  const outcome = await attempt(() => api.deleteAccount(password), {
    400: "Vous possédez encore un ou plusieurs serveurs : transférez-les ou supprimez-les avant de supprimer votre compte",
    403: "Mot de passe incorrect",
    429: "Trop de tentatives, réessayez dans quelques minutes",
  });
  if (outcome.ok) {
    dropSession(null);
  }
  return outcome;
}

function applyOwnUser(user: User): void {
  app.update((state) => replaceUser(state, user));
}

async function attemptImage<T>(
  slot: ImageSlot,
  ceiling: number,
  task: () => Promise<T>,
  overrides: Partial<Record<number, string>>,
): Promise<Attempt<T>> {
  try {
    return { ok: true, value: await task() };
  } catch (failure) {
    if (sessionExpired(failure)) {
      return { ok: false, error: SESSION_EXPIRED };
    }
    const precise =
      failure instanceof api.ApiError ? imageRefusal(slot, failure.code, failure.status, ceiling) : null;
    return { ok: false, error: precise ?? explain(failure, overrides) };
  }
}

export async function changeAvatar(file: File): Promise<Attempt<User>> {
  if (file.size > AVATAR_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse : 8 Mio au plus." };
  }
  const outcome = await attemptImage("avatar", AVATAR_MAX_BYTES, () => api.uploadAvatar(file), {
    429: "Trop de changements d'avatar, réessayez plus tard",
  });
  if (outcome.ok) {
    applyOwnUser(outcome.value);
  }
  return outcome;
}

export async function changeBanner(file: File | null): Promise<Attempt<User>> {
  if (file !== null && file.size > api.BANNER_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse : 10 Mio au plus." };
  }
  const outcome = await attemptImage(
    "banner",
    api.BANNER_MAX_BYTES,
    () => (file === null ? api.removeBanner() : api.uploadBanner(file)),
    { 429: "Trop de changements d'image, réessayez plus tard" },
  );
  if (outcome.ok) {
    applyOwnUser(outcome.value);
  }
  return outcome;
}

export async function changeGuildArtwork(
  guildId: Id,
  kind: api.GuildArtwork,
  file: File | null,
): Promise<Attempt<Guild>> {
  const ceiling = kind === "icon" ? AVATAR_MAX_BYTES : api.BANNER_MAX_BYTES;
  if (file !== null && file.size > ceiling) {
    return { ok: false, error: `Image trop volumineuse (${formatBytes(ceiling)} au maximum)` };
  }
  const outcome = await attemptImage(
    kind === "icon" ? "icon" : "guild-banner",
    ceiling,
    () =>
      file === null
        ? api.removeGuildArtwork(guildId, kind)
        : api.uploadGuildArtwork(guildId, kind, file),
    {
      403: "Il faut la permission « Gérer le serveur »",
      429: "Trop de changements d'image, réessayez plus tard",
    },
  );
  if (outcome.ok) {
    replaceGuild(outcome.value);
  }
  return outcome;
}

export async function addGuildEmoji(
  guildId: Id,
  name: string,
  file: File,
): Promise<Attempt<CustomEmoji>> {
  if (file.size > api.EMOJI_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse (2 Mio au maximum)" };
  }
  const outcome = await attempt(() => api.uploadGuildEmoji(guildId, name, file), {
    400: "Emoji refusé : nom de 2 à 32 lettres, chiffres ou « _ », image PNG, WebP ou GIF, nom libre sur ce serveur",
    403: "Il faut la permission « Gérer le serveur »",
    413: "Image trop volumineuse (2 Mio au maximum)",
    429: "Trop de changements d'emojis, réessayez plus tard",
  });
  if (outcome.ok) {
    const added = outcome.value;
    app.update((state) => {
      const current = (state.emojis[guildId] ?? []).filter((emoji) => emoji.id !== added.id);
      return { ...state, emojis: { ...state.emojis, [guildId]: [...current, added] } };
    });
  }
  return outcome;
}

export async function removeGuildEmoji(guildId: Id, emojiId: Id): Promise<Attempt<void>> {
  const outcome = await attempt(() => api.deleteGuildEmoji(guildId, emojiId), {
    403: "Seul l'auteur de l'emoji ou un gestionnaire du serveur peut le supprimer",
    404: "Emoji introuvable",
    429: "Trop de changements d'emojis, réessayez plus tard",
  });
  if (outcome.ok) {
    app.update((state) => ({
      ...state,
      emojis: {
        ...state.emojis,
        [guildId]: (state.emojis[guildId] ?? []).filter((emoji) => emoji.id !== emojiId),
      },
    }));
  }
  return outcome;
}

export function fetchGuildProfile(guildId: Id): Promise<Attempt<GuildMemberProfile>> {
  return attempt(() => api.myGuildProfile(guildId), { 404: "Vous n'êtes pas membre de ce serveur" });
}

export async function saveGuildProfile(
  guildId: Id,
  patch: GuildProfilePatch,
): Promise<Attempt<GuildMemberProfile>> {
  const outcome = await attempt(() => api.updateGuildProfile(guildId, patch), {
    400: "Profil refusé : surnom de 32 caractères et biographie de 190 caractères au plus",
    404: "Vous n'êtes pas membre de ce serveur",
    429: "Trop de modifications, réessayez dans un instant",
  });
  if (outcome.ok) {
    applyMemberProfile(outcome.value);
  }
  return outcome;
}

export async function changeGuildAvatar(
  guildId: Id,
  file: File | null,
): Promise<Attempt<GuildMemberProfile>> {
  if (file !== null && file.size > AVATAR_MAX_BYTES) {
    return { ok: false, error: "Image trop volumineuse (8 Mio au maximum)" };
  }
  const outcome = await attempt(
    () => (file === null ? api.removeGuildAvatar(guildId) : api.uploadGuildAvatar(guildId, file)),
    {
      400: "Image refusée : envoyez une image PNG, JPEG, GIF ou WebP valide",
      413: "Image trop volumineuse (8 Mio au maximum)",
      429: "Trop de changements d'image, réessayez plus tard",
    },
  );
  if (outcome.ok) {
    applyMemberProfile(outcome.value);
  }
  return outcome;
}

export async function clearAvatar(): Promise<Attempt<User>> {
  const outcome = await attempt(() => api.removeAvatar(), {
    429: "Trop de changements d'avatar, réessayez plus tard",
  });
  if (outcome.ok) {
    applyOwnUser(outcome.value);
  }
  return outcome;
}

const SECURITY_RATE_LIMITED = "Trop de tentatives, réessayez dans un instant";

function applyTotp(enabled: boolean): void {
  if (get(app).account === null) {
    void loadAccount();
    return;
  }
  app.update((state) =>
    state.account === null
      ? state
      : { ...state, account: { ...state.account, totp_enabled: enabled, backup_codes_outdated: false } },
  );
}

export function fetchSessions(): Promise<Attempt<SessionInfo[]>> {
  return attempt(() => api.listSessions(), { 429: SECURITY_RATE_LIMITED });
}

export function revokeSession(sessionId: Id): Promise<Attempt<number>> {
  return attempt(async () => (await api.revokeSession(sessionId)).revoked_sessions, {
    404: "Session introuvable ou déjà révoquée",
    429: SECURITY_RATE_LIMITED,
  });
}

export function revokeOtherSessions(): Promise<Attempt<number>> {
  return attempt(async () => (await api.revokeOtherSessions()).revoked_sessions, {
    429: SECURITY_RATE_LIMITED,
  });
}

export function setupTotp(password: string): Promise<Attempt<TotpSetup>> {
  return attempt(() => api.setupTotp(password), {
    400: "La double authentification est déjà activée",
    403: "Mot de passe incorrect",
    429: SECURITY_RATE_LIMITED,
    503: "La double authentification n'est pas disponible sur ce serveur : son administrateur doit d'abord poser RCORD_TOTP_SECRET",
  });
}

export async function enableTotp(code: string): Promise<Attempt<TotpEnabled>> {
  const outcome = await attempt(() => api.enableTotp(compactCode(code)), {
    400: "Aucune configuration en attente : relancez la configuration",
    403: "Code invalide",
    429: SECURITY_RATE_LIMITED,
  });
  if (outcome.ok) {
    renewDevice(outcome.value.device_token);
    applyTotp(true);
  }
  return outcome;
}

export async function disableTotp(password: string, code: string): Promise<Attempt<void>> {
  const outcome = await attempt(
    async () => {
      renewDevice((await api.disableTotp(password, compactCode(code))).device_token);
    },
    {
      400: "La double authentification n'est pas activée",
      403: "Mot de passe ou code incorrect",
      429: SECURITY_RATE_LIMITED,
    },
  );
  if (outcome.ok) {
    applyTotp(false);
  }
  return outcome;
}

export async function regenerateBackupCodes(password: string, code: string): Promise<Attempt<string[]>> {
  const outcome = await attempt(
    async () => (await api.regenerateBackupCodes(password, compactCode(code))).backup_codes,
    {
      400: "Saisissez le code à 6 chiffres affiché par votre application d'authentification",
      403: "Mot de passe ou code incorrect",
      429: SECURITY_RATE_LIMITED,
    },
  );
  if (outcome.ok) {
    applyTotp(true);
  }
  return outcome;
}

export function exportAccountData(): Promise<Attempt<Blob>> {
  return attempt(() => api.exportData(), { 429: SECURITY_RATE_LIMITED });
}

export function fetchAdminOverview(): Promise<Attempt<AdminOverview>> {
  return attempt(() => api.adminOverview());
}

export function fetchAdminSettings(): Promise<Attempt<InstanceSettings>> {
  return attempt(() => api.adminSettings());
}

export async function saveAdminSettings(
  patch: InstanceSettingsPatch,
): Promise<Attempt<InstanceSettings>> {
  const outcome = await attempt(() => api.updateAdminSettings(patch));
  if (outcome.ok) {
    const saved = outcome.value;
    app.update((state) => ({
      ...state,
      instance: { registration_mode: saved.registration_mode, max_file_bytes: saved.max_file_bytes },
      account:
        state.account === null ? null : { ...state.account, max_file_bytes: saved.max_file_bytes },
    }));
  }
  return outcome;
}

export function fetchInstancePrivacy(serverUrl: string): Promise<Attempt<InstancePrivacy>> {
  return attempt(() => api.fetchInstancePrivacy(serverUrl), {
    404: "Ce serveur ne publie pas de page de confidentialité",
  });
}

export function saveAdminPrivacy(policy: string): Promise<Attempt<InstancePrivacy>> {
  return attempt(() => api.updatePrivacyPolicy(policy), {
    400: `Texte refusé : ${api.PRIVACY_POLICY_MAX.toLocaleString("fr-FR")} caractères au maximum`,
  });
}

export function fetchAdminInvites(): Promise<Attempt<InstanceInvite[]>> {
  return attempt(() => api.listAdminInvites());
}

export function createAdminInvite(options: InviteOptions): Promise<Attempt<InstanceInvite>> {
  return attempt(() => api.createAdminInvite(options));
}

export function revokeAdminInvite(code: string): Promise<Attempt<void>> {
  return attempt(() => api.revokeAdminInvite(code));
}

export function fetchAdminUsers(query: string, offset: number, limit: number): Promise<Attempt<AdminUser[]>> {
  return attempt(() => api.listAdminUsers({ query, offset, limit }));
}

export function updateAdminUser(userId: Id, patch: AdminUserPatch): Promise<Attempt<AdminUser>> {
  const self = get(app).user?.id === userId;
  return attempt(
    () => api.updateAdminUser(userId, patch),
    self && patch.is_disabled === true ? { 400: "Vous ne pouvez pas désactiver votre propre compte" } : {},
  );
}

export function revokeAdminUserSessions(userId: Id): Promise<Attempt<number>> {
  return attempt(async () => (await api.revokeAdminUserSessions(userId)).revoked_sessions);
}

export function resetAdminUserPassword(userId: Id, password: string): Promise<Attempt<number>> {
  return attempt(
    async () => (await api.resetAdminUserPassword(userId, password)).revoked_sessions,
    { 400: "Le mot de passe doit contenir entre 8 et 128 caractères" },
  );
}

export function fetchAdminGuilds(): Promise<Attempt<AdminGuild[]>> {
  return attempt(() => api.listAdminGuilds());
}

export async function deleteAdminGuild(guildId: Id): Promise<Attempt<void>> {
  const outcome = await attempt(() => api.deleteAdminGuild(guildId));
  if (outcome.ok) {
    forgetGuild(guildId);
  }
  return outcome;
}

export function fetchAdminReports(status: ReportStatus | null): Promise<Attempt<Report[]>> {
  return attempt(() => api.listAdminReports(status));
}

export function purgeInstance(): Promise<Attempt<PurgeReport>> {
  return attempt(() => api.purgeInstance());
}

export function backupInstance(): Promise<Attempt<BackupReport>> {
  return attempt(() => api.backupInstance());
}

export async function refreshAudioDevices(): Promise<AudioDevices> {
  const media = await loadRtc();
  if (deviceWatch === null) {
    deviceWatch = media.watchDevices(() => void refreshAudioDevices());
  }
  const devices = await media.listAudioDevices();
  app.update((state) => ({ ...state, audioDevices: devices }));
  return devices;
}

async function reopenMicrophone(): Promise<void> {
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return;
  }
  const state = get(app);
  const stream = await media.replaceMicrophone(connection, state.audioInputId, voiceInput(state).processing);
  if (stream === null || connection !== voiceConnection) {
    return;
  }
  stopSpeakingMonitor();
  speakingMonitor = media.watchSpeaking(stream, reportOwnSpeech, speechThreshold);
  app.update((current) => ({ ...current, voice: { ...current.voice, microphone: true } }));
  applyLocalAudio();
}

function queueMicrophone(): Promise<void> {
  microphoneQueue = microphoneQueue.then(reopenMicrophone, reopenMicrophone);
  return microphoneQueue;
}

export async function chooseAudioInput(deviceId: string | null): Promise<void> {
  remember(AUDIO_INPUT_KEY, deviceId);
  app.update((state) => ({ ...state, audioInputId: deviceId }));
  await queueMicrophone();
}

export function setAudioPrefs(patch: AudioPrefsPatch): void {
  const before = get(app);
  const audio = patchAudioPrefs(before.audio, patch);
  remember(AUDIO_PREFS_KEY, JSON.stringify(audio));
  app.update((state) => ({ ...state, audio }));
  const connection = voiceConnection;
  const media = rtc;
  if (connection === null || media === null) {
    return;
  }
  if (audio.inputVolume !== before.audio.inputVolume) {
    media.setInputGain(connection, gainOf(audio.inputVolume));
  }
  if (audio.outputVolume !== before.audio.outputVolume) {
    media.setOutputGain(connection, gainOf(audio.outputVolume));
  }
  const previous = voiceInput(before);
  const next = voiceInput(get(app));
  if (previous.pushToTalk && !next.pushToTalk) {
    pushToTalk?.release();
  }
  applyLocalAudio();
  if (!sameProcessing(previous.processing, next.processing)) {
    void queueMicrophone();
  }
}

export async function chooseAudioOutput(deviceId: string | null): Promise<void> {
  remember(AUDIO_OUTPUT_KEY, deviceId);
  app.update((state) => ({ ...state, audioOutputId: deviceId }));
  if (voiceConnection !== null && rtc !== null) {
    await rtc.setOutputDevice(voiceConnection, deviceId);
  }
}

export async function testMicrophone(
  onLevel: (level: number, raw: number) => void,
  loopback: boolean,
  quiet: boolean = false,
): Promise<MicrophoneTest | null> {
  const media = await loadRtc();
  const state = get(app);
  const test = await media.startMicrophoneTest({
    deviceId: state.audioInputId,
    outputDeviceId: state.audioOutputId,
    loopback,
    processing: voiceInput(state).processing,
    gain: gainOf(state.audio.inputVolume),
    onLevel,
  });
  if (test === null) {
    if (!quiet) {
      app.update((current) => ({ ...current, error: "Impossible d'ouvrir le microphone" }));
    }
    return null;
  }
  void refreshAudioDevices();
  return test;
}

app.subscribe((state) => rtc?.saveVideoData(state.settings.ui.data_saver_mode === true));
