import type { TimeoutDuration } from "./constants.ts";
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
  EditMessage,
  Guild,
  GuildBan,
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
  ReactionSummary,
  ReactionUsers,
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

export interface BanOptions {
  reason?: string;
  deleteMessageSeconds?: number;
}

export interface InviteOptions {
  maxUses?: number;
  ttlSecs?: number;
}

export interface WebhookMessage {
  content?: string;
  username?: string;
  avatar_url?: string;
  embeds?: RichEmbed[];
}

export interface RouteDescription {
  method: string;
  path: string;
  helper: string;
}

export const BOT_ROUTES: readonly RouteDescription[] = [
  { method: "GET", path: "/users/me", helper: "me" },
  { method: "GET", path: "/guilds", helper: "guilds" },
  { method: "GET", path: "/guilds/{id}", helper: "guild" },
  { method: "DELETE", path: "/guilds/{id}/members/me", helper: "leaveGuild" },
  { method: "GET", path: "/guilds/{id}/members", helper: "members" },
  { method: "GET", path: "/guilds/{id}/members/{user_id}", helper: "member" },
  { method: "GET", path: "/guilds/{id}/member-roles", helper: "memberRoles" },
  { method: "GET", path: "/guilds/{id}/channels", helper: "channels" },
  { method: "POST", path: "/guilds/{id}/channels", helper: "createChannel" },
  { method: "GET", path: "/channels/{id}", helper: "channel" },
  { method: "PATCH", path: "/channels/{id}", helper: "editChannel" },
  { method: "DELETE", path: "/channels/{id}", helper: "deleteChannel" },
  { method: "GET", path: "/channels/{id}/permissions", helper: "channelPermissions" },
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

export class RcordApi {
  readonly rest: RestClient;

  constructor(rest: RestClient) {
    this.rest = rest;
  }

  me(): Promise<User> {
    return this.rest.get<User>("/users/me");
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

  member(guildId: Snowflake, userId: Snowflake): Promise<GuildMemberDetail> {
    return this.rest.get<GuildMemberDetail>(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}`);
  }

  memberRoles(guildId: Snowflake): Promise<MemberRoles[]> {
    return this.rest.get<MemberRoles[]>(`/guilds/${snowflake(guildId)}/member-roles`);
  }

  channels(guildId: Snowflake): Promise<Channel[]> {
    return this.rest.get<Channel[]>(`/guilds/${snowflake(guildId)}/channels`);
  }

  createChannel(guildId: Snowflake, body: CreateChannel): Promise<Channel> {
    return this.rest.post<Channel>(`/guilds/${snowflake(guildId)}/channels`, defined({ ...body }));
  }

  channel(channelId: Snowflake): Promise<Channel> {
    return this.rest.get<Channel>(`/channels/${snowflake(channelId)}`);
  }

  editChannel(channelId: Snowflake, body: UpdateChannel): Promise<Channel> {
    return this.rest.patch<Channel>(`/channels/${snowflake(channelId)}`, defined({ ...body }));
  }

  async deleteChannel(channelId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}`);
  }

  channelPermissions(channelId: Snowflake): Promise<ChannelPermissions> {
    return this.rest.get<ChannelPermissions>(`/channels/${snowflake(channelId)}/permissions`);
  }

  overwrites(channelId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.get<ChannelOverwrite[]>(`/channels/${snowflake(channelId)}/overwrites`);
  }

  guildOverwrites(guildId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.get<ChannelOverwrite[]>(`/guilds/${snowflake(guildId)}/overwrites`);
  }

  setOverwrite(channelId: Snowflake, targetId: Snowflake, spec: OverwriteSpec): Promise<ChannelOverwrite> {
    return this.rest.put<ChannelOverwrite>(`/channels/${snowflake(channelId)}/overwrites/${snowflake(targetId)}`, {
      target_kind: spec.target_kind,
      allow: spec.allow ?? 0,
      deny: spec.deny ?? 0,
    });
  }

  async deleteOverwrite(channelId: Snowflake, targetId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}/overwrites/${snowflake(targetId)}`);
  }

  syncPermissions(channelId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.post<ChannelOverwrite[]>(`/channels/${snowflake(channelId)}/sync-permissions`);
  }

  messages(channelId: Snowflake, query: HistoryQuery = {}): Promise<Message[]> {
    return this.rest.get<Message[]>(`/channels/${snowflake(channelId)}/messages`, { query: { ...query } });
  }

  sendMessage(channelId: Snowflake, body: CreateMessage): Promise<Message> {
    return this.rest.post<Message>(`/channels/${snowflake(channelId)}/messages`, defined({ ...body }));
  }

  message(channelId: Snowflake, messageId: Snowflake): Promise<Message> {
    return this.rest.get<Message>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}`);
  }

  editMessage(channelId: Snowflake, messageId: Snowflake, body: EditMessage): Promise<Message> {
    return this.rest.patch<Message>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}`, defined({ ...body }));
  }

  async deleteMessage(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}`);
  }

  async typing(channelId: Snowflake): Promise<void> {
    await this.rest.post(`/channels/${snowflake(channelId)}/typing`);
  }

  bulkDelete(channelId: Snowflake, messageIds: readonly Snowflake[]): Promise<BulkDeleteResult> {
    return this.rest.post<BulkDeleteResult>(`/channels/${snowflake(channelId)}/messages/bulk-delete`, { messages: [...messageIds] });
  }

  react(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.rest.put<ReactionSummary[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions/${segment(emoji)}`);
  }

  unreact(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.rest.delete<ReactionSummary[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions/${segment(emoji)}`);
  }

  reactionUsers(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionUsers> {
    return this.rest.get<ReactionUsers>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions/${segment(emoji)}`);
  }

  reactions(channelId: Snowflake, messageId: Snowflake): Promise<ReactionUsers[]> {
    return this.rest.get<ReactionUsers[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions`);
  }

  clearReactions(channelId: Snowflake, messageId: Snowflake): Promise<ReactionSummary[]> {
    return this.rest.delete<ReactionSummary[]>(`/channels/${snowflake(channelId)}/messages/${snowflake(messageId)}/reactions`);
  }

  pins(channelId: Snowflake): Promise<Message[]> {
    return this.rest.get<Message[]>(`/channels/${snowflake(channelId)}/pins`);
  }

  async pin(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    await this.rest.put(`/channels/${snowflake(channelId)}/pins/${snowflake(messageId)}`);
  }

  async unpin(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${snowflake(channelId)}/pins/${snowflake(messageId)}`);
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

  editThread(threadId: Snowflake, body: { name?: string; archived?: boolean }): Promise<Thread> {
    return this.rest.patch<Thread>(`/threads/${snowflake(threadId)}`, defined({ ...body }));
  }

  threadMessages(threadId: Snowflake, query: HistoryQuery = {}): Promise<Message[]> {
    return this.rest.get<Message[]>(`/threads/${snowflake(threadId)}/messages`, { query: { ...query } });
  }

  sendThreadMessage(threadId: Snowflake, body: CreateMessage): Promise<Message> {
    return this.rest.post<Message>(`/threads/${snowflake(threadId)}/messages`, defined({ ...body }));
  }

  roles(guildId: Snowflake): Promise<Role[]> {
    return this.rest.get<Role[]>(`/guilds/${snowflake(guildId)}/roles`);
  }

  createRole(guildId: Snowflake, spec: RoleSpec): Promise<Role> {
    return this.rest.post<Role>(`/guilds/${snowflake(guildId)}/roles`, defined({ ...spec }));
  }

  editRole(guildId: Snowflake, roleId: Snowflake, spec: RoleSpec): Promise<Role> {
    return this.rest.patch<Role>(`/guilds/${snowflake(guildId)}/roles/${snowflake(roleId)}`, defined({ ...spec }));
  }

  async deleteRole(guildId: Snowflake, roleId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/roles/${snowflake(roleId)}`);
  }

  async addRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    await this.rest.put(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/roles/${snowflake(roleId)}`);
  }

  async removeRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/roles/${snowflake(roleId)}`);
  }

  async kick(guildId: Snowflake, userId: Snowflake, reason?: string): Promise<void> {
    await this.rest.request("DELETE", `/guilds/${snowflake(guildId)}/members/${snowflake(userId)}`, reason === undefined ? undefined : { reason });
  }

  editMember(guildId: Snowflake, userId: Snowflake, body: { communicationDisabledUntil?: number | null; reason?: string }): Promise<MemberUpdate> {
    return this.rest.patch<MemberUpdate>(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}`, {
      ...(body.communicationDisabledUntil === undefined ? {} : { communication_disabled_until: body.communicationDisabledUntil }),
      ...(body.reason === undefined ? {} : { reason: body.reason }),
    });
  }

  setNickname(guildId: Snowflake, userId: Snowflake, nick: string | null, reason?: string): Promise<GuildMemberProfile> {
    return this.rest.patch<GuildMemberProfile>(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/nick`, {
      nick,
      ...(reason === undefined ? {} : { reason }),
    });
  }

  timeout(guildId: Snowflake, userId: Snowflake, durationSecs: TimeoutDuration | null, reason?: string): Promise<MemberUpdate> {
    return this.rest.patch<MemberUpdate>(`/guilds/${snowflake(guildId)}/members/${snowflake(userId)}/timeout`, {
      duration_secs: durationSecs,
      ...(reason === undefined ? {} : { reason }),
    });
  }

  timeouts(guildId: Snowflake): Promise<MemberTimeout[]> {
    return this.rest.get<MemberTimeout[]>(`/guilds/${snowflake(guildId)}/timeouts`);
  }

  bans(guildId: Snowflake): Promise<GuildBan[]> {
    return this.rest.get<GuildBan[]>(`/guilds/${snowflake(guildId)}/bans`);
  }

  ban(guildId: Snowflake, userId: Snowflake, options: BanOptions = {}): Promise<GuildBan> {
    return this.rest.put<GuildBan>(`/guilds/${snowflake(guildId)}/bans/${snowflake(userId)}`, {
      ...(options.reason === undefined ? {} : { reason: options.reason }),
      ...(options.deleteMessageSeconds === undefined ? {} : { delete_message_seconds: options.deleteMessageSeconds }),
    });
  }

  async unban(guildId: Snowflake, userId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/bans/${snowflake(userId)}`);
  }

  moderateVoice(guildId: Snowflake, userId: Snowflake, body: VoiceModeration): Promise<VoiceState> {
    return this.rest.patch<VoiceState>(`/guilds/${snowflake(guildId)}/voice-states/${snowflake(userId)}`, defined({ ...body }));
  }

  auditLogs(guildId: Snowflake, query: AuditLogQuery = {}): Promise<AuditLogPage> {
    return this.rest.get<AuditLogPage>(`/guilds/${snowflake(guildId)}/audit-logs`, { query: { ...query } });
  }

  webhooks(guildId: Snowflake): Promise<Webhook[]> {
    return this.rest.get<Webhook[]>(`/guilds/${snowflake(guildId)}/webhooks`);
  }

  createWebhook(guildId: Snowflake, body: { channelId: Snowflake; name: string; avatarUrl?: string }): Promise<Webhook> {
    return this.rest.post<Webhook>(`/guilds/${snowflake(guildId)}/webhooks`, {
      channel_id: body.channelId,
      name: body.name,
      ...(body.avatarUrl === undefined ? {} : { avatar_url: body.avatarUrl }),
    });
  }

  async deleteWebhook(webhookId: Snowflake): Promise<void> {
    await this.rest.delete(`/webhooks/${snowflake(webhookId)}`);
  }

  executeWebhook(webhookId: Snowflake, token: string, body: WebhookMessage): Promise<Message> {
    return this.rest.post<Message>(`/webhooks/${snowflake(webhookId)}/${segment(token)}`, defined({ ...body }), { auth: false });
  }

  invites(guildId: Snowflake): Promise<InviteInfo[]> {
    return this.rest.get<InviteInfo[]>(`/guilds/${snowflake(guildId)}/invites`);
  }

  createInvite(guildId: Snowflake, options: InviteOptions = {}): Promise<Invite> {
    return this.rest.post<Invite>(`/guilds/${snowflake(guildId)}/invites`, {
      max_uses: options.maxUses ?? null,
      ttl_secs: options.ttlSecs ?? null,
    });
  }

  async revokeInvite(guildId: Snowflake, code: string): Promise<void> {
    await this.rest.delete(`/guilds/${snowflake(guildId)}/invites/${segment(code)}`);
  }

  commands(applicationId: Snowflake, guildId?: Snowflake): Promise<ApplicationCommand[]> {
    return this.rest.get<ApplicationCommand[]>(`/applications/${snowflake(applicationId)}/commands`, { query: { guild_id: guildId } });
  }

  setCommands(applicationId: Snowflake, commands: readonly CommandSpec[], guildId?: Snowflake): Promise<ApplicationCommand[]> {
    return this.rest.put<ApplicationCommand[]>(`/applications/${snowflake(applicationId)}/commands`, [...commands], { query: { guild_id: guildId } });
  }
}
