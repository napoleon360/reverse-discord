export { RcordBot, consoleLogger, idOf, silentLogger } from "./client.ts";
export type {
  AuditLogFilter,
  AuditLogItem,
  CategoryOptions,
  Listener,
  OverwriteTargetInput,
  PermissionChange,
  RcordBotOptions,
  SendInput,
  UserLike,
  VoiceChannelOptions,
} from "./client.ts";
export { Interaction, hasFiles, messageBody, messageParts } from "./interaction.ts";
export type { AutoDeferOptions, InteractionOptions, InteractionState, MessageBody, MessageInput, MessageParts } from "./interaction.ts";
export {
  ActionRowBuilder,
  ButtonBuilder,
  Colors,
  ContainerBuilder,
  ContextMenuCommandBuilder,
  EmbedBuilder,
  EntitySelectBuilder,
  FileBuilder,
  Limits,
  MediaGalleryBuilder,
  ModalBuilder,
  SectionBuilder,
  SelectMenuBuilder,
  SeparatorBuilder,
  SlashCommandBuilder,
  SlashCommandOptionBuilder,
  SlashCommandSubcommandBuilder,
  SlashCommandSubcommandGroupBuilder,
  TextDisplayBuilder,
  TextInputBuilder,
  commandProblem,
  embedLength,
  embeds,
  isAttachmentReference,
  isContextMenuName,
  isHttpsLink,
  layout,
  parseColor,
  rows,
  validateCommands,
} from "./builders.ts";
export type { Buildable, ContainerPart, ContextMenuType, LayoutPart, MediaOptions, OptionConfigurator } from "./builders.ts";
export { AttachmentBuilder, FileLimits, attachmentRefs, checkFileName, multipartBody, prepareFiles } from "./files.ts";
export type { AttachmentOptions, FileInput, FileSource, PreparedFile } from "./files.ts";
export { BotCache, LruMap } from "./cache.ts";
export type { CacheOptions, CacheStats } from "./cache.ts";
export { channelPermissions, layeredOverwrites, permissionNames } from "./permissions.ts";
export type { MemberAccess } from "./permissions.ts";
export { formatDuration, formatTimestamp, parseDuration, timeoutSeconds } from "./time.ts";
export type { DurationInput, TimestampStyle } from "./time.ts";
export { DEFAULT_ROUTER_MESSAGES, InteractionRouter, listen } from "./router.ts";
export type { Cog, ContextMenuOptions, ErrorHandler, EventSubscription, Handler, PrefixRoute, RouterMessages, SlashCommand } from "./router.ts";
export { BOT_ROUTES, RcordApi, reasonOf } from "./routes.ts";
export type { AuditOptions, BanOptions, InviteOptions, PermissionOverwriteBody, ReasonInput, RouteDescription, WebhookMessage } from "./routes.ts";
export { VoiceConnection, VoiceSession } from "./voice.ts";
export type {
  DisconnectReason,
  PlayOptions,
  PlaybackResult,
  VoiceConnectionOptions,
  VoiceDriver,
  VoiceSessionOptions,
  VoiceSocketFactory,
  VoiceStatus,
} from "./voice.ts";
export {
  AudioFrames,
  OggOpusDemuxer,
  assertBotPacket,
  encodeOggOpus,
  ffmpegOpus,
  oggCrc,
  oggOpusPackets,
  parseOpusHead,
  readOggOpus,
  silence,
  sineWave,
} from "./audio.ts";
export type { ByteSource, FfmpegInput, FfmpegOptions, OggOpusWriteOptions, OpusHead, SineWaveOptions, SpawnLike, SpawnedProcess } from "./audio.ts";
export { OAUTH_SCOPES, OAuthClient, OAuthError, pkcePair, randomToken, sameSecret } from "./oauth.ts";
export type {
  AuthorizeUrlOptions,
  OAuthClientOptions,
  OAuthGuild,
  OAuthMember,
  OAuthScope,
  OAuthTokens,
  OAuthUser,
  PkcePair,
  SignInStart,
} from "./oauth.ts";
export { GatewayConnection, IdentifyGate, backoffDelay, closeDecision, shardIndex } from "./gateway.ts";
export type {
  BackoffOptions,
  CloseDecision,
  GatewayHooks,
  GatewayLink,
  GatewayOptions,
  GuildFilter,
  LinkFactory,
  LinkOptions,
  SocketFactory,
} from "./gateway.ts";
export { AutoShardedClient, ShardedBotClient } from "./sharding.ts";
export type { AutoShardedOptions, ShardInfo, ShardStatus, ShardedBotOptions } from "./sharding.ts";
export { RestClient, SlidingWindow, announcedWaitMs, auditReasonHeader, retryDelayMs, sleep } from "./rest.ts";
export type { FetchLike, QueryValue, RateLimitEvent, RateLimitOptions, RequestOptions, RestOptions } from "./rest.ts";
export {
  ApplicationOfflineError,
  BadRequestError,
  BotPeerRefusedError,
  BotTimedOutError,
  BuilderError,
  CommandLimitError,
  ContextMenuLimitError,
  DirectMessageError,
  DmBlockedError,
  DmClosedError,
  DmNoSharedGuildError,
  EmbedAttachmentError,
  EphemeralFilesError,
  FilesLimitError,
  FollowUpLimitError,
  ForbiddenError,
  GatewayFatalError,
  InteractionAnsweredError,
  InteractionExpiredError,
  ManagedRoleError,
  ModalInvalidError,
  NotFoundError,
  OverwriteError,
  OverwriteManageRolesError,
  OverwriteNotHeldError,
  OverwriteRoleAboveError,
  PayloadTooLargeError,
  RateLimitError,
  RcordApiError,
  RcordNetworkError,
  ServerError,
  SlowmodeError,
  UnauthorizedError,
  VoiceChannelFullError,
  VoiceError,
  apiError,
} from "./errors.ts";
export type { InteractionPhase, RequestDetails } from "./errors.ts";
export { ERROR_EXPLANATIONS, errorCodeName, explainErrorCode } from "./errorCodes.ts";
export type { ErrorCodeName } from "./errorCodes.ts";
export {
  ALL_PERMISSIONS,
  API_PREFIX,
  AUDIT_REASON_MAX,
  CHANNEL_SCOPED_PERMISSIONS,
  CloseCode,
  CommandType,
  IntegrationTypes,
  InteractionContexts,
  DEFAULT_INTENTS,
  ErrorCodes,
  Intents,
  MessageFlags,
  OPUS_SILENCE,
  Opcode,
  OverwriteType,
  Permissions,
  RCORD_EPOCH_MS,
  RateLimits,
  TERMINAL_VOICE_CODES,
  TIMEOUT_MAX_SECONDS,
  TIMEOUT_MIN_SECONDS,
  TIMEOUT_PRESETS,
  VoiceLimits,
  gatewayUrlOf,
  hasPermission,
  isBotOpusPacket,
  isCleartextRemote,
  isLoopbackHost,
  redactPath,
  requireSecureTransport,
  normalizeBaseUrl,
  opusPacketDurationUs,
  snowflakeTime,
  voiceUrlOf,
} from "./constants.ts";
export type { CommandTypeValue, IntegrationType, InteractionContext, OverwriteTypeValue } from "./constants.ts";
export type * from "./types.ts";
