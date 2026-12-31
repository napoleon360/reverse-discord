import type { IntegrationType, InteractionContext } from "./constants.ts";

export type Snowflake = string;

export interface ProfileTheme {
  primary: number;
  accent: number;
}

export type NameFont = "default" | "mono" | "serif" | "condensed" | "rounded";

export interface DisplayNameStyle {
  font: NameFont;
  color?: number;
  gradient?: number;
}

export interface CustomDecoration {
  id: Snowflake;
  url: string;
  still_url: string;
  animated: boolean;
}

export interface ActiveTag {
  guild_id: Snowflake;
  text: string;
  badge: string;
  color: number;
}

export interface UserCosmetics {
  theme?: ProfileTheme;
  avatar_decoration?: string;
  profile_effect?: string;
  nameplate?: string;
  profile_frame?: string;
  display_name_style?: DisplayNameStyle;
  custom_decoration?: CustomDecoration;
  tag?: ActiveTag;
}

export interface User {
  id: Snowflake;
  username: string;
  display_name?: string | null;
  avatar_url?: string | null;
  banner_url?: string | null;
  bio?: string | null;
  custom_status?: string | null;
  bot?: boolean;
  system?: boolean;
  cosmetics?: UserCosmetics;
}

export interface Guild {
  id: Snowflake;
  name: string;
  owner_id: Snowflake;
  icon_url?: string | null;
  banner_url?: string | null;
  summaries_enabled?: boolean;
}

export type ChannelKind = "text" | "voice" | "category" | "forum" | "stage" | "media";

export interface Channel {
  id: Snowflake;
  guild_id: Snowflake;
  name: string;
  kind: ChannelKind;
  parent_id: Snowflake | null;
  position: number;
  topic?: string;
  slowmode_secs?: number;
  user_limit?: number;
  voice_status?: string;
  is_temp_voice_generator?: boolean;
  temp_voice_owner_id?: Snowflake;
  is_announcement?: boolean;
  summaries_disabled?: boolean;
  voice_encrypted?: boolean;
  nsfw?: boolean;
  adult_until?: Snowflake;
  public_web?: boolean;
  permission_overwrites?: PermissionOverwrite[];
}

export interface PermissionOverwrite {
  id: Snowflake;
  type: 0 | 1;
  allow: number;
  deny: number;
}

export interface ChannelPermissionOverwrite {
  id: Snowflake;
  type: "role" | "member";
  allow: number;
  deny: number;
}

export type RoleStyle = "solid" | "gradient" | "holographic";

export interface Role {
  id: Snowflake;
  guild_id: Snowflake;
  name: string;
  permissions: number;
  position: number;
  color?: number;
  color_secondary?: number;
  style?: RoleStyle;
  hoist?: boolean;
  mentionable?: boolean;
}

export interface EmbedField {
  name: string;
  value: string;
  inline?: boolean;
}

export interface EmbedFooter {
  text: string;
  icon_url?: string;
}

export interface EmbedAuthor {
  name: string;
  url?: string;
  icon_url?: string;
}

export interface EmbedMedia {
  url: string;
}

export interface RichEmbed {
  title?: string;
  description?: string;
  url?: string;
  color?: number;
  fields?: EmbedField[];
  footer?: EmbedFooter;
  thumbnail?: EmbedMedia;
  image?: EmbedMedia;
  author?: EmbedAuthor;
  timestamp?: number;
}

export type ButtonStyle = "primary" | "secondary" | "success" | "danger" | "link";

export interface ButtonComponent {
  type: "button";
  style: ButtonStyle;
  label?: string;
  emoji?: string;
  custom_id?: string;
  url?: string;
  disabled?: boolean;
}

export interface SelectOption {
  label: string;
  value: string;
  description?: string;
  emoji?: string;
  default?: boolean;
}

export interface SelectMenuComponent {
  type: "select";
  custom_id: string;
  placeholder?: string;
  options: SelectOption[];
  min_values?: number;
  max_values?: number;
  disabled?: boolean;
}

export type EntitySelectType = "user_select" | "role_select" | "mentionable_select" | "channel_select";

export interface EntitySelectComponent {
  type: EntitySelectType;
  custom_id: string;
  placeholder?: string;
  min_values?: number;
  max_values?: number;
  disabled?: boolean;
  channel_types?: ChannelKind[];
  default_values?: Snowflake[];
}

export type Component = ButtonComponent | SelectMenuComponent | EntitySelectComponent;

export type TextInputStyle = "short" | "paragraph";

export interface TextInput {
  custom_id: string;
  label: string;
  style?: TextInputStyle;
  placeholder?: string;
  value?: string;
  required?: boolean;
  min_length?: number;
  max_length?: number;
}

export interface ModalSpec {
  custom_id: string;
  title: string;
  components: TextInput[];
}

export interface ModalValue {
  custom_id: string;
  value: string;
}

export interface ActionRow {
  type?: "action_row";
  components: Component[];
}

export interface MediaItem {
  media: { url: string };
  description?: string;
  spoiler?: boolean;
}

export interface TextDisplayComponent {
  type: "text_display";
  content: string;
}

export interface ThumbnailComponent extends MediaItem {
  type: "thumbnail";
}

export interface SectionComponent {
  type: "section";
  components: TextDisplayComponent[];
  accessory: ThumbnailComponent | ButtonComponent;
}

export interface MediaGalleryComponent {
  type: "media_gallery";
  items: MediaItem[];
}

export interface FileComponent {
  type: "file";
  file: { url: string };
  spoiler?: boolean;
}

export type SeparatorSpacing = "small" | "large";

export interface SeparatorComponent {
  type: "separator";
  divider?: boolean;
  spacing?: SeparatorSpacing;
}

export type ContainerChild = ActionRow | TextDisplayComponent | SectionComponent | MediaGalleryComponent | FileComponent | SeparatorComponent;

export interface ContainerComponent {
  type: "container";
  accent_color?: number;
  spoiler?: boolean;
  components: ContainerChild[];
}

export type LayoutComponent = ContainerChild | ContainerComponent;

export interface MessageInteraction {
  id: Snowflake;
  name: string;
  user_id: Snowflake;
  deferred?: boolean;
  context_menu?: boolean;
  personal?: boolean;
}

export interface AppMessage {
  application_id?: Snowflake;
  webhook_id?: Snowflake;
  automation_id?: Snowflake;
  author_name?: string;
  author_avatar_url?: string;
  embeds?: RichEmbed[];
  components?: ActionRow[];
  layout?: LayoutComponent[];
  interaction?: MessageInteraction;
  ephemeral?: boolean;
}

export interface ReactionCountDetails {
  normal: number;
  burst: number;
}

export interface ReactionSummary {
  emoji: string;
  count: number;
  count_details?: ReactionCountDetails;
  me?: boolean;
  me_burst?: boolean;
}

export interface ReactionUsers {
  emoji: string;
  count: number;
  users: User[];
  burst?: boolean;
}

export interface Attachment {
  id: Snowflake;
  filename: string;
  content_type?: string | null;
  size?: number;
  url?: string;
  spoiler?: boolean;
  sensitive?: boolean;
  description?: string | null;
}

export interface AttachmentRef {
  id: number | Snowflake;
  filename?: string;
  description?: string;
  spoiler?: boolean;
}

export interface Message {
  id: Snowflake;
  channel_id: Snowflake;
  guild_id?: Snowflake;
  author_id: Snowflake;
  content: string;
  flags?: number;
  edited?: boolean;
  reply_to?: Snowflake | null;
  pinned?: boolean;
  reactions?: ReactionSummary[];
  attachments?: Attachment[];
  mentions?: User[];
  mention_roles?: Snowflake[];
  mention_everyone?: boolean;
  thread_id?: Snowflake;
  silent?: boolean;
  spoiler?: boolean;
  expires_at?: number;
  author_bot?: boolean;
  app?: AppMessage;
}

export type CommandOptionType =
  | "string"
  | "integer"
  | "boolean"
  | "user"
  | "channel"
  | "role"
  | "number"
  | "mentionable"
  | "subcommand"
  | "subcommand_group";

export interface CommandChoice {
  name: string;
  value: string | number;
}

export interface CommandOption {
  name: string;
  description: string;
  type: CommandOptionType;
  required?: boolean;
  choices?: CommandChoice[];
  options?: CommandOption[];
  min_value?: number;
  max_value?: number;
  min_length?: number;
  max_length?: number;
  autocomplete?: boolean;
}

export interface CommandSpec {
  name: string;
  description: string;
  options?: CommandOption[];
  type?: 1 | 2 | 3;
  default_member_permissions?: number | null;
  contexts?: InteractionContext[];
  integration_types?: IntegrationType[];
}

export interface ApplicationCommand extends CommandSpec {
  id: Snowflake;
  application_id: Snowflake;
  guild_id?: Snowflake | null;
}

export interface ResolvedOption {
  name: string;
  type: CommandOptionType;
  value: string | number | boolean | null;
  options?: ResolvedOption[];
  focused?: boolean;
}

export type ComponentType = "button" | "select" | EntitySelectType;

export type CommandInteractionData = { type: "command"; command_id: Snowflake; name: string; options: ResolvedOption[] };
export type ComponentInteractionData = { type: "component"; custom_id: string; component_type: ComponentType; values: string[] };
export type ModalSubmitInteractionData = { type: "modal_submit"; custom_id: string; fields: ModalValue[] };
export type AutocompleteInteractionData = { type: "autocomplete"; command_id: Snowflake; name: string; options: ResolvedOption[] };

export interface ResolvedMember {
  role_ids: Snowflake[];
  nick?: string;
  timed_out_until?: number;
  permissions: number;
}

export interface ResolvedData {
  users?: Record<Snowflake, User>;
  members?: Record<Snowflake, ResolvedMember>;
  messages?: Record<Snowflake, Message>;
}

export type TargetMember = ResolvedMember & { user: User };

export type UserCommandInteractionData = { type: "user_command"; command_id: Snowflake; name: string; target_id: Snowflake; resolved: ResolvedData };
export type MessageCommandInteractionData = { type: "message_command"; command_id: Snowflake; name: string; target_id: Snowflake; resolved: ResolvedData };

export type InteractionData =
  | CommandInteractionData
  | ComponentInteractionData
  | ModalSubmitInteractionData
  | AutocompleteInteractionData
  | UserCommandInteractionData
  | MessageCommandInteractionData;

export type InteractionKind = InteractionData["type"];

export interface InteractionPayload {
  id: Snowflake;
  token: string;
  application_id: Snowflake;
  guild_id?: Snowflake;
  dm_id?: Snowflake;
  context?: InteractionContext;
  integration_type?: IntegrationType;
  locale?: string;
  channel_id: Snowflake;
  user: User;
  data: InteractionData;
  message?: Message;
  app_permissions?: number;
}

export interface GuildCounts {
  member_count: number;
  online_count: number;
}

export interface GuildMemberDetail {
  user: User;
  role_ids: Snowflake[];
  nick?: string;
  timed_out_until?: number;
}

export interface GuildMemberProfile {
  guild_id: Snowflake;
  user_id: Snowflake;
  nick?: string | null;
  avatar_url?: string | null;
  bio?: string | null;
  accent_color?: number | null;
  theme?: ProfileTheme;
  avatar_decoration?: string;
  profile_effect?: string;
}

export interface MemberUpdate {
  guild_id: Snowflake;
  user_id: Snowflake;
  role_ids: Snowflake[];
  communication_disabled_until?: number;
}

export interface MemberRoles {
  user_id: Snowflake;
  role_ids: Snowflake[];
}

export interface MemberTimeout {
  user_id: Snowflake;
  communication_disabled_until: number;
}

export interface GuildBan {
  guild_id: Snowflake;
  user: User;
  moderator_id: Snowflake | null;
  reason: string | null;
  created_at: number;
}

export type OverwriteTarget = "role" | "member";

export interface ChannelOverwrite {
  channel_id: Snowflake;
  target_id: Snowflake;
  target_kind: OverwriteTarget;
  allow: number;
  deny: number;
}

export interface ChannelPermissions {
  channel_id: Snowflake;
  permissions: number;
}

export interface Thread {
  id: Snowflake;
  guild_id: Snowflake;
  parent_channel_id: Snowflake;
  starter_message_id?: Snowflake | null;
  creator_id: Snowflake;
  name: string;
  archived?: boolean;
  message_count?: number;
  last_message_id?: Snowflake | null;
  created_at: number;
}

export interface Webhook {
  id: Snowflake;
  guild_id: Snowflake;
  channel_id: Snowflake;
  name: string;
  avatar_url?: string | null;
  created_by?: Snowflake | null;
  created_at: number;
  token?: string;
  url?: string;
}

export interface Invite {
  code: string;
  guild_id: Snowflake;
}

export interface InviteInfo {
  code: string;
  guild_id: Snowflake;
  inviter_id: Snowflake;
  max_uses: number | null;
  uses: number;
  expires_at: number | null;
  created_at: number;
}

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
  | "insights_update"
  | "automod_delete_message"
  | "automod_alert_review";

export interface AuditLogEntry {
  id: Snowflake;
  guild_id: Snowflake;
  actor_id: Snowflake | null;
  target_id: Snowflake | null;
  action_type: AuditActionType;
  changes: unknown;
  reason: string | null;
  created_at: number;
}

export interface AuditLogPage {
  entries: AuditLogEntry[];
  users: User[];
}

export interface BulkDeleteResult {
  ids: Snowflake[];
  channel_id: Snowflake;
  guild_id: Snowflake;
}

export interface VoiceState {
  guild_id: Snowflake | null;
  channel_id: Snowflake | null;
  dm_id?: Snowflake;
  user_id: Snowflake;
  self_mute?: boolean;
  self_deaf?: boolean;
  self_stream?: boolean;
  self_video?: boolean;
  server_mute?: boolean;
  server_deaf?: boolean;
  occupied_since?: number;
  bot?: boolean;
  encrypted?: boolean;
}

export type VoiceMode = "sfu" | "p2p";

export interface VoiceServerUpdate {
  guild_id: Snowflake;
  channel_id: Snowflake;
  endpoint: string;
  ticket: string;
  expires_in_secs: number;
  mode: VoiceMode;
  frame_ms: number;
  packet_max_bytes: number;
  frames_per_second: number;
  encrypted?: boolean;
}

export interface VoiceStateRefused {
  guild_id?: Snowflake | null;
  channel_id?: Snowflake | null;
  code: number;
  message: string;
}

export interface ReadyPayload {
  session_id: string;
  resume_gateway_url?: string;
  user: User;
  guilds: Guild[];
  channels?: Channel[];
  voice_states?: VoiceState[];
  application?: { id: Snowflake; intents: number; sessions?: number };
  shard?: ShardId;
}

export type ShardId = readonly [shardId: number, shardCount: number];

export interface SessionStartLimit {
  total: number;
  remaining: number;
  reset_after: number;
  max_concurrency: number;
}

export interface GatewayBot {
  url: string;
  shards: number;
  session_start_limit: SessionStartLimit;
}

export interface ShardReady {
  shard: ShardId;
  ready: ReadyPayload;
}

export interface ShardResumed {
  shard: ShardId;
}

export interface ShardDisconnect {
  shard: ShardId;
  code: number;
  reason: string;
}

export interface ShardError {
  shard: ShardId;
  error: Error;
}

export interface GuildCreatePayload {
  guild: Guild;
  channels?: Channel[];
  voice_states?: VoiceState[];
}

export interface InteractionMessage {
  content?: string;
  embeds?: RichEmbed[];
  components?: LayoutComponent[];
  flags?: number;
  ephemeral?: boolean;
  attachments?: AttachmentRef[];
}

export interface CreateMessage {
  content?: string;
  embeds?: RichEmbed[];
  components?: LayoutComponent[];
  flags?: number;
  reply_to?: Snowflake;
  silent?: boolean;
  ttl_secs?: number;
  mention_replied_user?: boolean;
  public_web?: boolean;
  attachments?: AttachmentRef[];
}

export interface EditMessage {
  content?: string;
  embeds?: RichEmbed[];
  components?: LayoutComponent[];
  flags?: number;
  suppress_embeds?: boolean;
  attachments?: AttachmentRef[];
}

export interface CreateChannel {
  name: string;
  kind: ChannelKind;
  parent_id?: Snowflake | null;
}

export interface UpdateChannel {
  name?: string;
  position?: number;
  parent_id?: Snowflake | null;
  topic?: string;
  slowmode_secs?: number;
  user_limit?: number;
  is_temp_voice_generator?: boolean;
  is_announcement?: boolean;
  voice_encrypted?: boolean;
  nsfw?: boolean;
}

export interface RoleSpec {
  name?: string;
  color?: number;
  color_secondary?: number | null;
  style?: RoleStyle;
  hoist?: boolean;
  position?: number;
  permissions?: number;
  mentionable?: boolean;
}

export interface OverwriteSpec {
  target_kind: OverwriteTarget;
  allow?: number;
  deny?: number;
}

export interface HistoryQuery {
  around?: Snowflake;
  before?: Snowflake;
  after?: Snowflake;
  limit?: number;
}

export interface AuditLogQuery {
  action_type?: AuditActionType;
  actor_id?: Snowflake;
  user_id?: Snowflake;
  target_id?: Snowflake;
  before?: Snowflake;
  after?: Snowflake;
  limit?: number;
}

export interface DmChannel {
  id: Snowflake;
  is_group: boolean;
  name: string | null;
  recipients: User[];
  owner_id?: Snowflake | null;
  icon_url?: string | null;
}

export interface DmMessage {
  id: Snowflake;
  dm_id: Snowflake;
  author_id: Snowflake;
  content: string;
  flags?: number;
  edited?: boolean;
  reply_to?: Snowflake | null;
  attachments?: Attachment[];
  group_event?: "leave";
}

export interface VoiceModeration {
  server_mute?: boolean;
  server_deaf?: boolean;
  channel_id?: Snowflake;
  disconnect?: boolean;
}

export type PresenceStatus = "online" | "idle" | "dnd" | "offline";

export type ActivityKind = "playing" | "listening" | "watching" | "streaming" | "custom";

export interface Activity {
  kind: ActivityKind;
  name: string;
  details?: string;
  state?: string;
  started_at?: number;
  ends_at?: number;
  app_icon_hint?: string;
}

export interface CustomStatus {
  text?: string;
  emoji?: string;
  expires_at?: number;
}

export interface PresenceUpdate {
  status?: PresenceStatus;
  custom_status?: CustomStatus | null;
  activities?: Activity[];
  activities_in_guilds?: boolean;
}

export interface PresencePayload {
  user_id: Snowflake;
  status: PresenceStatus;
  guild_id?: Snowflake | null;
  custom_status?: CustomStatus | null;
  activities?: Activity[];
}

export interface GatewayFrame {
  op: number;
  d?: unknown;
  s?: number | null;
  t?: string | null;
}

export interface ChannelDeletePayload {
  id: Snowflake;
  guild_id: Snowflake;
}

export interface RoleDeletePayload {
  guild_id: Snowflake;
  role_id: Snowflake;
}

export interface MemberAddPayload {
  guild_id: Snowflake;
  user: User;
  status?: string;
}

export interface MemberRemovePayload {
  guild_id: Snowflake;
  user_id: Snowflake;
}

export interface MessageDeletePayload {
  id: Snowflake;
  channel_id: Snowflake;
  guild_id?: Snowflake;
  thread_id?: Snowflake;
}

export interface ReactionPayload {
  channel_id: Snowflake;
  message_id: Snowflake;
  user_id: Snowflake;
  emoji: string;
  guild_id?: Snowflake;
  burst?: boolean;
}

export interface GuildSuperReactions {
  guild_id: Snowflake;
  per_hour: number | null;
  instance_limit: number;
  effective: number;
}

export interface TypingPayload {
  channel_id: Snowflake;
  user_id: Snowflake;
  guild_id?: Snowflake;
}

export interface GatewayEvents {
  READY: ReadyPayload;
  RESUMED: unknown;
  GUILD_CREATE: GuildCreatePayload;
  GUILD_UPDATE: Guild;
  GUILD_DELETE: { id: Snowflake };
  GUILD_ROLE_CREATE: Role;
  GUILD_ROLE_UPDATE: Role;
  GUILD_ROLE_DELETE: RoleDeletePayload;
  CHANNEL_CREATE: Channel;
  CHANNEL_UPDATE: Channel;
  CHANNEL_DELETE: ChannelDeletePayload;
  GUILD_MEMBER_ADD: MemberAddPayload;
  GUILD_MEMBER_UPDATE: MemberUpdate;
  GUILD_MEMBER_REMOVE: MemberRemovePayload;
  GUILD_MEMBER_PROFILE_UPDATE: GuildMemberProfile;
  PRESENCE_UPDATE: PresencePayload;
  GUILD_BAN_ADD: { guild_id: Snowflake; user: User };
  GUILD_BAN_REMOVE: { guild_id: Snowflake; user: User };
  THREAD_CREATE: Thread;
  THREAD_UPDATE: Thread;
  MESSAGE_CREATE: Message;
  MESSAGE_UPDATE: Message;
  MESSAGE_DELETE: MessageDeletePayload;
  MESSAGE_DELETE_BULK: BulkDeleteResult;
  TYPING_START: TypingPayload;
  REACTION_ADD: ReactionPayload;
  REACTION_REMOVE: ReactionPayload;
  GUILD_SUPER_REACTIONS_UPDATE: GuildSuperReactions;
  VOICE_STATE_UPDATE: VoiceState;
  VOICE_SERVER_UPDATE: VoiceServerUpdate;
  VOICE_STATE_REFUSED: VoiceStateRefused;
  INTERACTION_CREATE: InteractionPayload;
  SHARD_READY: ShardReady;
  SHARD_RESUMED: ShardResumed;
  SHARD_DISCONNECT: ShardDisconnect;
  SHARD_ERROR: ShardError;
}

export type GatewayEventName = keyof GatewayEvents;

export interface Logger {
  info(message: string): void;
  warn(message: string): void;
  error(message: string): void;
}
