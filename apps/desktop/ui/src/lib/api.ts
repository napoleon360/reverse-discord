import { DESKTOP } from "./platform";
import { normalizeServerAddress, sameServer, serverAddressIssue, socketAddress } from "./serverAddress";
import type { AppMessage } from "./appTypes";
import type { CustomStatus } from "./richPresence";
import type { CosmeticTheme, Cosmetics } from "./cosmeticIds";

export { serverAddressIssue };

export type Id = string;

export type User = {
  id: Id;
  username: string;
  display_name: string | null;
  avatar_url: string | null;
  banner_url?: string | null;
  bio?: string | null;
  custom_status?: string | null;
  bot?: boolean;
  system?: boolean;
  official?: boolean;
  cosmetics?: Cosmetics;
};

export type ProfilePatch = {
  display_name?: string | null;
  avatar_url?: string | null;
  banner_url?: string | null;
  bio?: string | null;
  custom_status?: string | null;
};

export type PresenceValue = "online" | "idle" | "dnd" | "offline";

export type RelationshipKind = "pending_out" | "pending_in" | "friend" | "blocked";

export type Relationship = {
  user: User;
  kind: RelationshipKind;
  status?: PresenceValue | null;
  nickname?: string | null;
};

export type DmChannel = {
  id: Id;
  is_group: boolean;
  name: string | null;
  recipients: User[];
  owner_id?: Id | null;
  icon_url?: string | null;
  saved_notes?: boolean;
  is_encrypted?: boolean;
  is_system_dm?: boolean;
};

export type SealedPayload = { ciphertext: string; nonce: string; sender_key_id: string };

export type ThreadInfo = {
  id: Id;
  guild_id: Id;
  parent_channel_id: Id;
  starter_message_id: Id | null;
  creator_id: Id;
  name: string;
  archived: boolean;
  message_count: number;
  last_message_id: Id | null;
  created_at: number;
};

export type DmPrivacy = "everyone" | "guild_members" | "friends_only";

export type FriendRequestPrivacy = "everyone" | "guild_members" | "none";

export type SearchFilters = Partial<
  Record<"author_id" | "channel_id" | "before" | "after" | "has", string>
>;

export type Attachment = {
  id: Id;
  message_id: Id | null;
  filename: string;
  content_type: string | null;
  size_bytes: number;
  width: number | null;
  height: number | null;
  url: string;
  thumb_url: string | null;
  duration_ms?: number | null;
  waveform?: string | null;
  spoiler?: boolean;
  encrypted?: boolean;
  animated?: boolean;
  description?: string | null;
};

export type CustomEmoji = {
  id: Id;
  guild_id: Id;
  name: string;
  creator_id: Id;
  animated: boolean;
  created_at: number;
};

export type GuildMemberProfile = {
  guild_id: Id;
  user_id: Id;
  nick: string | null;
  avatar_url: string | null;
  bio: string | null;
  accent_color: number | null;
  theme?: CosmeticTheme;
  avatar_decoration?: string;
  profile_effect?: string;
  nameplate?: string;
};

export type GuildProfilePatch = {
  nick?: string | null;
  bio?: string | null;
  accent_color?: number | null;
  theme?: CosmeticTheme | null;
  avatar_decoration?: string | null;
  profile_effect?: string | null;
  nameplate?: string | null;
};

export type VoiceNote = { durationMs: number; waveform: string };

export const MESSAGE_MAX_CHARS = 4000;

export type EmbedThumbnail = { url: string; width: number; height: number };

export type Embed = {
  url: string;
  kind: "link" | "video" | "image";
  provider: "youtube" | "generic";
  site_name: string | null;
  author_name: string | null;
  title: string | null;
  description: string | null;
  theme_color: string | null;
  video_id: string | null;
  thumbnail: EmbedThumbnail | null;
};

export type DmMessage = {
  id: Id;
  dm_id: Id;
  author_id: Id;
  content: string;
  edited: boolean;
  reply_to?: Id | null;
  pinned?: boolean;
  reactions?: ReactionSummary[];
  attachments?: Attachment[];
  mentions?: User[];
  mention_roles?: Id[];
  mention_everyone?: boolean;
  poll?: Poll;
  embeds?: Embed[];
  embeds_suppressed?: boolean;
  silent?: boolean;
  expires_at?: number;
  encrypted?: SealedPayload | null;
  system_notice_kind?: SystemNoticeKind;
  system_card?: SystemCard;
  stickers?: StickerItem[];
  forwarded?: ForwardedMessage;
  app?: AppMessage;
};

export type StickerFormat = "png" | "apng" | "webp" | "gif";

export type StickerItem = { id: Id; guild_id: Id; name: string; format: StickerFormat; url: string };

export type ForwardedMessage = {
  kind: "channel" | "dm";
  guild_id?: Id;
  channel_id: Id;
  message_id: Id;
  author_id?: Id;
  author_name: string;
  content: string;
  attachment_count: number;
};

export type SystemNoticeKind = "security" | "announcement" | "moderation" | "export";

export type LoginAlertState = "pending" | "acknowledged" | "revoked";

export type HealthReport = {
  generated_at: number;
  window_days: number;
  since: number | null;
  disk_free_bytes: number | null;
  disk_total_bytes: number | null;
  database_bytes: number;
  media_bytes: number;
  new_accounts: number;
  active_sessions: number;
  server_errors: number;
};

export type SystemCard =
  | { kind: "login_alert"; session_id: Id; state: LoginAlertState }
  | { kind: "health_report"; report: HealthReport }
  | { kind: "changelog"; version: string; previous_version: string | null };

export type PollAnswer = { answer_id: number; text: string; votes: number; me_voted: boolean };

export type Poll = {
  question: string;
  answers: PollAnswer[];
  allow_multiselect: boolean;
  voters: number;
};

export type PollDraft = { question: string; answers: string[]; allow_multiselect: boolean };

export type PollTarget = { kind: "channel"; channelId: Id } | { kind: "dm"; dmId: Id };

export type BookmarkKey = { id: Id; message_id: Id; attachment_id: Id | null };

export type Bookmark = BookmarkKey & { created_at: number } & (
    | { kind: "channel"; guild_id: Id; message: Message }
    | { kind: "dm"; message: DmMessage }
  );

export type DmSearchHit = { message: DmMessage; score: number };

export type DmSearchResults = { total: number; offset: number; limit: number; hits: DmSearchHit[] };

export type ReactionSummary = { emoji: string; count: number; me: boolean };

export type ReactionUsers = { emoji: string; count: number; users: User[] };

export type ReadState = {
  channel_id: Id;
  guild_id: Id | null;
  last_read_message_id: Id | null;
  last_message_id: Id | null;
  mention_count: number;
  unread_count: number;
  manual?: boolean;
};

export type OverwriteTarget = "role" | "member";

export type ChannelOverwrite = {
  channel_id: Id;
  target_id: Id;
  target_kind: OverwriteTarget;
  allow: number;
  deny: number;
};

export type HistoryCursor = { before?: Id; after?: Id; around?: Id };

export type UploadTarget = { channelId: Id } | { dmId: Id };

export type UploadHandle = { done: Promise<Attachment>; abort: () => void };

export type Role = {
  id: Id;
  guild_id: Id;
  name: string;
  permissions: number;
  position: number;
  color: number;
  hoist: boolean;
  mentionable?: boolean;
};

export type RoleSpec = {
  name?: string;
  color?: number;
  hoist?: boolean;
  mentionable?: boolean;
  position?: number;
  permissions?: number;
};

export type MemberRoles = { user_id: Id; role_ids: Id[] };

export type ChannelPermissions = { channel_id: Id; permissions: number };

export type SearchSort = "relevance" | "date";

export type SearchHit = { message: Message; score: number };

export type SearchResults = {
  total: number;
  offset: number;
  limit: number;
  hits: SearchHit[];
};

export type Session = {
  token: string;
  user: User;
  device_token?: string | null;
  refresh_token?: string | null;
  expires_at?: number | null;
};

export type GuildTemplate = "gaming" | "friends" | "study_group" | "school_club";

export type Guild = {
  id: Id;
  name: string;
  owner_id: Id;
  icon_url?: string | null;
  banner_url?: string | null;
};

export type GuildPatch = { name?: string; icon_url?: string | null };

export type ChannelKind = "text" | "voice" | "category" | "forum" | "stage";

export type GuildFolder = { id: number | null; name?: string; color?: number; guild_ids: Id[] };

export type AutomodTrigger = "keyword" | "link" | "invite" | "mention_spam" | "spam" | "raid";

export type AutomodAlert = {
  rule_id: Id;
  rule_name: string;
  trigger_type: AutomodTrigger;
  channel_id: Id;
  matched?: string;
  blocked: boolean;
  timeout_secs?: number;
};

export type ChannelPatch = {
  name?: string;
  position?: number;
  parent_id?: Id | null;
  topic?: string;
  slowmode_secs?: number;
  user_limit?: number;
  is_temp_voice_generator?: boolean;
  is_announcement?: boolean;
};

export type ChannelPlacement = { id: Id; position: number; parent_id?: Id | null };

export type InviteInfo = {
  code: string;
  guild_id: Id;
  inviter_id: Id;
  max_uses: number | null;
  uses: number;
  expires_at: number | null;
  created_at: number;
};

export type Channel = {
  id: Id;
  guild_id: Id;
  name: string;
  kind: ChannelKind;
  parent_id: Id | null;
  position: number;
  topic?: string;
  slowmode_secs?: number;
  user_limit?: number;
  stage?: boolean;
  voice_status?: string;
  is_temp_voice_generator?: boolean;
  temp_voice_owner_id?: Id;
  is_announcement?: boolean;
};

export function shaped(channel: Channel): Channel {
  return channel.kind === "stage" ? { ...channel, kind: "voice", stage: true } : channel;
}

export type Message = {
  id: Id;
  channel_id: Id;
  author_id: Id;
  content: string;
  edited: boolean;
  reply_to: Id | null;
  pinned?: boolean;
  reactions?: ReactionSummary[];
  attachments?: Attachment[];
  mentions?: User[];
  mention_roles?: Id[];
  mention_everyone?: boolean;
  poll?: Poll;
  embeds?: Embed[];
  embeds_suppressed?: boolean;
  thread_id?: Id;
  thread?: ThreadInfo;
  silent?: boolean;
  expires_at?: number;
  automod?: AutomodAlert;
  author_bot?: boolean;
  app?: AppMessage;
  stickers?: StickerItem[];
  forwarded?: ForwardedMessage;
  crossposted?: boolean;
};

export type SendOptions = { silent?: boolean; ttlSecs?: number | null; ping?: boolean };

export type ReminderPreview = { author_id: Id; excerpt: string };

export type Reminder = {
  id: Id;
  guild_id?: Id;
  channel_id?: Id;
  dm_id?: Id;
  message_id: Id;
  note?: string;
  remind_at: number;
  fired: boolean;
  created_at: number;
  preview?: ReminderPreview;
};

function sendFlags(options: SendOptions): Record<string, unknown> {
  const flags: Record<string, unknown> = {};
  if (options.silent === true) {
    flags.silent = true;
  }
  if (typeof options.ttlSecs === "number" && options.ttlSecs > 0) {
    flags.ttl_secs = options.ttlSecs;
  }
  if (options.ping === true) {
    flags.mention_replied_user = true;
  }
  return flags;
}

export type Invite = { code: string; guild_id: Id };

export type InviteAcceptance = { code: string; guild_id: Id; guild?: Guild; joined?: boolean };

export type InvitePreview = {
  code: string;
  guild_id: Id;
  guild_name: string;
  guild_icon_url: string | null;
  guild_banner_url: string | null;
  member_count: number;
  online_count: number;
  inviter_name: string | null;
  expires_at: number | null;
  max_uses: number | null;
  uses: number;
  paused?: boolean;
};

export type TurnServer = { urls: string[]; username: string; credential: string; expires_at: number };

export type VoiceServer = {
  guild_id: Id | null;
  channel_id: Id;
  dm_id: Id | null;
  mode: "sfu" | "p2p";
  endpoint: string | null;
  token: string | null;
  ssrc: number;
  participants: Id[];
  ice_servers: string[];
  turn: TurnServer | null;
};

export type VideoSource = "screen" | "camera";

export type StreamQuality = "auto" | "720p30" | "1080p30" | "720p60" | "1080p60" | "1440p60";

export type TrackKind = "video" | "audio";

export type SfuSubscription = {
  mid: string;
  user_id: Id;
  source?: VideoSource;
  quality?: StreamQuality;
  track?: TrackKind;
};

export type SfuPublication = { mid: string; source: VideoSource; track?: TrackKind; profile?: StreamQuality };

export type ProbeToken = { channel_id: Id; token: string; ssrc: number };

export type GuildSound = {
  id: Id;
  guild_id: Id;
  name: string;
  emoji: string | null;
  uploader_id: Id;
  content_type: string;
  duration_ms: number;
  volume: number;
  created_at: number;
};

export type SoundboardPlay = { sound_id: Id } | { builtin: string };

export type SoundboardEvent = {
  guild_id: Id | null;
  channel_id: Id;
  dm_id?: Id;
  user_id: Id;
  sound_id?: Id;
  builtin?: string;
  name: string;
  emoji: string | null;
  duration_ms: number;
};

export type SfuAnswer = { session: string; sdp: string | null };

export type SfuNegotiation = {
  token?: string | null;
  session?: string | null;
  sdp?: string | null;
  subscriptions: SfuSubscription[];
  publications?: SfuPublication[];
};

export type VoiceStreamPatch = {
  self_stream?: boolean;
  self_video?: boolean;
  whisper_targets?: Id[];
  priority_speaking?: boolean;
  allow_voice_replay?: boolean;
};

export type VoiceModeration = {
  server_mute?: boolean;
  server_deaf?: boolean;
  channel_id?: Id;
  disconnect?: boolean;
};

export type RegistrationMode = "open" | "invite_only" | "closed";

export type InstanceInfo = {
  registration_mode: RegistrationMode;
  max_file_bytes: number;
  email_enabled?: boolean;
  passkeys_enabled?: boolean;
  webauthn_rp_id?: string | null;
  webauthn_origin?: string | null;
  username_cooldown_days?: number;
  qr_login_enabled?: boolean;
};

export type Account = {
  user: User;
  is_instance_admin: boolean;
  storage_used_bytes: number;
  storage_quota_bytes: number | null;
  max_file_bytes: number;
  totp_enabled: boolean;
  backup_codes_outdated?: boolean;
  email?: string | null;
  email_verified?: boolean;
  pending_email?: string | null;
  username_changed_at?: number | null;
  username_available_at?: number | null;
  passkey_count?: number;
};

export type RevokedSessions = { revoked_sessions: number; device_token?: string | null };

export type SessionInfo = {
  id: Id;
  user_agent: string | null;
  device?: string | null;
  ip_addr: string | null;
  created_at: number;
  last_seen_at: number;
  expires_at: number;
  current: boolean;
};

export type TotpSetup = { secret: string; uri: string };

export type TotpEnabled = { backup_codes: string[]; revoked_sessions: number; device_token?: string | null };

export type TotpStatus = { totp_enabled: boolean; device_token?: string | null };

export type TotpBackupCodes = { backup_codes: string[] };

export const MFA_REQUIRED_CODE = 40011;
export const MFA_INVALID_CODE = 40012;
export const SUDO_CODE = 40058;

export type GuildBan = {
  guild_id: Id;
  user: User;
  moderator_id: Id | null;
  reason: string | null;
  created_at: number;
};

export type MemberTimeout = { user_id: Id; communication_disabled_until: number };

export type MemberUpdate = {
  guild_id: Id;
  user_id: Id;
  role_ids: Id[];
  communication_disabled_until?: number | null;
};

export type AuditActionType =
  | "guild_update"
  | "channel_create"
  | "channel_update"
  | "channel_delete"
  | "overwrite_create"
  | "overwrite_update"
  | "overwrite_delete"
  | "role_create"
  | "role_update"
  | "role_delete"
  | "member_kick"
  | "member_ban_add"
  | "member_ban_remove"
  | "member_timeout"
  | "member_role_update"
  | "member_voice_moderate"
  | "message_delete"
  | "message_bulk_delete"
  | "sound_create"
  | "sound_delete"
  | "emoji_create"
  | "emoji_delete"
  | "automod_rule_create"
  | "automod_rule_update"
  | "automod_rule_delete"
  | "automod_block_message"
  | "member_move"
  | "member_server_mute"
  | "member_server_deafen"
  | "member_disconnect"
  | "forum_tag_create"
  | "forum_tag_update"
  | "forum_tag_delete"
  | "forum_post_update"
  | "bot_add"
  | "webhook_create"
  | "webhook_delete"
  | "automation_create"
  | "automation_update"
  | "automation_delete"
  | "automation_run"
  | "sticker_create"
  | "sticker_update"
  | "sticker_delete"
  | "message_reactions_clear"
  | "member_nick_update"
  | "automod_raid_lockdown"
  | "automod_raid_lift"
  | "onboarding_update";

export type AuditLogEntry = {
  id: Id;
  guild_id: Id;
  actor_id: Id | null;
  target_id: Id | null;
  action_type: AuditActionType;
  changes: unknown;
  reason: string | null;
  created_at: number;
};

export type AuditLogPage = { entries: AuditLogEntry[]; users: User[] };

export type AuditLogQuery = {
  actionType?: AuditActionType | null;
  actorId?: Id | null;
  targetId?: Id | null;
  before?: Id | null;
  limit?: number;
};

export const REPORT_STATUSES = ["open", "resolved", "dismissed"] as const;

export type ReportStatus = (typeof REPORT_STATUSES)[number];

export type Report = {
  id: Id;
  guild_id: Id;
  reporter_id: Id | null;
  target_user_id: Id | null;
  target_message_id: Id | null;
  channel_id: Id | null;
  message_content: string | null;
  reason: string;
  status: ReportStatus;
  resolved_by: Id | null;
  resolved_at: number | null;
  created_at: number;
};

export type ReportRequest = {
  target_user_id?: Id;
  target_message_id?: Id;
  channel_id?: Id;
  reason: string;
};

export type InstanceSettings = {
  registration_mode: RegistrationMode;
  default_storage_quota_bytes: number | null;
  max_file_bytes: number;
  max_guilds_per_user: number | null;
  pending_upload_retention_hours: number;
  message_retention_days: number | null;
  attachment_retention_days: number | null;
  audit_log_retention_days: number | null;
  instance_storage_quota_bytes?: number | null;
  link_previews_enabled?: boolean;
};

export type InstanceSettingsPatch = Partial<InstanceSettings>;

export type InstancePrivacy = {
  policy: string;
  updated_at: number | null;
  message_retention_days: number | null;
  attachment_retention_days: number | null;
  audit_log_retention_days: number | null;
  pending_upload_retention_hours: number;
};

export type BulkDeleteResult = { ids: Id[]; channel_id: Id; guild_id: Id };

export type InstanceInvite = {
  code: string;
  created_by: Id | null;
  max_uses: number | null;
  uses: number;
  expires_at: number | null;
  created_at: number;
};

export type AdminOverview = {
  users: number;
  disabled_users: number;
  deleted_users: number;
  admins: number;
  guilds: number;
  channels: number;
  messages: number;
  attachments: number;
  attachment_bytes: number;
  database_bytes: number;
  files_on_disk_bytes: number;
  memory_rss_bytes: number | null;
  uptime_secs: number;
  online_users: number;
  voice_sessions: number;
  open_reports: number;
  registration_mode: RegistrationMode;
  version: string;
};

export type AdminUser = {
  user: User;
  is_instance_admin: boolean;
  is_disabled: boolean;
  deleted: boolean;
  storage_used_bytes: number;
  storage_quota_bytes: number | null;
  guilds_owned: number;
  active_sessions: number;
  created_at: number;
};

export type AdminUserPatch = {
  is_disabled?: boolean;
  storage_quota_bytes?: number | null;
};

export type AdminGuild = {
  guild: Guild;
  owner: User | null;
  members: number;
  channels: number;
  messages: number;
};

export type PurgeReport = {
  expired_sessions: number;
  orphan_uploads: number;
  stray_files: number;
  expired_messages: number;
  expired_attachments: number;
  expired_audit_entries: number;
  expired_link_previews?: number;
};

export type BackupReport = {
  directory: string;
  database_bytes: number;
  files: number;
  archive_bytes: number;
  created_at: number;
};

export type ThemeName =
  | "dark"
  | "light"
  | "midnight_obsidian"
  | "abyssal_cyan"
  | "crimson_eclipse"
  | "emerald_forest";

export type UiSettings = {
  theme: ThemeName;
  font_scale: number;
  ptt_enabled: boolean;
  ptt_key: string;
  ptt_release_ms: number;
  vad_threshold: number;
  accent_color?: number | null;
  dm_privacy?: DmPrivacy;
  friend_request_privacy?: FriendRequestPrivacy;
  dnd_allow_close_friends?: boolean;
  receive_system_announcements?: boolean;
  onboarding_completed?: boolean;
  data_saver_mode?: boolean;
  guild_folders?: GuildFolder[];
  user_volumes?: Record<Id, number>;
  avatar_motion?: "hover" | "always" | null;
  app_icon?: "classic" | "aurora" | "ember" | "forest" | "night" | "petal" | null;
  typing_indicator?: "dots" | "wave" | "bar" | "keyboard" | null;
  updated_at: number | null;
};

export type UiSettingsPatch = Partial<Omit<UiSettings, "updated_at">>;

export type NotificationLevel = "all" | "mentions" | "nothing";

export type NotificationScope = "global" | "guild" | "channel" | "dm";

export type NotificationTarget = { scope: NotificationScope; scope_id: Id | null };

export type NotificationSetting = NotificationTarget & {
  level: NotificationLevel;
  muted_until: number | null;
  suppress_everyone: boolean;
};

export type UserSettings = { ui: UiSettings; notifications: NotificationSetting[] };

export type UserSettingsPatch = {
  ui?: UiSettingsPatch;
  notifications?: NotificationSetting[];
  reset?: NotificationTarget[];
};

export class ApiError extends Error {
  status: number;
  code: number | null;
  retryAfter: number | null;

  constructor(status: number, code: number | null, message: string, retryAfter: number | null = null) {
    super(message);
    this.name = "ApiError";
    this.status = status;
    this.code = code;
    this.retryAfter = retryAfter;
  }
}

export class UnreachableError extends TypeError {
  constructor(cause: unknown) {
    super(cause instanceof Error && cause.message ? cause.message : "Serveur injoignable");
    this.name = "UnreachableError";
  }
}

const LOCAL_BASE_URL = "http://127.0.0.1:8080";

function servedBySameOrigin(): boolean {
  if (typeof document === "undefined") {
    return false;
  }
  return document.querySelector('meta[name="rcord-api"]')?.getAttribute("content") === "same-origin";
}

function servedOrigin(): string | null {
  if (typeof window === "undefined" || DESKTOP) {
    return null;
  }
  if (window.location.protocol !== "https:" && !servedBySameOrigin()) {
    return null;
  }
  return serverAddressIssue(window.location.origin) === null ? window.location.origin : null;
}

export const SERVED_ORIGIN = servedOrigin();
export const DEFAULT_BASE_URL = SERVED_ORIGIN ?? (DESKTOP ? "" : LOCAL_BASE_URL);
export const UPLOAD_MAX_BYTES = 10 * 1024 * 1024;
export const HTTPS_REQUIRED_CODE = 40030;
export const ATTACHMENTS_PER_MESSAGE = 10;
export const UPLOAD_ABORTED = 499;
export const BULK_DELETE_MIN = 2;
export const BULK_DELETE_MAX = 100;
const DECIMAL_ID = /^\d{1,20}$/;

export let baseUrl = DEFAULT_BASE_URL;
export let token: string | null = null;
let refreshToken: string | null = null;
let accountId: string | null = null;
let refreshing: Promise<RenewalOutcome> | null = null;
export type Renewal = { token: string; refresh_token?: string | null; expires_at?: number | null };
type Hooks = {
  refreshed?: (renewal: Renewal) => void;
  stored?: () => { token: string | null; refresh: string | null; expires: number | null };
  sudo?: () => Promise<boolean>;
};
let hooks: Hooks = {};

export async function elevate(): Promise<boolean> {
  return (await hooks.sudo?.()) ?? false;
}

export function normalizeBaseUrl(raw: string): string {
  return normalizeServerAddress(raw);
}

export function configure(options: {
  baseUrl?: string;
  token?: string | null;
  refresh?: string | null;
  account?: string | null;
  hooks?: Hooks;
}): void {
  if (options.baseUrl !== undefined) {
    baseUrl = normalizeBaseUrl(options.baseUrl);
  }
  if (options.token !== undefined) {
    token = options.token;
  }
  if (options.refresh !== undefined) {
    refreshToken = options.refresh;
  }
  if (options.account !== undefined) {
    accountId = options.account;
  }
  if (options.hooks !== undefined) {
    hooks = options.hooks;
  }
}

function adopt(session: Renewal): void {
  token = session.token;
  refreshToken = SERVED_ORIGIN === null ? (session.refresh_token ?? null) : null;
}

export type RenewalOutcome = "renewed" | "refused" | "unavailable";

async function rotate(before: string | null): Promise<RenewalOutcome> {
  const kept = hooks.stored?.();
  if (kept?.token && kept.token !== before) {
    const renewal = { token: kept.token, refresh_token: kept.refresh, expires_at: kept.expires };
    adopt(renewal);
    hooks.refreshed?.(renewal);
    return "renewed";
  }
  try {
    const response = await fetch(`${baseUrl}/api/v1/auth/refresh`, {
      method: "POST",
      headers: { "content-type": "application/json" },
      body: JSON.stringify({
        ...(refreshToken === null ? {} : { refresh_token: refreshToken }),
        ...(accountId === null ? {} : { user_id: accountId }),
      }),
    });
    if (!response.ok) {
      return response.status === 401 || response.status === 403 ? "refused" : "unavailable";
    }
    const session = (await response.json()) as Session;
    adopt(session);
    hooks.refreshed?.(session);
    return "renewed";
  } catch {
    return "unavailable";
  }
}

export function refreshSession(): Promise<RenewalOutcome> {
  const before = token;
  const run = async (): Promise<RenewalOutcome> =>
    typeof navigator !== "undefined" && navigator.locks
      ? await navigator.locks.request("rcord-refresh", () => rotate(before))
      : rotate(before);
  const flight =
    refreshing ??
    run().finally(() => {
      refreshing = null;
    });
  refreshing = flight;
  return flight;
}

export function getBaseUrl(): string {
  return baseUrl;
}

export function getToken(): string | null {
  return token;
}

export function gatewayUrl(): string {
  return socketAddress(baseUrl, "/gateway");
}

export function isId(value: unknown): value is Id {
  return typeof value === "string" && DECIMAL_ID.test(value);
}

export function idSegment(id: Id): string {
  if (!isId(id)) {
    throw new Error("Identifiant invalide");
  }
  return id;
}

export function absoluteUrl(path: string | null | undefined): string | null {
  if (typeof path !== "string" || path === "") {
    return null;
  }
  if (/^[a-z][a-z0-9+.-]*:/i.test(path)) {
    return baseUrl === "" ? null : sameServer(path, baseUrl);
  }
  return path.startsWith("/") && !path.startsWith("//") ? `${baseUrl}${path}` : null;
}

function historyQuery(cursor: HistoryCursor, limit: number): URLSearchParams {
  const query = new URLSearchParams({ limit: String(limit) });
  if (cursor.around !== undefined) {
    query.set("around", idSegment(cursor.around));
  } else if (cursor.before !== undefined) {
    query.set("before", idSegment(cursor.before));
  } else if (cursor.after !== undefined) {
    query.set("after", idSegment(cursor.after));
  }
  return query;
}

export function toApiError(status: number, text: string): ApiError {
  try {
    const parsed = JSON.parse(text) as { code?: unknown; message?: unknown; retry_after?: unknown };
    if (typeof parsed.message === "string") {
      const code = typeof parsed.code === "number" ? parsed.code : null;
      const wait = typeof parsed.retry_after === "number" ? parsed.retry_after : null;
      return new ApiError(status, code, parsed.message, wait);
    }
  } catch {
    return new ApiError(status, null, text.trim() || `Erreur HTTP ${status}`);
  }
  return new ApiError(status, null, text.trim() || `Erreur HTTP ${status}`);
}

export async function request<T>(
  method: string,
  path: string,
  body?: unknown,
  authenticated = true,
  retried = false,
): Promise<T> {
  try {
    return await send<T>(method, path, body, authenticated);
  } catch (failure) {
    const code = failure instanceof ApiError && authenticated && !retried ? failure.code : null;
    if (code === 40001 && token !== null && path !== "/auth/logout") {
      const outcome = await refreshSession();
      if (outcome === "unavailable") {
        throw new UnreachableError(null);
      }
      if (outcome === "refused") {
        throw failure;
      }
      return request<T>(method, path, body, authenticated, true);
    }
    if (code === SUDO_CODE && (await hooks.sudo?.())) {
      return request<T>(method, path, body, authenticated, true);
    }
    throw failure;
  }
}

async function send<T>(method: string, path: string, body: unknown, authenticated: boolean): Promise<T> {
  const headers: Record<string, string> = {};
  if (body !== undefined) {
    headers["content-type"] = "application/json";
  }
  if (authenticated && token) {
    headers["authorization"] = `Bearer ${token}`;
  }
  let response: Response;
  let text: string;
  try {
    response = await fetch(`${baseUrl}/api/v1${path}`, {
      method,
      headers,
      body: body === undefined ? undefined : JSON.stringify(body),
    });
    text = await response.text();
  } catch (failure) {
    throw new UnreachableError(failure);
  }
  if (!response.ok) {
    throw toApiError(response.status, text);
  }
  const contentType = response.headers.get("content-type") ?? "";
  if (!contentType.includes("application/json")) {
    return undefined as unknown as T;
  }
  return JSON.parse(text) as T;
}

export async function register(
  username: string,
  password: string,
  inviteCode: string | null = null,
): Promise<Session> {
  const body: Record<string, string> = { username, password };
  if (inviteCode !== null && inviteCode.trim() !== "") {
    body.invite_code = inviteCode.trim();
  }
  const session = await request<Session>("POST", "/auth/register", body, false);
  adopt(session);
  return session;
}

export async function fetchInstance(serverUrl: string): Promise<InstanceInfo> {
  const response = await fetch(`${normalizeBaseUrl(serverUrl)}/api/v1/instance`);
  const text = await response.text();
  if (!response.ok) {
    throw toApiError(response.status, text);
  }
  const parsed = JSON.parse(text) as Partial<InstanceInfo>;
  const mode = parsed.registration_mode;
  return {
    registration_mode: mode === "invite_only" || mode === "closed" ? mode : "open",
    max_file_bytes: typeof parsed.max_file_bytes === "number" ? parsed.max_file_bytes : UPLOAD_MAX_BYTES,
    email_enabled: parsed.email_enabled === true,
    passkeys_enabled: parsed.passkeys_enabled === true,
    webauthn_rp_id: typeof parsed.webauthn_rp_id === "string" ? parsed.webauthn_rp_id : null,
    webauthn_origin: typeof parsed.webauthn_origin === "string" ? parsed.webauthn_origin : null,
    username_cooldown_days: typeof parsed.username_cooldown_days === "number" ? parsed.username_cooldown_days : 7,
    qr_login_enabled: parsed.qr_login_enabled === true,
  };
}

function retentionDays(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

export function readPrivacy(payload: unknown): InstancePrivacy {
  const parsed = (typeof payload === "object" && payload !== null ? payload : {}) as Record<string, unknown>;
  const policy = parsed.policy;
  const pending = parsed.pending_upload_retention_hours;
  if (typeof policy !== "string" || typeof pending !== "number" || !Number.isFinite(pending)) {
    throw new Error("Réponse du serveur illisible");
  }
  return {
    policy,
    updated_at: retentionDays(parsed.updated_at),
    message_retention_days: retentionDays(parsed.message_retention_days),
    attachment_retention_days: retentionDays(parsed.attachment_retention_days),
    audit_log_retention_days: retentionDays(parsed.audit_log_retention_days),
    pending_upload_retention_hours: pending,
  };
}

export async function fetchInstancePrivacy(serverUrl: string): Promise<InstancePrivacy> {
  const response = await fetch(`${normalizeBaseUrl(serverUrl)}/api/v1/instance/privacy`);
  const text = await response.text();
  if (!response.ok) {
    throw toApiError(response.status, text);
  }
  let payload: unknown;
  try {
    payload = JSON.parse(text);
  } catch {
    throw new Error("Réponse du serveur illisible");
  }
  return readPrivacy(payload);
}

export async function login(
  username: string,
  password: string,
  totpCode?: string,
  deviceToken?: string,
): Promise<Session> {
  const body: Record<string, string> = { username, password };
  if (totpCode !== undefined) {
    body.totp_code = totpCode;
  }
  if (deviceToken !== undefined) {
    body.device_token = deviceToken;
  }
  const session = await request<Session>("POST", "/auth/login", body, false);
  adopt(session);
  return session;
}

export async function logout(): Promise<void> {
  try {
    await request<void>("POST", "/auth/logout");
  } finally {
    token = null;
    refreshToken = null;
  }
}

export function me(): Promise<User> {
  return request<User>("GET", "/users/me");
}

export function listGuilds(): Promise<Guild[]> {
  return request<Guild[]>("GET", "/guilds");
}

export function leaveGuild(guildId: Id): Promise<void> {
  return request<void>("DELETE", `/guilds/${idSegment(guildId)}/members/me`);
}

export function listMembers(guildId: Id): Promise<User[]> {
  return request<User[]>("GET", `/guilds/${idSegment(guildId)}/members`);
}

export async function listChannels(guildId: Id): Promise<Channel[]> {
  return (await request<Channel[]>("GET", `/guilds/${idSegment(guildId)}/channels`)).map(shaped);
}

export async function reorderChannels(guildId: Id, placements: ChannelPlacement[]): Promise<Channel[]> {
  return (await request<Channel[]>("PATCH", `/guilds/${idSegment(guildId)}/channels`, placements)).map(shaped);
}

export function joinInvite(code: string): Promise<InviteAcceptance> {
  return request<InviteAcceptance>("POST", `/invites/${encodeURIComponent(code.trim())}`);
}

export function listMessages(
  channelId: Id,
  cursor: HistoryCursor = {},
  limit = 50,
): Promise<Message[]> {
  const query = historyQuery(cursor, limit);
  return request<Message[]>("GET", `/channels/${idSegment(channelId)}/messages?${query}`);
}

export function sendMessage(
  channelId: Id,
  content: string,
  replyTo: Id | null = null,
  attachmentIds: Id[] = [],
  options: SendOptions = {},
): Promise<Message> {
  return request<Message>("POST", `/channels/${idSegment(channelId)}/messages`, {
    content,
    reply_to: replyTo,
    attachment_ids: attachmentIds.map(idSegment),
    ...sendFlags(options),
  });
}

export function editMessage(
  channelId: Id,
  messageId: Id,
  content: string,
): Promise<Message | undefined> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<Message | undefined>("PATCH", path, { content });
}

export function suppressEmbeds(channelId: Id, messageId: Id): Promise<Message | undefined> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<Message | undefined>("PATCH", path, { suppress_embeds: true });
}

export function deleteMessage(channelId: Id, messageId: Id): Promise<void> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<void>("DELETE", path);
}

export function bulkDeleteMessages(channelId: Id, messageIds: Id[]): Promise<BulkDeleteResult> {
  const path = `/channels/${idSegment(channelId)}/messages/bulk-delete`;
  return request<BulkDeleteResult>("POST", path, { messages: messageIds.map(idSegment) });
}

export function listAttachments(channelId: Id, messageId: Id): Promise<Attachment[]> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}/attachments`;
  return request<Attachment[]>("GET", path);
}

export function uploadFile(
  target: UploadTarget,
  file: File,
  onProgress: (fraction: number) => void,
  voice: VoiceNote | null = null,
  spoiler = false,
  encrypted = false,
): UploadHandle {
  const form = new FormData();
  if (spoiler) {
    form.append("spoiler", "true");
  }
  if (encrypted) {
    form.append("encrypted", "true");
  }
  if ("channelId" in target) {
    form.append("channel_id", idSegment(target.channelId));
  } else {
    form.append("dm_id", idSegment(target.dmId));
  }
  if (voice !== null) {
    form.append("duration_ms", String(Math.max(1, Math.round(voice.durationMs))));
    form.append("waveform", voice.waveform);
  }
  form.append("file", file, file.name);
  const transfer = new XMLHttpRequest();
  const done = new Promise<Attachment>((resolve, reject) => {
    transfer.open("POST", `${baseUrl}/api/v1/uploads`);
    if (token) {
      transfer.setRequestHeader("authorization", `Bearer ${token}`);
    }
    transfer.upload.onprogress = (event: ProgressEvent) => {
      if (event.lengthComputable && event.total > 0) {
        onProgress(Math.min(event.loaded / event.total, 1));
      }
    };
    transfer.onload = () => {
      if (transfer.status < 200 || transfer.status >= 300) {
        reject(toApiError(transfer.status, transfer.responseText));
        return;
      }
      try {
        resolve(JSON.parse(transfer.responseText) as Attachment);
      } catch {
        reject(new ApiError(transfer.status, null, "Réponse illisible du serveur"));
      }
    };
    transfer.onerror = () => {
      reject(new ApiError(0, null, "Envoi interrompu : serveur injoignable"));
    };
    transfer.onabort = () => {
      reject(new ApiError(UPLOAD_ABORTED, null, "Envoi annulé"));
    };
    transfer.send(form);
  });
  return { done, abort: () => transfer.abort() };
}

export function setUploadSpoiler(attachmentId: Id, spoiler: boolean): Promise<Attachment> {
  return request<Attachment>("PATCH", `/uploads/${idSegment(attachmentId)}`, { spoiler });
}

export function deleteUpload(attachmentId: Id): Promise<void> {
  return request<void>("DELETE", `/uploads/${idSegment(attachmentId)}`);
}

export function listReadStates(): Promise<ReadState[]> {
  return request<ReadState[]>("GET", "/read-states");
}

export function ackChannel(channelId: Id, messageId: Id | null = null): Promise<ReadState> {
  return request<ReadState>("POST", `/channels/${idSegment(channelId)}/ack`, {
    message_id: messageId === null ? null : idSegment(messageId),
  });
}

export function ackDm(dmId: Id, messageId: Id | null = null): Promise<ReadState> {
  return request<ReadState>("POST", `/dms/${idSegment(dmId)}/ack`, {
    message_id: messageId === null ? null : idSegment(messageId),
  });
}

export function sendTyping(channelId: Id): Promise<void> {
  return request<void>("POST", `/channels/${idSegment(channelId)}/typing`);
}

export function listGuildOverwrites(guildId: Id): Promise<ChannelOverwrite[]> {
  return request<ChannelOverwrite[]>("GET", `/guilds/${idSegment(guildId)}/overwrites`);
}

export function listOverwrites(channelId: Id): Promise<ChannelOverwrite[]> {
  return request<ChannelOverwrite[]>("GET", `/channels/${idSegment(channelId)}/overwrites`);
}

function readTurn(value: unknown): TurnServer | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const raw = value as Record<string, unknown>;
  const urls = Array.isArray(raw.urls)
    ? raw.urls.filter((url): url is string => typeof url === "string" && /^turns?:/.test(url))
    : [];
  return urls.length > 0 && typeof raw.username === "string" && typeof raw.credential === "string"
    ? { urls, username: raw.username, credential: raw.credential, expires_at: Number(raw.expires_at) || 0 }
    : null;
}

export async function joinVoice(guildId: Id | null, channelId: Id): Promise<VoiceServer> {
  const target =
    guildId === null
      ? { dm_id: idSegment(channelId) }
      : { guild_id: idSegment(guildId), channel_id: idSegment(channelId) };
  const server = await request<VoiceServer>("POST", "/voice/join", target);
  const participants: unknown[] = Array.isArray(server.participants) ? server.participants : [];
  const iceServers: unknown[] = Array.isArray(server.ice_servers) ? server.ice_servers : [];
  return {
    ...server,
    guild_id: isId(server.guild_id) ? server.guild_id : null,
    dm_id: isId(server.dm_id) ? server.dm_id : null,
    mode: server.mode === "sfu" ? "sfu" : "p2p",
    endpoint: server.endpoint ?? null,
    token: server.token ?? null,
    participants: participants.filter(isId),
    ice_servers: iceServers.filter((url): url is string => typeof url === "string"),
    turn: readTurn(server.turn),
  };
}

export function leaveVoice(): Promise<void> {
  return request<void>("POST", "/voice/leave");
}

export function probeToken(): Promise<ProbeToken> {
  return request<ProbeToken>("POST", "/voice/token", {});
}

export async function soundAudio(guildId: Id, soundId: Id): Promise<ArrayBuffer> {
  const headers: Record<string, string> = {};
  if (token) {
    headers["authorization"] = `Bearer ${token}`;
  }
  let response: Response;
  try {
    response = await fetch(`${baseUrl}/api/v1/guilds/${idSegment(guildId)}/sounds/${idSegment(soundId)}/audio`, {
      method: "GET",
      headers,
    });
  } catch (failure) {
    throw new UnreachableError(failure);
  }
  if (!response.ok) {
    throw toApiError(response.status, await response.text());
  }
  return response.arrayBuffer();
}

export function playSoundboard(play: SoundboardPlay): Promise<SoundboardEvent> {
  const body = "sound_id" in play ? { sound_id: idSegment(play.sound_id) } : { builtin: play.builtin };
  return request<SoundboardEvent>("POST", "/voice/soundboard", body);
}

export function ringDmCall(dmId: Id): Promise<unknown> {
  return request<unknown>("POST", `/dms/${idSegment(dmId)}/call/ring`, {});
}

export function declineDmCall(dmId: Id): Promise<unknown> {
  return request<unknown>("POST", `/dms/${idSegment(dmId)}/call/decline`, {});
}

export async function negotiateSfu(body: SfuNegotiation): Promise<SfuAnswer> {
  const subscriptions = body.subscriptions.map((subscription) => {
    if (subscription.source === undefined) {
      return { mid: subscription.mid, user_id: idSegment(subscription.user_id) };
    }
    if (subscription.track === "audio") {
      return {
        mid: subscription.mid,
        user_id: idSegment(subscription.user_id),
        source: subscription.source,
        track: "audio",
      };
    }
    return {
      mid: subscription.mid,
      user_id: idSegment(subscription.user_id),
      source: subscription.source,
      quality: subscription.quality ?? "auto",
    };
  });
  const payload: Record<string, unknown> = {
    token: body.token ?? null,
    session: body.session ?? null,
    sdp: body.sdp ?? null,
    subscriptions,
  };
  if (body.sdp && body.publications !== undefined) {
    payload.publications = body.publications.map((publication) => {
      const listed: Record<string, string> = { mid: publication.mid, source: publication.source };
      if (publication.track === "audio") {
        listed.track = "audio";
      }
      if (publication.profile !== undefined && publication.profile !== "auto") {
        listed.profile = publication.profile;
      }
      return listed;
    });
  }
  const answer = await request<SfuAnswer>("POST", "/voice/sfu", payload);
  if (typeof answer.session !== "string") {
    throw new Error("Réponse du relais vocal illisible");
  }
  return { session: answer.session, sdp: typeof answer.sdp === "string" ? answer.sdp : null };
}

export function setVoiceStream(patch: VoiceStreamPatch): Promise<unknown> {
  return request<unknown>("PATCH", "/voice/state", patch);
}

export function moderateVoice(guildId: Id, userId: Id, patch: VoiceModeration): Promise<unknown> {
  const body: Record<string, unknown> = { ...patch };
  if (patch.channel_id !== undefined) {
    body.channel_id = idSegment(patch.channel_id);
  }
  return request<unknown>("PATCH", `${memberPath(guildId, userId)}/voice`, body);
}

export type StatusUpdate = { status?: PresenceValue; custom_status?: CustomStatus | null };

export function getUser(userId: Id): Promise<User> {
  return request<User>("GET", `/users/${idSegment(userId)}`);
}

export function listRelationships(): Promise<Relationship[]> {
  return request<Relationship[]>("GET", "/friends");
}

export function listDms(): Promise<DmChannel[]> {
  return request<DmChannel[]>("GET", "/dms");
}

export function getDm(dmId: Id): Promise<unknown> {
  return request<unknown>("GET", `/dms/${idSegment(dmId)}`);
}

export function openDm(recipientIds: Id[], name: string | null = null): Promise<DmChannel> {
  return request<DmChannel>("POST", "/dms", {
    recipient_ids: recipientIds.map(idSegment),
    name,
  });
}

export function listDmMessages(
  dmId: Id,
  cursor: HistoryCursor = {},
  limit = 50,
): Promise<DmMessage[]> {
  const query = historyQuery(cursor, limit);
  return request<DmMessage[]>("GET", `/dms/${idSegment(dmId)}/messages?${query}`);
}

export function sendPoll(target: PollTarget, poll: PollDraft): Promise<Message | DmMessage> {
  const path =
    target.kind === "channel"
      ? `/channels/${idSegment(target.channelId)}/messages`
      : `/dms/${idSegment(target.dmId)}/messages`;
  return request<Message | DmMessage>("POST", path, { content: "", poll });
}

export function sendDmMessage(
  dmId: Id,
  content: string,
  replyTo: Id | null = null,
  attachmentIds: Id[] = [],
  options: SendOptions = {},
): Promise<DmMessage> {
  return request<DmMessage>("POST", `/dms/${idSegment(dmId)}/messages`, {
    content,
    reply_to: replyTo,
    attachment_ids: attachmentIds.map(idSegment),
    ...sendFlags(options),
  });
}

export function suppressDmEmbeds(dmId: Id, messageId: Id): Promise<DmMessage | undefined> {
  const path = `/dms/${idSegment(dmId)}/messages/${idSegment(messageId)}`;
  return request<DmMessage | undefined>("PATCH", path, { suppress_embeds: true });
}

export function listDmPins(dmId: Id): Promise<DmMessage[]> {
  return request<DmMessage[]>("GET", `/dms/${idSegment(dmId)}/pins`);
}

function reactionPath(channelId: Id, messageId: Id, emoji: string): string {
  const message = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return `${message}/reactions/${encodeURIComponent(emoji)}`;
}

export function listReactionUsers(
  channelId: Id,
  messageId: Id,
  emoji: string,
): Promise<ReactionUsers> {
  return request<ReactionUsers>("GET", reactionPath(channelId, messageId, emoji));
}

export function addReaction(channelId: Id, messageId: Id, emoji: string): Promise<ReactionSummary[]> {
  return request<ReactionSummary[]>("PUT", reactionPath(channelId, messageId, emoji));
}

export function removeReaction(
  channelId: Id,
  messageId: Id,
  emoji: string,
): Promise<ReactionSummary[]> {
  return request<ReactionSummary[]>("DELETE", reactionPath(channelId, messageId, emoji));
}

export function listPins(channelId: Id): Promise<Message[]> {
  return request<Message[]>("GET", `/channels/${idSegment(channelId)}/pins`);
}

export function setPinned(channelId: Id, messageId: Id, pinned: boolean): Promise<void> {
  const path = `/channels/${idSegment(channelId)}/pins/${idSegment(messageId)}`;
  return request<void>(pinned ? "PUT" : "DELETE", path);
}

export function listRoles(guildId: Id): Promise<Role[]> {
  return request<Role[]>("GET", `/guilds/${idSegment(guildId)}/roles`);
}

export function listMemberRoles(guildId: Id): Promise<MemberRoles[]> {
  return request<MemberRoles[]>("GET", `/guilds/${idSegment(guildId)}/member-roles`);
}

export function setMemberRole(
  guildId: Id,
  userId: Id,
  roleId: Id,
  assigned: boolean,
): Promise<void> {
  const member = `/guilds/${idSegment(guildId)}/members/${idSegment(userId)}`;
  return request<void>(assigned ? "PUT" : "DELETE", `${member}/roles/${idSegment(roleId)}`);
}

export function channelPermissions(channelId: Id): Promise<ChannelPermissions> {
  return request<ChannelPermissions>("GET", `/channels/${idSegment(channelId)}/permissions`);
}

export function searchMessages(
  guildId: Id,
  options: {
    query: string;
    channelId?: Id | null;
    sort?: SearchSort;
    limit?: number;
    offset?: number;
    filters?: SearchFilters;
  },
): Promise<SearchResults> {
  const query = new URLSearchParams({
    ...options.filters,
    q: options.query,
    sort: options.sort ?? "relevance",
    limit: String(options.limit ?? 25),
    offset: String(options.offset ?? 0),
  });
  if (options.channelId) {
    query.set("channel_id", idSegment(options.channelId));
  }
  return request<SearchResults>("GET", `/guilds/${idSegment(guildId)}/search?${query}`);
}

export function memberPath(guildId: Id, userId: Id): string {
  return `/guilds/${idSegment(guildId)}/members/${idSegment(userId)}`;
}

export function listTimeouts(guildId: Id): Promise<MemberTimeout[]> {
  return request<MemberTimeout[]>("GET", `/guilds/${idSegment(guildId)}/timeouts`);
}

export function getAccount(): Promise<Account> {
  return request<Account>("GET", "/users/@me/account");
}

export function changePassword(
  currentPassword: string,
  newPassword: string,
): Promise<RevokedSessions> {
  return request<RevokedSessions>("POST", "/auth/password", {
    current_password: currentPassword,
    new_password: newPassword,
  });
}

export function revokeSession(sessionId: Id): Promise<RevokedSessions> {
  return request<RevokedSessions>("DELETE", `/auth/sessions/${idSegment(sessionId)}`);
}

export function revokeOtherSessions(): Promise<RevokedSessions> {
  return request<RevokedSessions>("DELETE", "/auth/sessions");
}

export function setupTotp(password: string): Promise<TotpSetup> {
  return request<TotpSetup>("POST", "/auth/totp/setup", { password });
}

export function enableTotp(code: string): Promise<TotpEnabled> {
  return request<TotpEnabled>("POST", "/auth/totp/enable", { code });
}

export function disableTotp(password: string, code: string): Promise<TotpStatus> {
  return request<TotpStatus>("POST", "/auth/totp/disable", { password, code });
}

export function regenerateBackupCodes(password: string, code: string): Promise<TotpBackupCodes> {
  return request<TotpBackupCodes>("POST", "/auth/totp/backup-codes", { password, code });
}

export type GuildArtwork = "icon" | "banner";

export function emojiUrl(emojiId: Id, animated: boolean): string {
  return `${baseUrl}/api/v1/emojis/${idSegment(emojiId)}.${animated ? "gif" : "png"}`;
}

export function listMemberProfiles(guildId: Id): Promise<GuildMemberProfile[]> {
  return request<GuildMemberProfile[]>("GET", `/guilds/${idSegment(guildId)}/member-profiles`);
}

export function createAdminInvite(
  options: { maxUses?: number; ttlSecs?: number } = {},
): Promise<InstanceInvite> {
  const body: Record<string, number> = {};
  if (options.maxUses !== undefined) {
    body.max_uses = options.maxUses;
  }
  if (options.ttlSecs !== undefined) {
    body.ttl_secs = options.ttlSecs;
  }
  return request<InstanceInvite>("POST", "/admin/invites", body);
}

export function revokeAdminInvite(code: string): Promise<void> {
  return request<void>("DELETE", `/admin/invites/${encodeURIComponent(code)}`);
}

export function updateAdminUser(userId: Id, patch: AdminUserPatch): Promise<AdminUser> {
  return request<AdminUser>("PATCH", `/admin/users/${idSegment(userId)}`, patch);
}

export function revokeAdminUserSessions(userId: Id): Promise<RevokedSessions> {
  return request<RevokedSessions>("POST", `/admin/users/${idSegment(userId)}/revoke-sessions`);
}

export function resetAdminUserPassword(userId: Id, newPassword: string): Promise<RevokedSessions> {
  return request<RevokedSessions>("POST", `/admin/users/${idSegment(userId)}/password`, {
    new_password: newPassword,
  });
}

export function deleteAdminGuild(guildId: Id): Promise<void> {
  return request<void>("DELETE", `/admin/guilds/${idSegment(guildId)}`);
}

export function purgeInstance(): Promise<PurgeReport> {
  return request<PurgeReport>("POST", "/admin/purge");
}

export function backupInstance(): Promise<BackupReport> {
  return request<BackupReport>("POST", "/admin/backup");
}

export function getUserSettings(): Promise<UserSettings> {
  return request<UserSettings>("GET", "/users/@me/settings");
}

export function updateUserSettings(patch: UserSettingsPatch): Promise<UserSettings> {
  return request<UserSettings>("PATCH", "/users/@me/settings", patch);
}

export function relayUrl(): string {
  return socketAddress(baseUrl, "/api/v1/voice/relay");
}
