import { get, writable } from "svelte/store";
import { NO_RICH, readRich } from "./richPresence";
import { readCosmetics, readWornTag } from "./cosmeticIds";
import type { WornTag } from "./cosmeticIds";
import type { AnchorRect } from "./popout";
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
  Attachment,
  AuditActionType,
  AuditLogEntry,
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
  UploadTarget,
  User,
  VoiceNote,
  UserSettings,
  UserSettingsPatch,
} from "./api";
import { appearance, isFontScale, setAppearance } from "./appearance";
import { adoptAvatarMotion, motion, setAvatarMotion } from "./avatarMotion";
import { adoptIdentityPrefs } from "./identityPrefs";
import { entranceAllowed, entranceCue, entranceGain } from "./entranceGate";
import { imageRefusal } from "./imageRefusal";
import { friendRequestFailure } from "./friendErrors";
import type { ImageSlot } from "./imageRefusal";
import type { AvatarMotion } from "./avatarMotion";
import {
  AUDIO_PREFS_KEY,
  gainOf,
  inputMode,
  occupancyStart,
  readAudioPrefs,
} from "./audioPrefs";
import type { AudioPrefs, InputMode } from "./audioPrefs";
import { EMBEDS_KEY, EMBEDS_OFF, EMBEDS_ON, embedsWanted } from "./embedPrefs";
import { compareIds, displayName, formatBytes, latestId } from "./format";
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
import { filesExcerpt, plainExcerpt, readableText, tokenizeEmojis, tokenizeMentions } from "./markdown";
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
  applyPatch,
  findSetting,
  isMuted,
  isPresenceChoice,
  mergePatches,
  nextMuteExpiry,
  readSettings,
  notificationDecision,
  sameSettings,
} from "./preferences";
import type { NotifyContext, NotifyDecision } from "./preferences";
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
import { ShareFailureRoute } from "./shareFailures";
import type { ShareSurface } from "./shareAudio";
import { holdDecision, STREAM_HOLD_MS } from "./streamHold";
import { RETURN_HOLD_MS, returnsLater, voiceReturnDelay } from "./voiceReturn";
import type { VoiceNotice } from "./voiceReturn";
import { evictedForWatch } from "./stageGrid";
import { changedVolumeUsers, readUserVolumes, sameVolumes, volumesAtReady } from "./volumeSync";
import { setStreamerPrefs, setStreamerSignal, streamer, streamerPrefs, streamerQuiet } from "./streamerMode";
import { display } from "./displayPrefs";
import { SUPER_LIMIT_CODE, holdsReaction, pulseSuperReaction, withReactionKind } from "./superReactions";
import { NO_WHISPER, toggledTarget, whisperAfter } from "./whisper";
import type { Whisper } from "./whisper";
import {
  installAudioUnlock,
  playSound as playEffect,
  previewSound,
  setCalmSounds,
  startLoop,
  stopLoop,
} from "./audio/soundLoader";
import {
  LEGACY_GAMES_MUTED_KEY,
  SOUND_PREFS_KEY,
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
  suspended?: boolean;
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
  allowClips?: boolean;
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

export type LocalSet = "soundboardMuted" | "videoBlocked";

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

export type HomeView = "friends" | "saved" | "requests";

export type ProfileCard = {
  userId: Id;
  x: number;
  y: number;
  intent?: "timeout";
  anchor: AnchorRect | null;
};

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

export type UploadTask = { done: Promise<UploadOutcome>; abort: () => void; transfer?: Promise<number> };

export const liveTransfers = writable(0);

export const transferEngineLoaded = writable(false);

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
  onlineAlerts: Id[];
  ignoredUsers: Id[];
  messageRequests: api.MessageRequest[];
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

export const BASE_URL_KEY = "rcord.baseUrl";
const TOKEN_KEY = "rcord.token";
const ACTIVE_KEY = "rcord.activeAccount";
export const VAULT_KEY = "rcord.accounts";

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
export const CODE_FAILURES: Readonly<Record<number, string>> = {
  40140: "Vous avez atteint la limite horaire de Super Réactions : réessayez un peu plus tard",
  40141: "Les Super Réactions ne sont pas disponibles ici",
  40142: "Les conversations secrètes ne sont jamais résumées",
  40143: "L'IA de l'instance n'est pas configurée : les résumés sont indisponibles",
  40144: "Cette partie ne peut pas être analysée",
  40145: "File d'analyse pleine : réessayez dans quelques minutes",
  40160: "Trois messages au plus avant que cette personne accepte la conversation ou réponde",
  40161: "Acceptez d'abord cette demande de message, ou répondez-y",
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
  40123: "Vous avez déjà changé de nom d'utilisateur récemment",
  40124: "Ce lien n'est plus valable : il a déjà servi ou a expiré",
  40125: "Cette instance n'envoie pas d'e-mails",
  40126: "Limite atteinte : 10 passkeys par compte",
  40127: "La passkey n'a pas pu être vérifiée",
  40128: "Passkey refusée : elle a peut-être été copiée",
  40129: "Ce QR Code a expiré ou a déjà servi",
  40130: "Adresse e-mail invalide",
  40159: "Votre place dans ce vocal a pris fin, ou un autre de vos appareils l'a prise : rejoignez le vocal pour y revenir",
  50005: "Vos droits vocaux n'ont pas pu être vérifiés, rien ne vous est refusé : réessayez dans quelques secondes",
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

export function keepSession(session: api.Renewal): void {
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
    secret: (dmId) => {
      const known = get(app).dms.find((dm) => dm.id === dmId);
      return secretPlaces.has(dmId) || (known && known.is_encrypted === true);
    },
  },
});
export const VOLUMES_KEY = "rcord.userVolumes";
export const LOCAL_SETS_KEY = "rcord.localSets";
const LOCAL_SET_NAMES: readonly LocalSet[] = ["soundboardMuted", "videoBlocked"];
export const LOCAL_SET_MAX = 500;
const CLIP_TAIL_MS = 400;
export const STREAM_VOLUMES_KEY = "rcord.streamVolumes";
export const VOLUMES_OWNER_KEY = "rcord.userVolumes.owner";
export const STREAM_VOLUME_MAX = 100;
export const AUDIO_INPUT_KEY = "rcord.audioInput";
export const AUDIO_OUTPUT_KEY = "rcord.audioOutput";
const QUALITY_POLL_MS = 2_000;
const VOICE_RECOVERY_LIMIT = 3;
const RELAY_LOAD_TIMEOUT_MS = 4_000;
const PRESENCE_VALUES: readonly string[] = ["online", "idle", "dnd", "offline"];
const RELATIONSHIP_KINDS: readonly string[] = ["pending_out", "pending_in", "friend", "blocked"];
export const HISTORY_PAGE = 50;
const HIGHLIGHT_MS = 4000;
const TYPING_TTL_MS = 10_000;
const TYPING_SWEEP_MS = 1_000;
const READ_STATE_REFRESH_MS = 500;
const NOTIFICATION_EXCERPT = 140;
const NO_ROLE_IDS: ReadonlySet<Id> = new Set();
const TIMER_MAX_MS = 2_147_483_647;
const TIMEOUT_GRACE_MS = 250;
export const SESSION_EXPIRED = "Session expirée, reconnectez-vous";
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

export function idleVoice(): VoiceState {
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

export function emptyDmConversation(dmId: Id | null): DmConversation {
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

export function sortRoles(list: Role[]): Role[] {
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

export function recall(key: string): string | null {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

export function remember(key: string, value: string | null): void {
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

export function clampPercent(value: number): number {
  return Math.min(Math.max(Math.round(value), 0), VOLUME_PERCENT_MAX);
}

function recallLocalSets(): LocalSets {
  const sets: LocalSets = { soundboardMuted: [], videoBlocked: [] };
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

export function ignores(state: AppState, userId: Id): boolean {
  return state.ignoredUsers.includes(userId);
}

export function openRequests(state: AppState): api.MessageRequest[] {
  return state.messageRequests.filter(
    ({ sender }) =>
      !ignores(state, sender.id) &&
      !state.relationships.some((entry) => entry.user.id === sender.id && entry.kind === "blocked"),
  );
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
    onlineAlerts: [],
    ignoredUsers: [],
    messageRequests: [],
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

export function othersSpeaking(state: AppState): boolean {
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

const secretPlaces = new Set<Id>();
let listedDms: DmChannel[] = [];
app.subscribe(({ dms }) => {
  if (dms !== listedDms) {
    listedDms = dms;
    for (const dm of dms) {
      if (dm.is_encrypted) {
        secretPlaces.add(dm.id);
      }
    }
  }
});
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

export let gateway: GatewayConnection | null = null;
export let voiceConnection: VoiceConnection | null = null;
export let rtc: RtcModule | null = null;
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
type Seat = { guildId: Id | null; channelId: Id };
export let voiceTarget: Seat | null = null;
let seatTrail: (Seat | null)[] | null = null;
export let voiceEpoch = 0;
let voiceStale = false;
let voiceReturn: ReturnType<typeof setTimeout> | null = null;
let comingBack = false;
let pendingSignals: Array<[Id, VoiceSignal, Id]> | null = null;
export let speakingMonitor: SpeakingMonitor | null = null;
export function setSpeakingMonitor(next: SpeakingMonitor | null): void {
  speakingMonitor = next;
}
let qualityTimer: ReturnType<typeof setInterval> | null = null;
let voiceRecoveries = 0;
export let screenCapture: MediaStream | null = null;
export function setScreenCapture(next: MediaStream | null): void {
  screenCapture = next;
}
export let nativeShare: NativeShare | null = null;
export function setNativeShare(next: NativeShare | null): void {
  nativeShare = next;
}
const streamHolds = new Map<string, { since: number; limit: number; timer: ReturnType<typeof setTimeout> }>();
const badgeTimers = new Map<Id, ReturnType<typeof setTimeout>>();
let cameraCapture: MediaStream | null = null;
let cameraStart: Promise<boolean> | null = null;
const opening = new Set<MediaStream>();
export let previewStop: (() => void) | null = null;
export function setPreviewStop(next: (() => void) | null): void {
  previewStop = next;
}
let rejoining = false;
export let whisperWanted: Id[] | null = null;
export function setWhisperWanted(next: Id[] | null): void {
  whisperWanted = next;
}
export let searchEpoch = 0;
export function nextSearchEpoch(): number {
  searchEpoch += 1;
  return searchEpoch;
}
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
export let pushToTalk: PushToTalk | null = null;
let pendingPresence: PresenceStatus | null = null;
export let sharedActivities: { list: UserActivity[]; inGuilds: boolean; sent: string } = { list: [], inGuilds: false, sent: "[]|false" };
export function setSharedActivities(next: { list: UserActivity[]; inGuilds: boolean; sent: string }): void {
  sharedActivities = next;
}
export let activityTimer: ReturnType<typeof setTimeout> | null = null;
export function setActivityTimer(next: ReturnType<typeof setTimeout> | null): void {
  activityTimer = next;
}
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

export function describe(failure: unknown): string {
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

export function text(value: unknown): string | null {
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
  const everyoneRole = message.mention_everyone === true ? state.roles.find(isEveryoneRole) : undefined;
  for (const roleId of direct ? [] : [...(message.mention_roles ?? []), ...(everyoneRole ? [everyoneRole.id] : [])]) {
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
  if (ignores(state, message.author_id)) {
    return "Message masqué";
  }
  if ("spoiler" in message && message.spoiler === true) {
    return "Spoiler";
  }
  const excerpt = plainExcerpt(message.content, limit, tokenLabels(state, message));
  const files = message.attachments ?? [];
  if (excerpt !== "") {
    return excerpt;
  }
  if (message.poll !== undefined) {
    return `📊 ${message.poll.question.slice(0, limit)}`;
  }
  return filesExcerpt(files);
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
        .filter((role) => !isEveryoneRole(role) && (everyone || role.mentionable !== false))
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

export function stopSpeakingMonitor(): void {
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
  opening.forEach((stream) => rtc?.stopStream(stream));
}

export function loadRtc(): Promise<RtcModule> {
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

export function resetVoice(): void {
  voiceEpoch += 1;
  whisperWanted = null;

  voiceTarget = null;
  seatTrail = null;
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
    allowClips: payload.allow_stream_clips === true,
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
  if (kind !== "text" && kind !== "voice" && kind !== "category" && kind !== "stage" && kind !== "forum" && kind !== "media") {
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
    default_spoiler: payload.default_spoiler === true,
    summaries_disabled: payload.summaries_disabled === true,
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
    summaries_enabled: payload.summaries_enabled === true,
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
    ...readCosmetics(payload),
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
  const cosmetics = readCosmetics(payload.cosmetics);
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
    ...(cosmetics === undefined ? {} : { cosmetics }),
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
  if (ciphertext === null || nonce === null || keyId === null) {
    return null;
  }
  const device = text(sealed?.sender_device_id);
  if (sealed?.v !== 3 || device === null || !Array.isArray(sealed.keys)) {
    return { ciphertext, nonce, sender_key_id: keyId };
  }
  const keys = sealed.keys.flatMap((item: unknown) => {
    const entry = record(item);
    const deviceId = text(entry?.device_id);
    const header = text(entry?.header);
    const key = text(entry?.key);
    return deviceId === null || header === null || key === null ? [] : [{ device_id: deviceId, header, key }];
  });
  return { ciphertext, nonce, sender_key_id: keyId, v: 3, sender_device_id: device, keys };
}

export function count(value: unknown): number {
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

export function readAttachments(value: unknown): Attachment[] {
  const listed: Attachment[] = [];
  for (const entry of entries(value)) {
    const attachment = readAttachment(entry);
    if (attachment !== null) {
      listed.push(attachment);
    }
  }
  return listed;
}

export function readUsers(value: unknown): User[] {
  const listed: User[] = [];
  for (const entry of entries(value)) {
    const user = readUser(entry);
    if (user !== null) {
      listed.push(user);
    }
  }
  return listed;
}

export function readReactions(value: unknown): ReactionSummary[] {
  const listed: ReactionSummary[] = [];
  for (const entry of entries(value)) {
    const payload = record(entry);
    const emoji = text(payload?.emoji);
    if (payload !== null && emoji !== null && count(payload.count) > 0) {
      const details = record(payload.count_details);
      const burst = details === null ? 0 : count(details.burst);
      const normal = details === null ? count(payload.count) : count(details.normal);
      listed.push({
        emoji,
        count: normal + burst,
        me: payload.me === true,
        me_burst: payload.me_burst === true,
        count_details: { normal, burst },
      });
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
    spoiler: payload.spoiler === true || undefined,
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
    ...(payload.group_event === "leave" ? { group_event: "leave" as const } : {}),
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

export function applySystemCard(payload: Record<string, unknown>): void {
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

export function seenKey(userId: Id): string {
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

export function embedsOf(value: unknown): Embed[] {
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

export function readReadState(entry: unknown): ReadState | null {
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

export async function loadReadStates(): Promise<void> {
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

export function nowSeconds(): number {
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
  if (ignores(state, authorId)) {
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

export let alertWatcher: ((alert: { title: string; body: string }) => void) | null = null;
export function setAlertWatcher(next: ((alert: { title: string; body: string }) => void) | null): void {
  alertWatcher = next;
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

export function markRead(state: AppState, conversationId: Id): AppState {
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

export function mergeReadState(acked: ReadState): void {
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

export async function sendAck(kind: ConversationKind, conversationId: Id): Promise<boolean> {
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

export function requestAck(kind: ConversationKind, conversationId: Id): void {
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

export function claimAck(kind: ConversationKind, conversationId: Id, mark: ReadMark): boolean {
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

export function previewSoundFx(id: SoundId): Promise<boolean> {
  return previewSound(id, previewGain(get(app).soundfx, id));
}

export function applyLocalAudio(): void {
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

export function reportOwnSpeech(speaking: boolean): void {
  const state = get(app);
  const { user, voice } = state;
  if (user === null) {
    return;
  }
  const audible = speaking && voice.connected && transmitting(state);
  setSpeaking(user.id, audible);
  gateway?.sendSpeaking(audible);
}

export function speechThreshold(): number {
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

let pushToTalkWanted = false;

function ensurePushToTalk(): void {
  if (pushToTalk !== null || pushToTalkWanted || typeof window === "undefined") {
    return;
  }
  pushToTalkWanted = true;
  void import("./pushToTalk")
    .then((kit) => {
      if (!pushToTalkWanted || pushToTalk !== null) {
        return;
      }
      pushToTalk = kit.installPushToTalk({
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
    })
    .catch(() => {
      pushToTalkWanted = false;
    });
}

function removePushToTalk(): void {
  pushToTalkWanted = false;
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

export let volumesDirty = false;
export function setVolumesDirty(next: boolean): void {
  volumesDirty = next;
}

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

function showSettings(settings: UserSettings): void {
  if (get(app).user === null) {
    return;
  }
  const before = get(app).settings;
  adoptVolumes(settings.ui.user_volumes);
  adoptIdentityPrefs(settings.ui.app_icon, settings.ui.typing_indicator);
  if (settings.ui.streamer_mode) {
    void import("./streamerSync").then((sync) => {
      const synced = sync.readStreamerSync(settings.ui.streamer_mode);
      if (synced !== null) {
        setStreamerPrefs(sync.syncedPrefs(synced));
      }
    });
  }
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
  if (fromReady && !settings.ui.streamer_mode && get(streamerPrefs).enabled) {
    void import("./streamerSync").then((sync) => updateSettings({ ui: { streamer_mode: sync.streamerSync(get(streamerPrefs)) } }));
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

export function channelGuild(state: AppState, channelId: Id): Id | null {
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

export function scopeMuted(state: AppState, scope: NotificationScope, scopeId: Id | null): boolean {
  return isMuted(notificationSetting(state, scope, scopeId), state.settingsClock);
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
  const onlineAlerts = readCloseFriends(payload.online_alerts);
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
      onlineAlerts,
      ignoredUsers: readIds(payload.ignored_user_ids),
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
  if (get(app).messageRequests.length + entries(payload.message_request_ids).length > 0) {
    void import("./messageRequests").then((kit) => kit.refreshRequests()).catch(() => undefined);
  }
  if (recall(LOCAL_SETS_KEY)?.includes('"ignored":["') === true) {
    void import("./ignores").then((kit) => kit.adoptLocalIgnores()).catch(() => undefined);
  }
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
  if (userId === get(app).user?.id) {
    seatTrail?.push(parsed.presence);
  }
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
  if (userId === user?.id && get(app).voice.suspended === true) {
    if (presence !== null && !comingBack) {
      endVoice("elsewhere");
    }
    return;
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
    loseSeat();
    return;
  }
  if (!here && spawnedFor(presence.channelId, voiceTarget.channelId)) {
    voiceTarget = { guildId: presence.guildId, channelId: presence.channelId };
  } else if (!here) {
    followSeat(presence);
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

function loseSeat(): void {
  resetVoice();
  app.update((state) => ({ ...state, voice: idleVoice() }));
  playFx("voice.disconnected");
}

function followSeat({ guildId, channelId }: Seat): void {
  movedAt = Date.now();
  playFx("voice.moved");
  void run(() => reenterVoice(guildId, channelId));
}

function seatChanged(channelId: Id): boolean {
  const trail = seatTrail ?? [];
  const taken = trail.findIndex((seat) => seat?.channelId === channelId);
  const since = taken < 0 ? [] : trail.slice(taken);
  const last = since.at(-1);
  if (since.includes(null)) {
    loseSeat();
  } else if (last && last.channelId !== channelId) {
    followSeat(last);
  } else {
    return false;
  }
  return true;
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
  void run(() => reenterVoice(target.guildId, target.channelId));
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
  if (epoch !== voiceEpoch || target === null || seatChanged(target.channelId)) {
    return;
  }
  if (voiceConnection !== null && rtc !== null && rtc.fallBackToRelay(voiceConnection)) {
    voiceRecoveries = 0;
    return;
  }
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
  void run(() => reenterVoice(target.guildId, target.channelId));
}

async function reenterVoice(guildId: Id | null, channelId: Id): Promise<void> {
  const { muted, deafened } = get(app).voice;
  const epoch = voiceEpoch + 1;
  try {
    await enterVoice(guildId, channelId, { muted, deafened, restoring: true });
  } catch (failure) {
    if (epoch !== voiceEpoch) {
      throw failure;
    }
    if (returnsLater(failure)) {
      voiceTarget = { guildId, channelId };
      suspendVoice();
    } else if (!sessionExpired(failure)) {
      endVoice("refused", [], describe(failure));
    }
  }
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
  if (userId === null || signal === null || channelId === null) {
    return;
  }
  if (pendingSignals !== null) {
    pendingSignals.push([userId, signal, channelId]);
  } else if (channelId === voiceTarget?.channelId && voiceConnection !== null && rtc !== null) {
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

function applyVoiceSpeaking(payload: Record<string, unknown>): void {
  const userId = text(payload.user_id);
  if (userId === null || userId === get(app).user?.id) {
    return;
  }
  setSpeaking(userId, payload.speaking === true);
}

export function callOthers(state: AppState, call: DmCallState | undefined): number {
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

function restoreVoice(): void {
  const { channelId, suspended } = get(app).voice;
  if ((!voiceStale && suspended !== true) || channelId === null) {
    return;
  }
  voiceStale = false;
  void comeBack();
}

function tellVoice(notice: VoiceNotice, lost: string[] = [], detail = ""): void {
  void import("./voiceNotices")
    .then((loaded) => loaded.showVoiceNotice(notice, lost, detail))
    .catch(() => app.update((state) => ({ ...state, error: detail || "Votre place dans le vocal a changé" })));
}

function endVoice(notice: VoiceNotice, lost: string[] = [], detail = ""): void {
  resetVoice();
  app.update((state) => ({ ...state, voice: idleVoice() }));
  playFx("voice.disconnected");
  tellVoice(notice, lost, detail);
}

function suspendVoice(): void {
  const target = voiceTarget;
  if (target === null) {
    return;
  }
  voiceEpoch += 1;
  seatTrail = null;
  voiceStale = false;
  pendingSignals = null;
  rejoining = screenCapture !== null || cameraCapture !== null;
  closeVoice();
  closeRelay();
  releaseHolds();
  app.update((state) => ({
    ...state,
    watching: state.watching.map((entry) => ({ ...entry, held: false, stream: null })),
    voice: {
      ...idleVoice(),
      muted: state.voice.muted,
      deafened: state.voice.deafened,
      guildId: target.guildId,
      channelId: target.channelId,
      suspended: true,
    },
  }));
  scheduleReturn();
}

function scheduleReturn(): void {
  if (voiceReturn !== null) {
    clearTimeout(voiceReturn);
  }
  voiceReturn = setTimeout(() => {
    voiceReturn = null;
    const { voice, gatewayStatus } = get(app);
    if (voice.suspended !== true) {
      return;
    }
    if (gatewayStatus === "online") {
      void comeBack();
    } else {
      scheduleReturn();
    }
  }, voiceReturnDelay(Math.random()));
}

async function comeBack(): Promise<void> {
  const { guildId, channelId, muted, deafened, suspended } = get(app).voice;
  if (channelId === null || comingBack) {
    return;
  }
  comingBack = true;
  const epoch = voiceEpoch + 1;
  try {
    await enterVoice(guildId, channelId, { muted, deafened, restoring: true });
    if (suspended === true && get(app).voice.connected) {
      tellVoice("back");
    }
  } catch (failure) {
    if (sessionExpired(failure) || epoch !== voiceEpoch) {
      return;
    }
    if (returnsLater(failure)) {
      suspendVoice();
    } else {
      endVoice("refused", [], describe(failure));
    }
  } finally {
    comingBack = false;
  }
}

function applyVoiceRights(payload: Record<string, unknown>): void {
  if (voiceTarget === null || text(payload.channel_id) !== voiceTarget.channelId) {
    return;
  }
  const lost = Array.isArray(payload.lost) ? payload.lost.filter((right) => typeof right === "string") : [];
  if (payload.status === "suspended") {
    suspendVoice();
  } else if (payload.status === "ready") {
    void comeBack();
  } else if (payload.status === "ended") {
    endVoice("ended", lost);
  } else if (payload.status === "reduced") {
    tellVoice("reduced", lost);
  }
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
  if (get(app).user !== null) {
    ensurePushToTalk();
  }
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
    seatTrail = [];
    server = await api.joinVoice(guildId, channelId, restoring);
  } catch (failure) {
    if (epoch === voiceEpoch) {
      seatTrail = null;
      voiceTarget = previousTarget;
      pendingSignals = previousSignals;
      rejoining = false;
    }
    throw failure;
  }
  if (epoch !== voiceEpoch) {
    return;
  }
  voiceTarget = { guildId: server.guild_id, channelId: server.channel_id };
  const relayCode = await relayLoading;
  if (epoch !== voiceEpoch || seatChanged(server.channel_id)) {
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
      negotiate: media.negotiateSfu,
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
  if (epoch !== voiceEpoch || seatChanged(server.channel_id)) {
    media.leaveVoice(connection);
    return;
  }
  seatTrail = null;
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
  for (const [userId, signal, room] of queued) {
    if (room === server.channel_id) {
      void media.handleVoiceSignal(connection, userId, signal);
    }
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
      if (comingBack) {
        kept.push({ ...entry, held: true, stream: null });
        holdStream(entry, RETURN_HOLD_MS);
      }
      continue;
    }
    kept.push({ ...entry, stream: media.watchVideo(connection, entry.userId, entry.source, entry.quality) });
  }
  app.update((state) => ({ ...state, watching: kept }));
}

function broadcasts(presence: VoicePresence, source: api.VideoSource): boolean {
  return source === "screen" ? presence.streaming : presence.video;
}

export function explainSlowmodeHold(channelId: Id, seconds: number): void {
  explainWithNotice("channel", channelId, new api.ApiError(429, 40031, "slowmode is active in this channel", seconds));
}

export function explainWithNotice(kind: "channel" | "dm" | "call", id: Id, failure: unknown): void {
  void import("./failureExplain")
    .then((kit) => kit.explainFailure(kind, id, failure))
    .catch(() => app.update((current) => ({ ...current, error: describe(failure) })));
}

export function dropSession(error: string | null): void {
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

export function sessionExpired(failure: unknown): boolean {
  if (failure instanceof api.ApiError && failure.status === 401 && get(app).token !== null) {
    dropSession(SESSION_EXPIRED);
    return true;
  }
  return false;
}

export function explain(failure: unknown, overrides: Partial<Record<number, string>>): string {
  if (failure instanceof api.ApiError) {
    const specific =
      CODE_FAILURES[failure.code ?? 0] ??
      overrides[failure.code ?? 0] ??
      overrides[failure.status] ??
      (failure.retryAfter === null ? STATUS_MESSAGES[failure.status] : undefined);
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

export function patchMessage(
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

export function dropMessage(state: AppState, messageId: Id): AppState {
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

export function forgetRole(state: AppState, roleId: Id): AppState {
  const memberRoles: Record<Id, Id[]> = {};
  for (const [userId, held] of Object.entries(state.memberRoles)) {
    memberRoles[userId] = held.filter((id) => id !== roleId);
  }
  return { ...state, roles: state.roles.filter((role) => role.id !== roleId), memberRoles };
}

export function findMessage(state: AppState, messageId: Id): Message | null {
  return (
    state.messages.find((message) => message.id === messageId) ??
    state.pins.find((message) => message.id === messageId) ??
    state.search.hits.find((hit) => hit.message.id === messageId)?.message ??
    null
  );
}

export function celebrateSuperReaction(messageId: Id, emoji: string, mine: boolean, shown = true): void {
  if (!shown) {
    return;
  }
  if (!calmBySystem && !calmByChoice) {
    pulseSuperReaction(messageId, emoji);
  }
  if (!mine) {
    playFx("chat.super_reaction");
  }
}

function applyReaction(payload: Record<string, unknown>, added: boolean): void {
  const messageId = text(payload.message_id);
  const userId = text(payload.user_id);
  const emoji = text(payload.emoji);
  if (messageId === null || userId === null || emoji === null) {
    return;
  }
  const burst = payload.burst === true;
  const state = get(app);
  const mine = userId === state.user?.id;
  if (added && burst) {
    celebrateSuperReaction(messageId, emoji, mine, state.messages.some((message) => message.id === messageId));
  }
  app.update((current) =>
    patchMessage(current, messageId, (message) => ({
      ...message,
      reactions: withReactionKind(message.reactions, emoji, burst, added, mine),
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

export function upsertRelationship(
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

export function patchDmMessage(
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

export function dropDmMessage(state: AppState, messageId: Id): AppState {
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

export function dmWindow(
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

export function updatePoll(state: AppState, messageId: Id, change: (poll: Poll) => Poll): AppState {
  const withPoll = <T extends { poll?: Poll }>(message: T): T =>
    message.poll === undefined ? message : { ...message, poll: change(message.poll) };
  return patchDmMessage(patchMessage(state, messageId, withPoll), messageId, withPoll);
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
  if (message.group_event !== undefined) {
    app.update((state) =>
      state.activeDmId !== channel.id || state.dmNewerAvailable || state.dmMessages.some((known) => known.id === message.id)
        ? state
        : { ...state, dmMessages: [...state.dmMessages, message] },
    );
    return;
  }
  const before = get(app);
  const mine = message.author_id === before.user?.id;
  const quiet = !mine && ignores(before, message.author_id);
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
      lastMessageId: quiet && !attentive ? previous.lastMessageId : latestId(previous.lastMessageId, message.id),
    };
    if (mine || attentive) {
      mark.lastReadId = latestId(mark.lastReadId, message.id);
      mark.unreadCount = 0;
    } else if (fresh && !quiet) {
      mark.unreadCount += 1;
    }
    const startsUnread =
      active &&
      !mine &&
      !attentive &&
      !quiet &&
      fresh &&
      state.dmUnreadMarkerId === null &&
      previous.unreadCount === 0;
    const known = state.dmMessages.some((existing) => existing.id === message.id);
    const append = active && !known && !state.dmNewerAvailable;
    return {
      ...state,
      dms: quiet ? state.dms : [channel, ...state.dms.filter((existing) => existing.id !== channel.id)],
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
  const burst = payload.burst === true;
  const state = get(app);
  const mine = userId === state.user?.id;
  if (added && burst) {
    celebrateSuperReaction(messageId, emoji, mine, state.dmMessages.some((message) => message.id === messageId));
  }
  app.update((current) =>
    patchDmMessage(current, messageId, (message) => ({
      ...message,
      reactions: withReactionKind(message.reactions, emoji, burst, added, mine),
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
  const quiet = !mine && ignores(before, message.author_id);
  const mentioned = mine || quiet ? false : mentionsViewer(before, message, guildId);
  app.update((state) => {
    const mark: ReadMark = {
      ...previous,
      guildId: previous.guildId ?? guildId,
      lastMessageId: quiet && !attentive ? previous.lastMessageId : latestId(previous.lastMessageId, message.id),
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
      !quiet &&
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

export function upsertOverwrite(state: AppState, overwrite: ChannelOverwrite): AppState {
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

export function dropOverwrite(state: AppState, channelId: Id, targetId: Id): AppState {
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

export function refreshChannelPermissions(): void {
  const channelId = get(app).activeChannelId;
  if (channelId !== null) {
    void run(() => loadChannelPermissions(channelId));
  }
  void refreshStreamPermission();
}

export function upsertChannel(channel: Channel): void {
  app.update((state) => {
    if (state.activeGuildId !== channel.guild_id) {
      return state;
    }
    const others = state.channels.filter((existing) => existing.id !== channel.id);
    return { ...state, channels: sortChannels([...others, channel]) };
  });
}

export function dropChannel(guildId: Id, channelId: Id): void {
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

export function replaceGuild(guild: Guild): void {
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

export function applyMemberProfile(profile: GuildMemberProfile | null): void {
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

export function forgetGuild(guildId: Id): void {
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
      if (payload !== null && "tag" in payload) {
        const raw = record(payload.tag);
        app.update((state) => retagWearers(state, guild.id, raw === null ? undefined : readWornTag({ ...raw, guild_id: guild.id })));
      }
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
  } else if (event === "VOICE_RIGHTS_UPDATE") {
    applyVoiceRights(payload);
  } else if (event === "VOICE_CODEC_UPDATE") {
    if (voiceConnection !== null && rtc !== null) {
      rtc.adoptCodec(voiceConnection, payload);
    }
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
  } else if (event === "USER_IGNORES_UPDATE") {
    adoptIgnores(payload.ignored_user_ids);
  } else if (event === "MESSAGE_REQUEST_UPDATE") {
    void import("./messageRequests").then((kit) => kit.followRequest(payload)).catch(() => undefined);
  } else if (event === "ONLINE_ALERTS_UPDATE") {
    const onlineAlerts = readCloseFriends(payload.online_alerts);
    app.update((state) => ({ ...state, onlineAlerts }));
  } else if (event === "FRIEND_ONLINE") {
    const friend = text(payload.user_id);
    if (friend !== null) {
      void import("./friendAlerts").then((alerts) => alerts.friendCameOnline(friend)).catch(() => undefined);
    }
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

export async function loadGuilds(): Promise<void> {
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
  const target =
    ordered.find((channel) => channel.id === preferredChannelId && opensInPlace(channel.kind)) ?? texts[0];
  if (target !== undefined) {
    await openChannel(target.id);
  } else {
    app.update((state) => ({ ...state, ...emptyChannelView(null), pinsOpen: false }));
  }
}

function opensInPlace(kind: ChannelKind): boolean {
  return kind === "text" || kind === "forum" || kind === "media";
}

export async function openGuild(guildId: Id, preferredChannelId: Id | null = null): Promise<void> {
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

export async function loadPins(channelId: Id): Promise<void> {
  const pins = await api.listPins(channelId);
  app.update((state) =>
    state.activeChannelId === channelId && state.pinsOpen ? { ...state, pins } : state,
  );
}

export async function loadChannelPermissions(channelId: Id): Promise<void> {
  const access = await api.channelPermissions(channelId);
  app.update((state) =>
    state.activeChannelId === channelId
      ? { ...state, channelPermissions: previewed(state, channelId, access.permissions) }
      : state,
  );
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

export function behindPresent(state: AppState, conversationId: Id, newestId: Id | undefined): boolean {
  const latest = state.readStates[conversationId]?.lastMessageId ?? null;
  return latest !== null && newestId !== undefined && compareIds(latest, newestId) > 0;
}

export async function openChannel(channelId: Id): Promise<void> {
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

export async function startSession(token: string, user: User): Promise<void> {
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
    if (recall(`rcord.transfers.v1:${user.id}`) !== null) {
      void import("./transfers").then((loaded) => loaded.restoreTransfers()).catch(() => undefined);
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
  if (channel !== undefined && opensInPlace(channel.kind) && opened.activeChannelId !== channel.id) {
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

export function applyAccount(account: Account): void {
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

export async function signOut(): Promise<void> {
  const leaving = get(app).user?.id;
  if (leaving !== undefined && (get(transferEngineLoaded) || recall(`rcord.transfers.v1:${leaving}`) !== null)) {
    await import("./transfers").then((loaded) => loaded.abandonTransfers()).catch(() => undefined);
  }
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

export function showDiscover(): void {
  app.update((state) => ({ ...state, mode: "discover", profileCard: null }));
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

export function holdInvite(code: string | null): void {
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
  if (channel === undefined || !opensInPlace(channel.kind)) {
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
  held = false,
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
    handle = api.uploadFile(target, file, onProgress, voice, spoiler, false, held);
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
  return { done, abort: handle.abort, transfer: handle.transfer };
}

export function discardUpload(attachmentId: Id): void {
  void api.deleteUpload(attachmentId).catch(() => undefined);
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

export function showDirectMessage(dmId: Id, replyId: Id | null, message: DmMessage): void {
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

export function outboxPending(state: AppState): boolean {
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

export function conversationAnchor(state: AppState, target: OutboxTarget): Id | null {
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

export function queueMessage(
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

export async function flushOutbox(): Promise<void> {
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

export function retryOutboxSoon(): void {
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

export function explainSuperRefusal(failure: unknown, guildId: Id | null): boolean {
  if (!(failure instanceof api.ApiError) || failure.code !== SUPER_LIMIT_CODE) {
    return false;
  }
  playFx("ui.error");
  void import("./superQuota").then((loaded) => loaded.explainSuperLimit(guildId));
  return true;
}

export async function toggleReaction(messageId: Id, emoji: string, burst = false): Promise<void> {
  const state = get(app);
  const target = findMessage(state, messageId);
  if (target === null) {
    return;
  }
  const active = holdsReaction(target.reactions, emoji, burst);
  const guildId = state.activeGuildId;
  await run(async () => {
    try {
      const reactions = readReactions(
        active
          ? await api.removeReaction(target.channel_id, messageId, emoji, burst)
          : await api.addReaction(target.channel_id, messageId, emoji, burst),
      );
      app.update((current) =>
        patchMessage(current, messageId, (message) => ({ ...message, reactions })),
      );
    } catch (failure) {
      if (!explainSuperRefusal(failure, guildId)) {
        throw failure;
      }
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

export function closeSearch(): void {
  searchEpoch += 1;
  app.update((state) => ({ ...state, search: closedSearch() }));
}

export async function openDm(channel: DmChannel): Promise<void> {
  if (get(app).messageRequests.some((entry) => entry.dm_id === channel.id)) {
    app.update((state) => ({ ...state, mode: "home", homeView: "requests", profileCard: null, ...emptyDmConversation(null) }));
    return;
  }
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

export async function loadDmPins(dmId: Id): Promise<void> {
  const dmPins = await api.listDmPins(dmId);
  app.update((state) =>
    state.activeDmId === dmId && state.dmPinsOpen ? { ...state, dmPins } : state,
  );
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

export async function markDmRead(): Promise<void> {
  const dmId = get(app).activeDmId;
  if (dmId === null) {
    return;
  }
  app.update((state) => ({ ...markRead(state, dmId), dmUnreadMarkerId: null, dmManualUnreadId: null }));
  await sendAck("dm", dmId);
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

export function adoptIgnores(value: unknown): void {
  const ignoredUsers = readIds(value);
  app.update((state) => {
    const rich = { ...state.rich };
    for (const id of ignoredUsers) {
      if (rich[id] !== undefined) {
        rich[id] = { ...rich[id], activities: [] };
      }
    }
    return { ...state, ignoredUsers, rich };
  });
  scheduleReadStateRefresh();
  void loadSocial().catch(() => undefined);
  void import("./messageRequests").then((kit) => kit.refreshRequests()).catch(() => undefined);
}

export function readCloseFriends(value: unknown): Id[] {
  return Array.from(new Set(entries(value).filter(api.isId)));
}

export function flushActivities(): void {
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

export function retagWearers(state: AppState, guildId: Id, tag: WornTag | undefined): AppState {
  const swap = (existing: User): User => {
    if (existing.cosmetics?.tag?.guild_id !== guildId) {
      return existing;
    }
    const { tag: _worn, ...rest } = existing.cosmetics;
    return { ...existing, cosmetics: tag === undefined ? rest : { ...rest, tag } };
  };
  const directory: Record<Id, User> = {};
  for (const [key, entry] of Object.entries(state.directory)) {
    directory[key] = swap(entry);
  }
  return {
    ...state,
    user: state.user === null ? null : swap(state.user),
    members: state.members.map(swap),
    relationships: state.relationships.map((entry) => ({ ...entry, user: swap(entry.user) })),
    dms: state.dms.map((channel) => ({ ...channel, recipients: channel.recipients.map(swap) })),
    directory,
  };
}

export function replaceUser(state: AppState, incoming: User): AppState {
  const known = findUser(state, incoming.id);
  const user =
    incoming.cosmetics === undefined && known?.cosmetics !== undefined
      ? { ...incoming, cosmetics: known.cosmetics }
      : incoming;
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

export function openProfile(
  userId: Id,
  x: number,
  y: number,
  intent?: "timeout",
  origin: Element | null = null,
): void {
  const element = origin instanceof HTMLElement ? origin : null;
  profileOrigin = element;
  const box = element?.getBoundingClientRect() ?? null;
  const anchor =
    box === null || (box.width === 0 && box.height === 0)
      ? null
      : { left: box.left, top: box.top, right: box.right, bottom: box.bottom };
  app.update((state) => ({ ...state, profileCard: { userId, x, y, intent, anchor } }));
  void api
    .getUser(userId)
    .then((user) => {
      const read = readUser(user);
      if (read !== null) {
        app.update((state) => replaceUser(state, read));
      }
    })
    .catch(() => undefined);
}

export let profileOrigin: HTMLElement | null = null;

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
  const hold = streamHolds.get(key);
  const decision = holdDecision(streamPresence(presence, entry.source), hold?.since ?? null, Date.now(), hold?.limit);
  if (decision === "resume" || decision === "keep") {
    resumeStream(entry);
  } else {
    dropWatched([key]);
  }
}

function holdStream(entry: WatchedStream, limit: number = STREAM_HOLD_MS): void {
  const key = streamKey(entry.userId, entry.source);
  if (!streamHolds.has(key)) {
    streamHolds.set(key, {
      since: Date.now(),
      limit,
      timer: setTimeout(() => expireHold(key), limit),
    });
  }
  if (!entry.held) {
    markHeld(key, true, null);
  }
}

function pruneWatching(userId: Id, presence: VoicePresence | null): void {
  const now = Date.now();
  const gone: string[] = [];
  if (get(app).voice.suspended === true || comingBack) {
    return;
  }
  for (const entry of get(app).watching) {
    if (entry.userId !== userId) {
      continue;
    }
    const key = streamKey(entry.userId, entry.source);
    const hold = streamHolds.get(key);
    const decision = holdDecision(streamPresence(presence, entry.source), hold?.since ?? null, now, hold?.limit);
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

const SEAT_CHANGED =
  "Votre place dans le vocal a changé pendant le démarrage : la diffusion a été arrêtée. Vous pouvez recommencer.";
const CAPTURE_ENDED = "La capture s'est arrêtée pendant le démarrage. Vous pouvez recommencer.";

async function publishCapture(media: RtcModule, source: api.VideoSource, stream: MediaStream | null, profile: ShareProfile): Promise<void> {
  const connection = voiceConnection;
  const track = stream?.getVideoTracks()[0] ?? null;
  const sound = stream?.getAudioTracks()[0] ?? null;
  if (connection === null) {
    return;
  }
  if (stream === null || track !== null) {
    await media.publishVideo(connection, source, track, profile).catch(() => false);
  }
  if (source === "screen" && (stream === null || sound !== null)) {
    await media.publishScreenAudio(connection, sound).catch(() => false);
  }
}

export async function beginBroadcast(
  source: api.VideoSource,
  capture: (media: RtcModule) => Promise<MediaStream>,
  profile: ShareProfile,
  adopt: (stream: MediaStream) => void,
): Promise<boolean> {
  const media = rtc;
  const epoch = voiceEpoch;
  if (voiceConnection === null || media === null || !get(app).voice.connected) {
    shareFailureKind = null;
    noteBroadcastError("Rejoignez un salon vocal avant de diffuser");
    return false;
  }
  let stream: MediaStream;
  shareFailureKind = null;
  try {
    stream = await capture(media);
  } catch (failure) {
    shareFailureKind = failure instanceof Error && "kind" in failure && typeof failure.kind === "string" ? failure.kind : null;
    noteBroadcastError(shareFailure(failure));
    return false;
  }
  const kept = (): boolean => epoch === voiceEpoch && stream.getVideoTracks()[0]?.readyState !== "ended";
  const flags = (live: boolean): api.VoiceStreamPatch => (source === "screen" ? { self_stream: live } : { self_video: live });
  let asked = false;
  opening.add(stream);
  try {
    if (kept()) {
      asked = true;
      await api.setVoiceStream(flags(true));
    }
    if (kept()) {
      clearBroadcastError();
      await publishCapture(media, source, stream, profile);
    }
    if (kept()) {
      adopt(stream);
      return true;
    }
  } catch (failure) {
    media.stopStream(stream);
    noteBroadcastError(shareFailure(failure));
    return false;
  } finally {
    opening.delete(stream);
  }
  media.stopStream(stream);
  if (voiceTarget !== null || shareFailures.holding()) {
    noteBroadcastError(epoch === voiceEpoch ? CAPTURE_ENDED : SEAT_CHANGED);
  }
  if (asked && voiceTarget !== null) {
    await publishCapture(media, source, null, profile);
    await api.setVoiceStream(flags(false)).catch(() => undefined);
  }
  return false;
}

let broadcastError: string | null = null;

export const shareFailures = new ShareFailureRoute();

function noteBroadcastError(text: string): void {
  if (shareFailures.route({ text, kind: shareFailureKind }) === "picker") {
    return;
  }
  broadcastError = text;
  app.update((state) => ({ ...state, error: text }));
}

function clearBroadcastError(): void {
  shareFailures.clear();
  const text = broadcastError;
  broadcastError = null;
  if (text !== null) {
    app.update((state) => (state.error === text ? { ...state, error: null } : state));
  }
}

export type ScreenShareOptions = {
  fps?: number;
  audio?: boolean;
  surface?: ShareSurface;
  remember?: boolean;
  onRetry?: () => void;
};

export function remembersShareChoice(options: ScreenShareOptions): boolean {
  return options.audio !== undefined && options.remember !== false;
}

let shareFailureKind: string | null = null;

function releaseNativeShare(): void {
  const share = nativeShare;
  nativeShare = null;
  if (share !== null) {
    void share.stop();
  }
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

export async function startCamera(): Promise<boolean> {
  if (get(app).cameraOn) {
    return true;
  }
  const cameraId = get(app).audio.cameraId;
  cameraStart ??= beginBroadcast(
    "camera",
    (media) => media.captureCamera(cameraId).then(decorateCamera),
    "720p30",
    adoptCamera,
  ).finally(() => {
    cameraStart = null;
  });
  return cameraStart;
}

function adoptCamera(stream: MediaStream): void {
  cameraCapture = stream;
  for (const track of stream.getVideoTracks()) {
    track.addEventListener("ended", () => void endCamera(true), { once: true });
  }
  app.update((state) => ({
    ...state,
    cameraOn: true,
    localVideo: { ...state.localVideo, camera: stream },
  }));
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
    forgetStream(dropped.userId, dropped.source);
  }
  const quality = existing?.quality ?? media.preferredQuality(current.user?.id ?? null);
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
  if (source === "screen" && existing === undefined) {
    playFx("stream.watch_start");
  }
  return true;
}

function forgetStream(userId: Id, source: api.VideoSource): boolean {
  const watched = get(app).watching.some((entry) => entry.userId === userId && entry.source === source);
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
  return watched;
}

export function stopWatching(userId: Id, source: api.VideoSource): void {
  if (forgetStream(userId, source) && source === "screen") {
    playFx("stream.watch_stop");
  }
}

export function setSoundboard(update: (soundboard: SoundboardState) => SoundboardState): void {
  app.update((state) => ({ ...state, soundboard: update(state.soundboard) }));
}

const BADGE_MAX_MS = 5_000;

export function showBadge(userId: Id, name: string, emoji: string | null, durationMs: number): void {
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

export const hushTimers = new Map<Id, ReturnType<typeof setTimeout>>();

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
  if (payload.entrance === true) {
    playEntranceCue(payload, userId);
    showBadge(userId, name, typeof payload.emoji === "string" ? payload.emoji : null, duration);
    return;
  }
  if (inLocalSet(get(app), "soundboardMuted", userId)) {
    hushClip(userId, duration);
    return;
  }
  showBadge(userId, name, typeof payload.emoji === "string" ? payload.emoji : null, duration);
}

function playEntranceCue(payload: Record<string, unknown>, userId: Id): void {
  const state = get(app);
  const cue = entranceCue(payload);
  const allowed = entranceAllowed({
    enabled: state.audio.entranceSounds,
    connected: state.voice.connected,
    sameChannel: text(payload.channel_id) === state.voiceChannelId,
    deafened: state.voice.deafened || state.voice.serverDeafened,
    ignored: inLocalSet(state, "soundboardMuted", userId),
  });
  if (cue === null || !allowed) {
    return;
  }
  const gain = entranceGain(payload.volume, state.audio.soundboardVolume);
  void import("./entrancePlayer")
    .then((player) => player.playEntrance(cue, gain, state.audioOutputId))
    .catch(() => false);
}

export type SoundChoice = { builtin: string } | { sound: api.GuildSound };

export function focusStream(userId: Id, source: api.VideoSource): void {
  app.update((state) => ({ ...state, focusedStream: streamKey(userId, source) }));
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

export function openReport(target: ReportTarget): void {
  app.update((state) => ({ ...state, reportTarget: target, profileCard: null }));
}

app.subscribe((state) => rtc?.saveVideoData(state.settings.ui.data_saver_mode === true));
