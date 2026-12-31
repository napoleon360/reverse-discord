import { arriving } from "./linkAge";
import { DESKTOP } from "./platform";
import { normalizeServerAddress, sameServer, serverAddressIssue, socketAddress } from "./serverAddress";
import type { AppMessage } from "./appTypes";
import type { CustomStatus } from "./richPresence";
import type { CosmeticTheme, Cosmetics } from "./cosmeticIds";
import type { StreamerSync } from "./streamerSync";
import { sessionVault, vaultIssue } from "./vaultGate";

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
  call_encrypted?: boolean;
};

export type SealedKeyEntry = { device_id: string; header: string; key: string };

export type SealedPayload = {
  ciphertext: string;
  nonce: string;
  sender_key_id: string;
  v?: 3;
  sender_device_id?: string;
  keys?: SealedKeyEntry[];
};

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

export type DmPrivacy = "everyone" | "requests" | "guild_members" | "friends_only";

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
  sensitive?: boolean;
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
  group_event?: "leave";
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
  author_bot?: boolean;
  content: string;
  attachment_count: number;
  spoiler?: boolean;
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

export type ReactionCountDetails = { normal: number; burst: number };

export type ReactionSummary = {
  emoji: string;
  count: number;
  me: boolean;
  me_burst?: boolean;
  count_details?: ReactionCountDetails;
};

export type ReactionUsers = { emoji: string; count: number; users: User[]; burst?: boolean };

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

export type UploadHandle = { done: Promise<Attachment>; abort: () => void; transfer?: Promise<number> };

export type Role = {
  id: Id;
  guild_id: Id;
  name: string;
  permissions: number;
  position: number;
  color: number;
  color_secondary?: number;
  style?: RoleStyle;
  hoist: boolean;
  mentionable?: boolean;
};

export type RoleStyle = "solid" | "gradient" | "holographic";

export type RoleSpec = {
  name?: string;
  color?: number;
  color_secondary?: number | null;
  style?: RoleStyle;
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
  summaries_enabled?: boolean;
  summaries_adult_rooms?: boolean;
};

export type GuildPatch = { name?: string; icon_url?: string | null };

export type ChannelKind = "text" | "voice" | "category" | "forum" | "stage" | "media";

export type GuildFolder = { id: number | null; name?: string; color?: number; guild_ids: Id[] };

export type AutomodTrigger = "keyword" | "link" | "invite" | "mention_spam" | "spam" | "raid" | "ai_policy";

export type AutomodAlert = {
  rule_id: Id;
  rule_name: string;
  trigger_type: AutomodTrigger;
  channel_id: Id;
  matched?: string;
  blocked: boolean;
  timeout_secs?: number;
  deleted?: boolean;
  confidence?: number;
  reason?: string;
  message_id?: Id;
  false_positive?: boolean;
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
  default_spoiler?: boolean;
  nsfw?: boolean;
  summaries_disabled?: boolean;
  voice_encrypted?: boolean;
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
  public_web?: boolean;
  is_announcement?: boolean;
  default_spoiler?: boolean;
  nsfw?: boolean;
  summaries_disabled?: boolean;
  voice_encrypted?: boolean;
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
  spoiler?: boolean;
};

export type SendOptions = { silent?: boolean; ttlSecs?: number | null; ping?: boolean; publicWeb?: boolean };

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
  if (options.publicWeb === true) {
    flags.public_web = true;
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
  applications?: boolean;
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
  encrypted: boolean;
};

export type VideoSource = "screen" | "camera";

export type StreamQuality =
  | "auto"
  | "high"
  | "medium"
  | "data_saver"
  | "720p30"
  | "1080p30"
  | "720p60"
  | "1080p60"
  | "1440p30"
  | "1440p60"
  | "2160p30"
  | "2160p60";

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

export type VideoCodecName = "av1" | "vp9" | "h265" | "h264" | "vp8";

export type CodecUpdate = { channel_id: Id; source: VideoSource; codec: VideoCodecName };

export type SfuLimits = { layer_kbps: number | null; egress_kbps: number | null };

export type SfuAnswer = { session: string; sdp: string | null; codecs: CodecUpdate[]; limits: SfuLimits };

export type SfuNegotiation = {
  token?: string | null;
  session?: string | null;
  sdp?: string | null;
  subscriptions: SfuSubscription[];
  publications?: SfuPublication[];
  codecs?: { send: VideoCodecName[]; receive: VideoCodecName[] };
};

export type VoiceStreamPatch = {
  self_stream?: boolean;
  self_video?: boolean;
  whisper_targets?: Id[];
  priority_speaking?: boolean;
  allow_voice_replay?: boolean;
  allow_stream_clips?: boolean;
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
  | "automod_delete_message"
  | "automod_alert_review"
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
  | "message_sensitive_update"
  | "member_nick_update"
  | "automod_raid_lockdown"
  | "automod_raid_lift"
  | "onboarding_update"
  | "admission_update"
  | "application_approve"
  | "application_reject"
  | "vanity_update"
  | "guide_update"
  | "boost_update"
  | "public_web_update"
  | "insights_update";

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
  message_spoiler?: boolean;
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
  message_requests_offer?: boolean;
  friend_request_privacy?: FriendRequestPrivacy;
  dnd_allow_close_friends?: boolean;
  receive_system_announcements?: boolean;
  onboarding_completed?: boolean;
  data_saver_mode?: boolean;
  friend_online_alerts?: boolean;
  missed_digest?: boolean;
  streamer_mode?: StreamerSync | null;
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

export class AccountChanged extends UnreachableError {
  constructor() {
    super(new Error("Vous avez changé de compte : cette demande n'a pas abouti"));
    this.name = "AccountChanged";
  }
}

export class PlaintextRefused extends Error {}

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
export const SESSION_CLOSED = 40067;
export const HTTPS_REQUIRED_CODE = 40030;
const SERVER_SETUP: Readonly<Record<number, string>> = {
  [HTTPS_REQUIRED_CODE]: "Ce serveur n'accepte plus que son adresse https:// (votre session est gardée)",
  40066: "La configuration de ce serveur refuse cette application (votre session est gardée, son administrateur peut le corriger)",
};
export const ATTACHMENTS_PER_MESSAGE = 10;
export const UPLOAD_ABORTED = 499;
export const SEALED_FILE_NAME = "encrypted.bin";
const LIVE_PLACES = /^\/voice\/join$|^\/dms\/\d+\/(whiteboard|activities)$/;
const POSTED = /^POST .+\/messages$/;
const MARKS = /^(reply_to|(?!sticker)\w+_ids?)$/;
export const BULK_DELETE_MIN = 2;
export const BULK_DELETE_MAX = 100;
const DECIMAL_ID = /^\d{1,20}$/;

export let baseUrl = DEFAULT_BASE_URL;
export let token: string | null = null;
let refreshToken: string | null = null;
let accountId: string | null = null;
let refreshing: Promise<RenewalOutcome> | null = null;
let signedOut = false;
let seat = 0;
export type Renewal = { token: string; refresh_token?: string | null; expires_at?: number | null };
type Hooks = {
  refreshed?: (renewal: Renewal) => void;
  stored?: () => { token: string | null; refresh: string | null; expires: number | null; account: string | null };
  sudo?: () => Promise<boolean>;
  secret?: (dmId: Id) => boolean | undefined;
};
export let hooks: Hooks = {};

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
    signedOut &&= token === null;
    seat += token === null ? 1 : 0;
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
  signedOut = false;
  hold(session);
}

function hold(session: Renewal): void {
  token = session.token;
  refreshToken = SERVED_ORIGIN === null ? (session.refresh_token ?? null) : null;
}

function renewed(session: Renewal): RenewalOutcome {
  hold(session);
  if (!signedOut) {
    hooks.refreshed?.(session);
  }
  return "renewed";
}

export type RenewalOutcome = "renewed" | "refused" | "unavailable";

let setupIssue: Error | null = null;

export function setupReason(failure: unknown): string | null {
  return failure instanceof ApiError && failure.status === 403 && failure.code !== null ? (SERVER_SETUP[failure.code] ?? null) : null;
}

export function renewalIssue(): Error | null {
  return setupIssue ?? vaultIssue();
}

export function sameAccount(): () => void {
  const asked = seat;
  return () => {
    if (asked !== seat) {
      throw new AccountChanged();
    }
  };
}

async function rotate(before: string | null): Promise<RenewalOutcome> {
  const asked = era;
  const place = seat;
  const kept = hooks.stored?.();
  const ours = !kept?.account || accountId === null || kept.account === accountId;
  if (ours && kept?.token && kept.token !== before) {
    return renewed({ token: kept.token, refresh_token: kept.refresh, expires_at: kept.expires });
  }
  try {
    const vault = sessionVault();
    const [server, account, latest] = [baseUrl, accountId, refreshToken];
    const session =
      vault === null
        ? await present(latest, account)
        : await (await vault).renew(server, account, latest, (copy) => present(copy, account));
    if (typeof session === "string") {
      return session;
    }
    return asked === era && (place === seat || signedOut) ? renewed(session) : "unavailable";
  } catch {
    return "unavailable";
  }
}

export function closesSession({ status, code }: ApiError): boolean {
  if (DESKTOP) {
    return code === SESSION_CLOSED || (status === 401 && code !== null);
  }
  return status === 401 || status === 403;
}

async function present(copy: string | null, account: string | null): Promise<Session | "refused" | "unavailable"> {
  const response = await fetch(`${baseUrl}/api/v1/auth/refresh`, {
    method: "POST",
    headers: { "content-type": "application/json" },
    body: JSON.stringify({
      ...(copy === null ? {} : { refresh_token: copy }),
      ...(account === null ? {} : { user_id: account }),
    }),
  });
  setupIssue = null;
  if (!response.ok) {
    const failure = toApiError(response.status, await response.text());
    if (closesSession(failure)) {
      return "refused";
    }
    const reason = setupReason(failure);
    setupIssue = reason === null ? null : new Error(reason);
    return "unavailable";
  }
  return (await response.json()) as Session;
}

export async function inTurn<T>(task: () => Promise<T>): Promise<T> {
  return typeof navigator !== "undefined" && navigator.locks ? await navigator.locks.request("rcord-refresh", task) : task();
}

export function refreshSession(): Promise<RenewalOutcome> {
  const before = token;
  if (signedOut) {
    return Promise.resolve("refused");
  }
  const flight =
    refreshing ??
    inTurn(() => rotate(before)).finally(() => {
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
  const side = (["around", "before", "after"] as const).find((name) => cursor[name] !== undefined);
  if (side !== undefined) {
    query.set(side, idSegment(cursor[side] ?? ""));
  }
  return query;
}

export function toApiError(status: number, text: string): ApiError {
  let parsed: { code?: unknown; message?: unknown; retry_after?: unknown } | null;
  try {
    parsed = JSON.parse(text);
  } catch {
    parsed = null;
  }
  if (typeof parsed?.message === "string") {
    const code = typeof parsed.code === "number" ? parsed.code : null;
    const wait = typeof parsed.retry_after === "number" ? parsed.retry_after : null;
    return new ApiError(status, code, parsed.message, wait);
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
  const check = authenticated ? sameAccount() : () => undefined;
  try {
    const answer = await send<T>(method, path, body, authenticated);
    if (!POSTED.test(`${method} ${path}`)) {
      check();
    }
    return answer;
  } catch (failure) {
    check();
    const code = failure instanceof ApiError && authenticated && !retried ? failure.code : null;
    if (code === 40001 && token !== null) {
      const outcome = await refreshSession();
      check();
      if (outcome === "unavailable") {
        throw new UnreachableError(renewalIssue());
      }
      if (outcome === "refused") {
        throw failure;
      }
      return request<T>(method, path, body, authenticated, true);
    }
    if (code === SUDO_CODE && (await hooks.sudo?.())) {
      check();
      return request<T>(method, path, body, authenticated, true);
    }
    throw failure;
  }
}

async function askPlace(dmId: Id): Promise<void> {
  let secret = hooks.secret?.(dmId);
  if (secret === undefined) {
    const found = await request<Partial<DmChannel> | undefined>("GET", `/dms/${dmId}`).catch((failure: unknown) => {
      if (failure instanceof ApiError && failure.status === 404) {
        return undefined;
      }
      throw failure;
    });
    secret = hooks.secret?.(dmId) ?? (found?.id === dmId ? found.is_encrypted === true : undefined);
  }
  if (secret !== false) {
    throw new PlaintextRefused(
      secret
        ? "Conversation secrète : ce contenu serait parti en clair, rien n'a été envoyé."
        : "Cette conversation n'a pas pu être vérifiée : rien n'a été envoyé.",
    );
  }
}

export function plainPlace(dmId: Id): Promise<void> | null {
  return hooks.secret?.(dmId) === false ? null : askPlace(idSegment(dmId));
}

function readable(body: Record<string, unknown>): boolean {
  return Object.entries(body).some(
    ([key, value]) =>
      Boolean(value) &&
      value !== true &&
      typeof value !== "number" &&
      key !== "encrypted" &&
      !MARKS.test(key) &&
      !(body.encrypted && (key === "sha256" || value === SEALED_FILE_NAME)),
  );
}

function plainRoute(method: string, path: string, body: unknown): Promise<void> | null {
  if (method === "GET" || method === "DELETE") {
    return null;
  }
  const fields = (body ?? {}) as Record<string, unknown>;
  const places = [/^\/dms\/(\d+)\//.exec(path)?.[1], fields.dm_id].filter((id): id is Id => typeof id === "string");
  if (places.length === 0 || !(LIVE_PLACES.test(path) || readable(fields))) {
    return null;
  }
  const checks = places.map(plainPlace).filter((check) => check !== null);
  return checks.length === 0 ? null : Promise.all(checks).then(() => undefined);
}

async function send<T>(method: string, path: string, body: unknown, authenticated: boolean): Promise<T> {
  const check = plainRoute(method, path, body);
  if (check !== null) {
    const same = sameAccount();
    await check;
    same();
  }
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
    const failure = toApiError(response.status, text);
    throw DESKTOP && failure.status === 401 && failure.code === null ? new UnreachableError(null) : failure;
  }
  const contentType = response.headers.get("content-type") ?? "";
  if (contentType.includes("text/csv")) {
    return text as T;
  }
  if (!contentType.includes("application/json")) {
    return undefined as unknown as T;
  }
  return JSON.parse(text) as T;
}

export async function register(
  username: string,
  password: string,
  inviteCode: string | null = null,
  sheltered = false,
): Promise<Session> {
  const body: Record<string, string | boolean> = { username, password };
  if (sheltered) {
    body.protected = true;
  }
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

async function closeSession(): Promise<"closed" | "expired" | "unavailable"> {
  try {
    await send<void>("POST", "/auth/logout", undefined, true);
    return "closed";
  } catch (failure) {
    return failure instanceof ApiError && failure.status === 401 ? "expired" : "unavailable";
  }
}

export const FAREWELL_MS = 5_000;
export const TIDYING_MS = 2_000;

export function inTime<T, L>(work: Promise<T>, late: L, limit = FAREWELL_MS): Promise<T | L> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => resolve(late), limit);
    work.then(resolve, reject).finally(() => clearTimeout(timer));
  });
}

let era = 0;

export async function logout(before?: Promise<unknown>): Promise<boolean> {
  const asked = era;
  const tidied = before && inTime(before, undefined, TIDYING_MS);
  const ending = await inTime(tidied?.then(() => (asked === era ? endSession() : "unavailable")) ?? endSession(), "unavailable");
  era += 1;
  signedOut = true;
  token = null;
  refreshToken = null;
  return ending !== "unavailable";
}

async function endSession(): Promise<"closed" | "expired" | "unavailable"> {
  const asked = era;
  signedOut = true;
  await refreshing;
  if (asked !== era) {
    return "unavailable";
  }
  const kept = { token: token ?? "", refresh_token: refreshToken };
  const ending = await closeSession();
  if (ending !== "expired" || asked !== era) {
    return ending;
  }
  hold(kept);
  const outcome = await inTurn(async () => (asked === era ? rotate(kept.token) : "unavailable"));
  return outcome === "renewed" ? await closeSession() : outcome === "refused" ? "closed" : outcome;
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
  return arriving(request<Message[]>("GET", `/channels/${idSegment(channelId)}/messages?${query}`));
}

function post<T extends object>(place: string, content: string, replyTo: Id | null, attachmentIds: Id[], options: SendOptions): Promise<T> {
  return arriving(
    request<T>("POST", `${place}/messages`, {
      content,
      reply_to: replyTo,
      attachment_ids: attachmentIds.map(idSegment),
      ...sendFlags(options),
    }),
  );
}

export function sendMessage(
  channelId: Id,
  content: string,
  replyTo: Id | null = null,
  attachmentIds: Id[] = [],
  options: SendOptions = {},
): Promise<Message> {
  return post(`/channels/${idSegment(channelId)}`, content, replyTo, attachmentIds, options);
}

export function uploadFile(
  target: UploadTarget,
  file: File,
  onProgress: (fraction: number) => void,
  voice: VoiceNote | null = null,
  spoiler = false,
  encrypted = false,
  held = false,
): UploadHandle {
  if (file.size > UPLOAD_MAX_BYTES && voice === null && !encrypted) {
    const engine = import("./transfers");
    const started = engine.then((loaded) => loaded.startTransfer({ target, file, spoiler, onProgress, held }));
    return {
      done: started.then((run) => run.done).then((outcome) => outcome.attachment),
      abort: () => void Promise.all([engine, started]).then(([loaded, run]) => loaded.cancelTransfer(run.key)),
      transfer: started.then((run) => run.key),
    };
  }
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
  form.append("file", file, encrypted ? SEALED_FILE_NAME : file.name);
  const transfer = new XMLHttpRequest();
  let stopped = false;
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
    const abandoned = (): void => reject(new ApiError(UPLOAD_ABORTED, null, "Envoi annulé"));
    transfer.onabort = abandoned;
    const check = encrypted || "channelId" in target ? null : plainPlace(target.dmId);
    if (check === null) {
      transfer.send(form);
      return;
    }
    check.then(() => (stopped ? abandoned() : transfer.send(form))).catch(reject);
  });
  return {
    done,
    abort: () => {
      stopped = true;
      transfer.abort();
    },
  };
}

export function setUploadMarks(attachmentId: Id, marks: { spoiler?: boolean; sensitive?: boolean }): Promise<Attachment> {
  return request<Attachment>("PATCH", `/uploads/${idSegment(attachmentId)}`, marks);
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

export async function joinVoice(guildId: Id | null, channelId: Id, returning = false, encrypts = false): Promise<VoiceServer> {
  const place =
    guildId === null
      ? { dm_id: idSegment(channelId) }
      : { guild_id: idSegment(guildId), channel_id: idSegment(channelId) };
  const target = encrypts ? { ...place, encrypts_media: true } : place;
  const server = await request<VoiceServer>("POST", "/voice/join", returning ? { ...target, returning } : target);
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
    encrypted: server.encrypted === true,
  };
}

export function leaveVoice(): Promise<void> {
  return request<void>("POST", "/voice/leave");
}

export function probeToken(): Promise<ProbeToken> {
  return request<ProbeToken>("POST", "/voice/token", {});
}

export function setVoiceStream(patch: VoiceStreamPatch): Promise<unknown> {
  return request<unknown>("PATCH", "/voice/state", patch);
}

export function askVoiceAgreements(nonce: string): Promise<unknown> {
  return request<unknown>("POST", "/voice/agreements", { nonce });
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

export type MessageRequest = {
  dm_id: Id;
  sender: User;
  is_encrypted: boolean;
  message_count: number;
  last_message_id: Id;
  excerpt: string;
};

export function changeIgnore(userId: Id, on: boolean): Promise<unknown> {
  return request<unknown>(on ? "PUT" : "DELETE", `/users/@me/ignores/${idSegment(userId)}`);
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
  return arriving(request<DmMessage[]>("GET", `/dms/${idSegment(dmId)}/messages?${query}`));
}

export function sendPoll(target: PollTarget, poll: PollDraft, options: SendOptions = {}): Promise<Message | DmMessage> {
  const path =
    target.kind === "channel"
      ? `/channels/${idSegment(target.channelId)}/messages`
      : `/dms/${idSegment(target.dmId)}/messages`;
  return request<Message | DmMessage>("POST", path, { content: "", poll, ...sendFlags(options) });
}

export function sendDmMessage(
  dmId: Id,
  content: string,
  replyTo: Id | null = null,
  attachmentIds: Id[] = [],
  options: SendOptions = {},
): Promise<DmMessage> {
  return post(`/dms/${idSegment(dmId)}`, content, replyTo, attachmentIds, options);
}

export function listDmPins(dmId: Id): Promise<DmMessage[]> {
  return arriving(request<DmMessage[]>("GET", `/dms/${idSegment(dmId)}/pins`));
}

export function reactionPath(channelId: Id, messageId: Id, emoji: string, burst = false): string {
  const message = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return `${message}/reactions/${encodeURIComponent(emoji)}${burst ? "?burst=true" : ""}`;
}

export function addReaction(channelId: Id, messageId: Id, emoji: string, burst = false): Promise<ReactionSummary[]> {
  return request<ReactionSummary[]>("PUT", reactionPath(channelId, messageId, emoji, burst));
}

export function removeReaction(
  channelId: Id,
  messageId: Id,
  emoji: string,
  burst = false,
): Promise<ReactionSummary[]> {
  return request<ReactionSummary[]>("DELETE", reactionPath(channelId, messageId, emoji, burst));
}

export function listPins(channelId: Id): Promise<Message[]> {
  return arriving(request<Message[]>("GET", `/channels/${idSegment(channelId)}/pins`));
}

export function listRoles(guildId: Id): Promise<Role[]> {
  return request<Role[]>("GET", `/guilds/${idSegment(guildId)}/roles`);
}

export function listMemberRoles(guildId: Id): Promise<MemberRoles[]> {
  return request<MemberRoles[]>("GET", `/guilds/${idSegment(guildId)}/member-roles`);
}

export function channelPermissions(channelId: Id): Promise<ChannelPermissions> {
  return request<ChannelPermissions>("GET", `/channels/${idSegment(channelId)}/permissions`);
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

export type GuildArtwork = "icon" | "banner";

export function emojiUrl(emojiId: Id, animated: boolean): string {
  return `${baseUrl}/api/v1/emojis/${idSegment(emojiId)}.${animated ? "gif" : "png"}`;
}

export function listMemberProfiles(guildId: Id): Promise<GuildMemberProfile[]> {
  return request<GuildMemberProfile[]>("GET", `/guilds/${idSegment(guildId)}/member-profiles`);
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
