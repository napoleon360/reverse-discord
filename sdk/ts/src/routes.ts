import type { PreparedFile } from "./files.ts";
import type { RestClient } from "./rest.ts";
import type {
  ApplicationCommand,
  AuditLogPage,
  AuditLogQuery,
  BulkDeleteResult,
  Channel,
  ChannelOverwrite,
  ChannelPermissions,
  CommandSpec,
  CreateChannel,
  CreateMessage,
  DmChannel,
  DmMessage,
  EditMessage,
  GatewayBot,
  Guild,
  GuildBan,
  GuildCounts,
  GuildMemberDetail,
  GuildMemberProfile,
  HistoryQuery,
  Invite,
  InviteInfo,
  MemberRoles,
  MemberTimeout,
  MemberUpdate,
  Message,
  OverwriteSpec,
  PermissionOverwrite,
  ReactionSummary,
  ReactionUsers,
  LayoutComponent,
  RichEmbed,
  Role,
  RoleSpec,
  Snowflake,
  Thread,
  UpdateChannel,
  User,
  VoiceModeration,
  VoiceState,
  Webhook,
} from "./types.ts";

export interface AuditOptions {
  reason?: string;
}

export type ReasonInput = string | AuditOptions;

export interface BanOptions extends AuditOptions {
  deleteMessageSeconds?: number;
}

export interface InviteOptions extends AuditOptions {
  maxUses?: number;
  ttlSecs?: number;
}

export interface WebhookMessage {
  content?: string;
  username?: string;
  avatar_url?: string;
  embeds?: RichEmbed[];
  components?: LayoutComponent[];
  flags?: number;
}

export interface PermissionOverwriteBody {
  type: 0 | 1;
  allow?: number;
  deny?: number;
}

export interface RouteDescription {
  method: string;
  path: string;
  helper: string;
}

export const BOT_ROUTES: readonly RouteDescription[] = [
  { method: "GET", path: "/users/me", helper: "me" },
  { method: "GET", path: "/gateway/bot", helper: "gatewayBot" },
  { method: "GET", path: "/guilds", helper: "guilds" },
  { method: "GET", path: "/guilds/{id}", helper: "guild" },
  { method: "DELETE", path: "/guilds/{id}/members/me", helper: "leaveGuild" },
  { method: "GET", path: "/guilds/{id}/members", helper: "members" },
  { method: "GET", path: "/guilds/{id}/counts", helper: "guildCounts" },
  { method: "GET", path: "/guilds/{id}/members/{user_id}", helper: "member" },
  { method: "GET", path: "/guilds/{id}/member-roles", helper: "memberRoles" },
  { method: "GET", path: "/guilds/{id}/channels", helper: "channels" },
  { method: "POST", path: "/guilds/{id}/channels", helper: "createChannel" },
  { method: "GET", path: "/channels/{id}", helper: "channel" },
  { method: "PATCH", path: "/channels/{id}", helper: "editChannel" },
  { method: "DELETE", path: "/channels/{id}", helper: "deleteChannel" },
  { method: "GET", path: "/channels/{id}/permissions", helper: "channelPermissions" },
  { method: "PUT", path: "/channels/{id}/permissions/{target_id}", helper: "setPermissions" },
  { method: "DELETE", path: "/channels/{id}/permissions/{target_id}", helper: "deletePermissions" },
  { method: "GET", path: "/channels/{id}/overwrites", helper: "overwrites" },
  { method: "GET", path: "/guilds/{id}/overwrites", helper: "guildOverwrites" },
  { method: "PUT", path: "/channels/{id}/overwrites/{target_id}", helper: "setOverwrite" },
  { method: "DELETE", path: "/channels/{id}/overwrites/{target_id}", helper: "deleteOverwrite" },
  { method: "POST", path: "/channels/{id}/sync-permissions", helper: "syncPermissions" },
  { method: "GET", path: "/channels/{id}/messages", helper: "messages" },
  { method: "POST", path: "/channels/{id}/messages", helper: "sendMessage" },
  { method: "GET", path: "/channels/{id}/messages/{message_id}", helper: "message" },
  { method: "PATCH", path: "/channels/{id}/messages/{message_id}", helper: "editMessage" },
  { method: "DELETE", path: "/channels/{id}/messages/{message_id}", helper: "deleteMessage" },
  { method: "POST", path: "/channels/{id}/typing", helper: "typing" },
  { method: "POST", path: "/channels/{id}/messages/bulk-delete", helper: "bulkDelete" },
  { method: "PUT", path: "/channels/{id}/messages/{message_id}/reactions/{emoji}", helper: "react" },
  { method: "DELETE", path: "/channels/{id}/messages/{message_id}/reactions/{emoji}", helper: "unreact" },
  { method: "GET", path: "/channels/{id}/messages/{message_id}/reactions/{emoji}", helper: "reactionUsers" },
  { method: "GET", path: "/channels/{id}/messages/{message_id}/reactions", helper: "reactions" },
  { method: "DELETE", path: "/channels/{id}/messages/{message_id}/reactions", helper: "clearReactions" },
  { method: "GET", path: "/channels/{id}/pins", helper: "pins" },
  { method: "PUT", path: "/channels/{id}/pins/{message_id}", helper: "pin" },
  { method: "DELETE", path: "/channels/{id}/pins/{message_id}", helper: "unpin" },
  { method: "POST", path: "/channels/{id}/messages/{message_id}/threads", helper: "createThread" },
  { method: "GET", path: "/channels/{id}/threads", helper: "threads" },
  { method: "GET", path: "/threads/{id}", helper: "thread" },
  { method: "PATCH", path: "/threads/{id}", helper: "editThread" },
  { method: "GET", path: "/threads/{id}/messages", helper: "threadMessages" },
  { method: "POST", path: "/threads/{id}/messages", helper: "sendThreadMessage" },
  { method: "POST", path: "/users/@me/channels", helper: "openDm" },
  { method: "POST", path: "/dms/{id}/messages", helper: "sendDmMessage" },
  { method: "GET", path: "/guilds/{id}/roles", helper: "roles" },
  { method: "POST", path: "/guilds/{id}/roles", helper: "createRole" },
  { method: "PATCH", path: "/guilds/{id}/roles/{role_id}", helper: "editRole" },
  { method: "DELETE", path: "/guilds/{id}/roles/{role_id}", helper: "deleteRole" },
  { method: "PUT", path: "/guilds/{id}/members/{user_id}/roles/{role_id}", helper: "addRole" },
  { method: "DELETE", path: "/guilds/{id}/members/{user_id}/roles/{role_id}", helper: "removeRole" },
  { method: "DELETE", path: "/guilds/{id}/members/{user_id}", helper: "kick" },
  { method: "PATCH", path: "/guilds/{id}/members/{user_id}", helper: "editMember" },
  { method: "PATCH", path: "/guilds/{id}/members/{user_id}/nick", helper: "setNickname" },
  { method: "PATCH", path: "/guilds/{id}/members/{user_id}/timeout", helper: "timeout" },
  { method: "GET", path: "/guilds/{id}/timeouts", helper: "timeouts" },
  { method: "GET", path: "/guilds/{id}/bans", helper: "bans" },
  { method: "PUT", path: "/guilds/{id}/bans/{user_id}", helper: "ban" },
  { method: "DELETE", path: "/guilds/{id}/bans/{user_id}", helper: "unban" },
  { method: "PATCH", path: "/guilds/{id}/voice-states/{user_id}", helper: "moderateVoice" },
  { method: "GET", path: "/guilds/{id}/audit-logs", helper: "auditLogs" },
  { method: "GET", path: "/guilds/{id}/webhooks", helper: "webhooks" },
  { method: "POST", path: "/guilds/{id}/webhooks", helper: "createWebhook" },
  { method: "DELETE", path: "/webhooks/{id}", helper: "deleteWebhook" },
  { method: "POST", path: "/webhooks/{id}/{token}", helper: "executeWebhook" },
  { method: "GET", path: "/guilds/{id}/invites", helper: "invites" },
  { method: "POST", path: "/guilds/{id}/invites", helper: "createInvite" },
  { method: "DELETE", path: "/guilds/{id}/invites/{code}", helper: "revokeInvite" },
  { method: "GET", path: "/applications/{id}/commands", helper: "commands" },
  { method: "PUT", path: "/applications/{id}/commands", helper: "setCommands" },
];

function segment(value: string): string {
  if (value === "" || value === "." || value === "..") {
    throw new TypeError(`${JSON.stringify(value)} cannot be used as a path segment`);
  }
  return encodeURIComponent(value);
}

function snowflake(value: Snowflake): string {
  if (typeof value !== "string" || !/^\d{1,20}$/.test(value)) {
    throw new TypeError(`${JSON.stringify(value)} is not an rcord identifier`);
  }
  return value;
}

function defined<T extends object>(value: T): Partial<T> {
  return Object.fromEntries(Object.entries(value).filter(([, entry]) => entry !== undefined)) as Partial<T>;
}

export function reasonOf(input: ReasonInput | undefined): string | undefined {
  return typeof input === "string" ? input : input?.reason;
}

function audited(input: ReasonInput | undefined): { reason?: string } {
  const reason = reasonOf(input);
  return reason === undefined ? {} : { reason };
}

export class RcordApi {
  readonly rest: RestClient;

  constructor(rest: RestClient) {
    this.rest = rest;
  }

  me(): Promise<User> {
    return this.rest.get<User>("/users/me");
  }

  gatewayBot(): Promise<GatewayBot> {
    return this.rest.get<GatewayBot>("/gateway/bot");
  }

  guilds(): Promise<Guild[]> {
    return this.rest.get<Guild[]>("/guilds");
  }

  guild(guildId: Snowflake): Promise<Guild> {
    return this.rest.get<Guild>(`/guilds/${snowflake(guildId)}`);
  }

  async leaveGuild(guildId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/members/me`);
  }

  members(guildId: Snowflake): Promise<User[]> {
    return this.rest.get<User[]>(`/guilds/${snowflake(guildId)}/members`);
  }

  guildCounts(guildId: Snowflake): Promise<GuildCounts> {
    return this.rest.get<GuildCounts>(`/guilds/${snowflake(guildId)}/counts`);
  }

  member(guildId: Snowflake, userId: Snowflake): Promise<GuildMemberDetail> {
    return this.rest.get<GuildMemberDetail>(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}`);
  }

  memberRoles(guildId: Snowflake): Promise<MemberRoles[]> {
    return this.rest.get<MemberRoles[]>(`/guilds/${snowflake(guildId)}/member-roles`);
  }

  channels(guildId: Snowflake): Promise<Channel[]> {
    return this.rest.get<Channel[]>(`/guilds/${snowflake(guildId)}/channels`);
  }

  createChannel(guildId: Snowflake, body: CreateChannel, options: AuditOptions = {}): Promise<Channel> {
    return this.rest.post<Channel>(`/guilds/${snowflake(guildId)}/channels`, defined({ ...body }), audited(options));
  }

  channel(channelId: Snowflake): Promise<Channel> {
    return this.rest.get<Channel>(`/channels/${snowflake(channelId)}`);
  }

  editChannel(channelId: Snowflake, body: UpdateChannel, options: AuditOptions = {}): Promise<Channel> {
    return this.rest.patch<Channel>(`/channels/${snowflake(channelId)}`, defined({ ...body }), audited(options));
  }

  async deleteChannel(channelId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}`, audited(options));
  }

  channelPermissions(channelId: Snowflake): Promise<ChannelPermissions> {
    return this.rest.get<ChannelPermissions>(`/channels/${snowflake(channelId)}/permissions`);
  }

  setPermissions(channelId: Snowflake, targetId: Snowflake, body: PermissionOverwriteBody, options: AuditOptions = {}): Promise<PermissionOverwrite> {
    return this.rest.put<PermissionOverwrite>(
      `/channels/${snowflake(channelId)}/permissions/${snowflake(targetId)}`,
      { type: body.type, allow: body.allow ?? 0, deny: body.deny ?? 0 },
      audited(options),
    );
  }

  async deletePermissions(channelId: Snowflake, targetId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}/permissions/${snowflake(targetId)}`, audited(options));
  }

  overwrites(channelId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.get<ChannelOverwrite[]>(`/channels/${snowflake(channelId)}/overwrites`);
  }

  guildOverwrites(guildId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.get<ChannelOverwrite[]>(`/guilds/${snowflake(guildId)}/overwrites`);
  }

  setOverwrite(channelId: Snowflake, targetId: Snowflake, spec: OverwriteSpec, options: AuditOptions = {}): Promise<ChannelOverwrite> {
    return this.rest.put<ChannelOverwrite>(
      `/channels/${snowflake(channelId)}/overwrites/${snowflake(targetId)}`,
      {
        target_kind: spec.target_kind,
        allow: spec.allow ?? 0,
        deny: spec.deny ?? 0,
      },
      audited(options),
    );
  }

  async deleteOverwrite(channelId: Snowflake, targetId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}/overwrites/${snowflake(targetId)}`, audited(options));
  }

  syncPermissions(channelId: Snowflake, options: AuditOptions = {}): Promise<ChannelOverwrite[]> {
    return this.rest.post<ChannelOverwrite[]>(`/channels/${snowflake(channelId)}/sync-permissions`, undefined, audited(options));
  }

  messages(channelId: Snowflake, query: HistoryQuery = {}): Promise<Message[]> {
    return this.rest.get<Message[]>(`/channels/${snowflake(channelId)}/messages`, { query: { ...query } });
  }

  sendMessage(channelId: Snowflake, body: CreateMessage, files: readonly PreparedFile[] = []): Promise<Message> {
    return this.rest.post<Message>(`/channels/${snowflake(channelId)}/messages`, defined({ ...body }), { files });
  }

  message(channelId: Snowflake, messageId: Snowflake): Promise<Message> {
    return this.rest.get<Message>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}`);
  }

  editMessage(channelId: Snowflake, messageId: Snowflake, body: EditMessage, files: readonly PreparedFile[] = []): Promise<Message> {
    return this.rest.patch<Message>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}`, defined({ ...body }), { files });
  }

  async deleteMessage(channelId: Snowflake, messageId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}`, audited(options));
  }

  async typing(channelId: Snowflake): Promise<void> {
    await this.rest.post(`/channels/${snowflake(channelId)}/typing`);
  }

  bulkDelete(channelId: Snowflake, messageIds: readonly Snowflake[], options: AuditOptions = {}): Promise<BulkDeleteResult> {
    return this.rest.post<BulkDeleteResult>(`/channels/${snowflake(channelId)}/messages/bulk-delete`, { messages: [...messageIds] }, audited(options));
  }

  react(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.rest.put<ReactionSummary[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions/${segment(emoji)}`);
  }

  unreact(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.rest.delete<ReactionSummary[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions/${segment(emoji)}`);
  }

  reactionUsers(channelId: Snowflake, messageId: Snowflake, emoji: string, options: { burst?: boolean } = {}): Promise<ReactionUsers> {
    return this.rest.get<ReactionUsers>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions/${segment(emoji)}`, {
      query: { burst: options.burst ? true : undefined },
    });
  }

  reactions(channelId: Snowflake, messageId: Snowflake): Promise<ReactionUsers[]> {
    return this.rest.get<ReactionUsers[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions`);
  }

  clearReactions(channelId: Snowflake, messageId: Snowflake, options: AuditOptions = {}): Promise<ReactionSummary[]> {
    return this.rest.delete<ReactionSummary[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions`, audited(options));
  }

  pins(channelId: Snowflake): Promise<Message[]> {
    return this.rest.get<Message[]>(`/channels/${snowflake(channelId)}/pins`);
  }

  async pin(channelId: Snowflake, messageId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.put(`/channels/${snowflake(channelId)}/pins/${snowflake(messageId)}`, undefined, audited(options));
  }

  async unpin(channelId: Snowflake, messageId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}/pins/${snowflake(messageId)}`, audited(options));
  }

  createThread(channelId: Snowflake, messageId: Snowflake, name: string): Promise<Thread> {
    return this.rest.post<Thread>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/threads`, { name });
  }

  threads(channelId: Snowflake, options: { archived?: boolean } = {}): Promise<Thread[]> {
    return this.rest.get<Thread[]>(`/channels/${snowflake(channelId)}/threads`, { query: { archived: options.archived } });
  }

  thread(threadId: Snowflake): Promise<Thread> {
    return this.rest.get<Thread>(`/threads/${snowflake(threadId)}`);
  }

  editThread(threadId: Snowflake, body: { name?: string; archived?: boolean }, options: AuditOptions = {}): Promise<Thread> {
    return this.rest.patch<Thread>(`/threads/${snowflake(threadId)}`, defined({ ...body }), audited(options));
  }

  threadMessages(threadId: Snowflake, query: HistoryQuery = {}): Promise<Message[]> {
    return this.rest.get<Message[]>(`/threads/${snowflake(threadId)}/messages`, { query: { ...query } });
  }

  sendThreadMessage(threadId: Snowflake, body: CreateMessage, files: readonly PreparedFile[] = []): Promise<Message> {
    return this.rest.post<Message>(`/threads/${snowflake(threadId)}/messages`, defined({ ...body }), { files });
  }

  openDm(recipientId: Snowflake): Promise<DmChannel> {
    return this.rest.post<DmChannel>("/users/@me/channels", { recipient_id: snowflake(recipientId) });
  }

  sendDmMessage(dmId: Snowflake, body: { content: string }): Promise<DmMessage> {
    return this.rest.post<DmMessage>(`/dms/${snowflake(dmId)}/messages`, { content: body.content });
  }

  roles(guildId: Snowflake): Promise<Role[]> {
    return this.rest.get<Role[]>(`/guilds/${snowflake(guildId)}/roles`);
  }

  createRole(guildId: Snowflake, spec: RoleSpec, options: AuditOptions = {}): Promise<Role> {
    return this.rest.post<Role>(`/guilds/${snowflake(guildId)}/roles`, defined({ ...spec }), audited(options));
  }

  editRole(guildId: Snowflake, roleId: Snowflake, spec: RoleSpec, options: AuditOptions = {}): Promise<Role> {
    return this.rest.patch<Role>(`/guilds/${snowflake(guildId)}/roles/${snowflake(roleId)}`, defined({ ...spec }), audited(options));
  }

  async deleteRole(guildId: Snowflake, roleId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/roles/${snowflake(roleId)}`, audited(options));
  }

  async addRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.put(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/roles/${snowflake(roleId)}`, undefined, audited(options));
  }

  async removeRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/roles/${snowflake(roleId)}`, audited(options));
  }

  async kick(guildId: Snowflake, userId: Snowflake, reason?: ReasonInput): Promise<void> {
    const text = reasonOf(reason);
    await this.rest.request("DELETE", `/guilds/${snowflake(guildId)}/members/${snowflake(userId)}`, text === undefined ? undefined : { reason: text }, audited(reason));
  }

  editMember(guildId: Snowflake, userId: Snowflake, body: { communicationDisabledUntil?: number | null; reason?: string }): Promise<MemberUpdate> {
    return this.rest.patch<MemberUpdate>(
      `/guilds/${snowflake(guildId)}/members/${snowflake(userId)}`,
      {
        ...(body.communicationDisabledUntil === undefined ? {} : { communication_disabled_until: body.communicationDisabledUntil }),
        ...(body.reason === undefined ? {} : { reason: body.reason }),
      },
      audited(body.reason),
    );
  }

  setNickname(guildId: Snowflake, userId: Snowflake, nick: string | null, reason?: ReasonInput): Promise<GuildMemberProfile> {
    const text = reasonOf(reason);
    return this.rest.patch<GuildMemberProfile>(
      `/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/nick`,
      {
        nick,
        ...(text === undefined ? {} : { reason: text }),
      },
      audited(reason),
    );
  }

  timeout(guildId: Snowflake, userId: Snowflake, durationSecs: number | null, reason?: ReasonInput): Promise<MemberUpdate> {
    const text = reasonOf(reason);
    return this.rest.patch<MemberUpdate>(
      `/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/timeout`,
      {
        duration_secs: durationSecs,
        ...(text === undefined ? {} : { reason: text }),
      },
      audited(reason),
    );
  }

  timeouts(guildId: Snowflake): Promise<MemberTimeout[]> {
    return this.rest.get<MemberTimeout[]>(`/guilds/${snowflake(guildId)}/timeouts`);
  }

  bans(guildId: Snowflake): Promise<GuildBan[]> {
    return this.rest.get<GuildBan[]>(`/guilds/${snowflake(guildId)}/bans`);
  }

  ban(guildId: Snowflake, userId: Snowflake, options: BanOptions = {}): Promise<GuildBan> {
    return this.rest.put<GuildBan>(
      `/guilds/${snowflake(guildId)}/bans/${snowflake(userId)}`,
      {
        ...(options.reason === undefined ? {} : { reason: options.reason }),
        ...(options.deleteMessageSeconds === undefined ? {} : { delete_message_seconds: options.deleteMessageSeconds }),
      },
      audited(options),
    );
  }

  async unban(guildId: Snowflake, userId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/bans/${snowflake(userId)}`, audited(options));
  }

  moderateVoice(guildId: Snowflake, userId: Snowflake, body: VoiceModeration, options: AuditOptions = {}): Promise<VoiceState> {
    return this.rest.patch<VoiceState>(`/guilds/${snowflake(guildId)}/voice-states/${snowflake(userId)}`, defined({ ...body }), audited(options));
  }

  auditLogs(guildId: Snowflake, query: AuditLogQuery = {}): Promise<AuditLogPage> {
    return this.rest.get<AuditLogPage>(`/guilds/${snowflake(guildId)}/audit-logs`, { query: { ...query } });
  }

  webhooks(guildId: Snowflake): Promise<Webhook[]> {
    return this.rest.get<Webhook[]>(`/guilds/${snowflake(guildId)}/webhooks`);
  }

  createWebhook(guildId: Snowflake, body: { channelId: Snowflake; name: string; avatarUrl?: string }, options: AuditOptions = {}): Promise<Webhook> {
    return this.rest.post<Webhook>(
      `/guilds/${snowflake(guildId)}/webhooks`,
      {
        channel_id: body.channelId,
        name: body.name,
        ...(body.avatarUrl === undefined ? {} : { avatar_url: body.avatarUrl }),
      },
      audited(options),
    );
  }

  async deleteWebhook(webhookId: Snowflake, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/webhooks/${snowflake(webhookId)}`, audited(options));
  }

  executeWebhook(webhookId: Snowflake, token: string, body: WebhookMessage): Promise<Message> {
    return this.rest.post<Message>(`/webhooks/${snowflake(webhookId)}/${segment(token)}`, defined({ ...body }), { auth: false });
  }

  invites(guildId: Snowflake): Promise<InviteInfo[]> {
    return this.rest.get<InviteInfo[]>(`/guilds/${snowflake(guildId)}/invites`);
  }

  createInvite(guildId: Snowflake, options: InviteOptions = {}): Promise<Invite> {
    return this.rest.post<Invite>(
      `/guilds/${snowflake(guildId)}/invites`,
      {
        max_uses: options.maxUses ?? null,
        ttl_secs: options.ttlSecs ?? null,
      },
      audited(options),
    );
  }

  async revokeInvite(guildId: Snowflake, code: string, options: AuditOptions = {}): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/invites/${segment(code)}`, audited(options));
  }

  commands(applicationId: Snowflake, guildId?: Snowflake): Promise<ApplicationCommand[]> {
    return this.rest.get<ApplicationCommand[]>(`/applications/${snowflake(applicationId)}/commands`, { query: { guild_id: guildId } });
  }

  setCommands(applicationId: Snowflake, commands: readonly CommandSpec[], guildId?: Snowflake): Promise<ApplicationCommand[]> {
    return this.rest.put<ApplicationCommand[]>(`/applications/${snowflake(applicationId)}/commands`, [...commands], { query: { guild_id: guildId } });
  }
}
