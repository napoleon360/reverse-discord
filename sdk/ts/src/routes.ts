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
  return encodeURIComponent(value);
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
    return this.rest.get<Guild>(`/guilds/${segment(guildId)}`);
  }

  async leaveGuild(guildId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${segment(guildId)}/members/me`);
  }

  members(guildId: Snowflake): Promise<User[]> {
    return this.rest.get<User[]>(`/guilds/${segment(guildId)}/members`);
  }

  member(guildId: Snowflake, userId: Snowflake): Promise<GuildMemberDetail> {
    return this.rest.get<GuildMemberDetail>(`/guilds/${segment(guildId)}/members/${segment(userId)}`);
  }

  memberRoles(guildId: Snowflake): Promise<MemberRoles[]> {
    return this.rest.get<MemberRoles[]>(`/guilds/${segment(guildId)}/member-roles`);
  }

  channels(guildId: Snowflake): Promise<Channel[]> {
    return this.rest.get<Channel[]>(`/guilds/${segment(guildId)}/channels`);
  }

  createChannel(guildId: Snowflake, body: CreateChannel): Promise<Channel> {
    return this.rest.post<Channel>(`/guilds/${segment(guildId)}/channels`, defined({ ...body }));
  }

  channel(channelId: Snowflake): Promise<Channel> {
    return this.rest.get<Channel>(`/channels/${segment(channelId)}`);
  }

  editChannel(channelId: Snowflake, body: UpdateChannel): Promise<Channel> {
    return this.rest.patch<Channel>(`/channels/${segment(channelId)}`, defined({ ...body }));
  }

  async deleteChannel(channelId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${segment(channelId)}`);
  }

  channelPermissions(channelId: Snowflake): Promise<ChannelPermissions> {
    return this.rest.get<ChannelPermissions>(`/channels/${segment(channelId)}/permissions`);
  }

  overwrites(channelId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.get<ChannelOverwrite[]>(`/channels/${segment(channelId)}/overwrites`);
  }

  guildOverwrites(guildId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.get<ChannelOverwrite[]>(`/guilds/${segment(guildId)}/overwrites`);
  }

  setOverwrite(channelId: Snowflake, targetId: Snowflake, spec: OverwriteSpec): Promise<ChannelOverwrite> {
    return this.rest.put<ChannelOverwrite>(`/channels/${segment(channelId)}/overwrites/${segment(targetId)}`, {
      target_kind: spec.target_kind,
      allow: spec.allow ?? 0,
      deny: spec.deny ?? 0,
    });
  }

  async deleteOverwrite(channelId: Snowflake, targetId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${segment(channelId)}/overwrites/${segment(targetId)}`);
  }

  syncPermissions(channelId: Snowflake): Promise<ChannelOverwrite[]> {
    return this.rest.post<ChannelOverwrite[]>(`/channels/${segment(channelId)}/sync-permissions`);
  }

  messages(channelId: Snowflake, query: HistoryQuery = {}): Promise<Message[]> {
    return this.rest.get<Message[]>(`/channels/${segment(channelId)}/messages`, { query: { ...query } });
  }

  sendMessage(channelId: Snowflake, body: CreateMessage): Promise<Message> {
    return this.rest.post<Message>(`/channels/${segment(channelId)}/messages`, defined({ ...body }));
  }

  message(channelId: Snowflake, messageId: Snowflake): Promise<Message> {
    return this.rest.get<Message>(`/channels/${segment(channelId)}/messages/${segment(messageId)}`);
  }

  editMessage(channelId: Snowflake, messageId: Snowflake, body: EditMessage): Promise<Message> {
    return this.rest.patch<Message>(`/channels/${segment(channelId)}/messages/${segment(messageId)}`, defined({ ...body }));
  }

  async deleteMessage(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${segment(channelId)}/messages/${segment(messageId)}`);
  }

  async typing(channelId: Snowflake): Promise<void> {
    await this.rest.post(`/channels/${segment(channelId)}/typing`);
  }

  bulkDelete(channelId: Snowflake, messageIds: readonly Snowflake[]): Promise<BulkDeleteResult> {
    return this.rest.post<BulkDeleteResult>(`/channels/${segment(channelId)}/messages/bulk-delete`, { messages: [...messageIds] });
  }

  react(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.rest.put<ReactionSummary[]>(`/channels/${segment(channelId)}/messages/${segment(messageId)}/reactions/${segment(emoji)}`);
  }

  unreact(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionSummary[]> {
    return this.rest.delete<ReactionSummary[]>(`/channels/${segment(channelId)}/messages/${segment(messageId)}/reactions/${segment(emoji)}`);
  }

  reactionUsers(channelId: Snowflake, messageId: Snowflake, emoji: string): Promise<ReactionUsers> {
    return this.rest.get<ReactionUsers>(`/channels/${segment(channelId)}/messages/${segment(messageId)}/reactions/${segment(emoji)}`);
  }

  reactions(channelId: Snowflake, messageId: Snowflake): Promise<ReactionUsers[]> {
    return this.rest.get<ReactionUsers[]>(`/channels/${segment(channelId)}/messages/${segment(messageId)}/reactions`);
  }

  clearReactions(channelId: Snowflake, messageId: Snowflake): Promise<ReactionSummary[]> {
    return this.rest.delete<ReactionSummary[]>(`/channels/${segment(channelId)}/messages/${segment(messageId)}/reactions`);
  }

  pins(channelId: Snowflake): Promise<Message[]> {
    return this.rest.get<Message[]>(`/channels/${segment(channelId)}/pins`);
  }

  async pin(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    await this.rest.put(`/channels/${segment(channelId)}/pins/${segment(messageId)}`);
  }

  async unpin(channelId: Snowflake, messageId: Snowflake): Promise<void> {
    await this.rest.delete(`/channels/${segment(channelId)}/pins/${segment(messageId)}`);
  }

  createThread(channelId: Snowflake, messageId: Snowflake, name: string): Promise<Thread> {
    return this.rest.post<Thread>(`/channels/${segment(channelId)}/messages/${segment(messageId)}/threads`, { name });
  }

  threads(channelId: Snowflake, options: { archived?: boolean } = {}): Promise<Thread[]> {
    return this.rest.get<Thread[]>(`/channels/${segment(channelId)}/threads`, { query: { archived: options.archived } });
  }

  thread(threadId: Snowflake): Promise<Thread> {
    return this.rest.get<Thread>(`/threads/${segment(threadId)}`);
  }

  editThread(threadId: Snowflake, body: { name?: string; archived?: boolean }): Promise<Thread> {
    return this.rest.patch<Thread>(`/threads/${segment(threadId)}`, defined({ ...body }));
  }

  threadMessages(threadId: Snowflake, query: HistoryQuery = {}): Promise<Message[]> {
    return this.rest.get<Message[]>(`/threads/${segment(threadId)}/messages`, { query: { ...query } });
  }

  sendThreadMessage(threadId: Snowflake, body: CreateMessage): Promise<Message> {
    return this.rest.post<Message>(`/threads/${segment(threadId)}/messages`, defined({ ...body }));
  }

  roles(guildId: Snowflake): Promise<Role[]> {
    return this.rest.get<Role[]>(`/guilds/${segment(guildId)}/roles`);
  }

  createRole(guildId: Snowflake, spec: RoleSpec): Promise<Role> {
    return this.rest.post<Role>(`/guilds/${segment(guildId)}/roles`, defined({ ...spec }));
  }

  editRole(guildId: Snowflake, roleId: Snowflake, spec: RoleSpec): Promise<Role> {
    return this.rest.patch<Role>(`/guilds/${segment(guildId)}/roles/${segment(roleId)}`, defined({ ...spec }));
  }

  async deleteRole(guildId: Snowflake, roleId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${segment(guildId)}/roles/${segment(roleId)}`);
  }

  async addRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    await this.rest.put(`/guilds/${segment(guildId)}/members/${segment(userId)}/roles/${segment(roleId)}`);
  }

  async removeRole(guildId: Snowflake, userId: Snowflake, roleId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${segment(guildId)}/members/${segment(userId)}/roles/${segment(roleId)}`);
  }

  async kick(guildId: Snowflake, userId: Snowflake, reason?: string): Promise<void> {
    await this.rest.request("DELETE", `/guilds/${segment(guildId)}/members/${segment(userId)}`, reason === undefined ? undefined : { reason });
  }

  editMember(guildId: Snowflake, userId: Snowflake, body: { communicationDisabledUntil?: number | null; reason?: string }): Promise<MemberUpdate> {
    return this.rest.patch<MemberUpdate>(`/guilds/${segment(guildId)}/members/${segment(userId)}`, {
      ...(body.communicationDisabledUntil === undefined ? {} : { communication_disabled_until: body.communicationDisabledUntil }),
      ...(body.reason === undefined ? {} : { reason: body.reason }),
    });
  }

  setNickname(guildId: Snowflake, userId: Snowflake, nick: string | null, reason?: string): Promise<GuildMemberProfile> {
    return this.rest.patch<GuildMemberProfile>(`/guilds/${segment(guildId)}/members/${segment(userId)}/nick`, {
      nick,
      ...(reason === undefined ? {} : { reason }),
    });
  }

  timeout(guildId: Snowflake, userId: Snowflake, durationSecs: TimeoutDuration | null, reason?: string): Promise<MemberUpdate> {
    return this.rest.patch<MemberUpdate>(`/guilds/${segment(guildId)}/members/${segment(userId)}/timeout`, {
      duration_secs: durationSecs,
      ...(reason === undefined ? {} : { reason }),
    });
  }

  timeouts(guildId: Snowflake): Promise<MemberTimeout[]> {
    return this.rest.get<MemberTimeout[]>(`/guilds/${segment(guildId)}/timeouts`);
  }

  bans(guildId: Snowflake): Promise<GuildBan[]> {
    return this.rest.get<GuildBan[]>(`/guilds/${segment(guildId)}/bans`);
  }

  ban(guildId: Snowflake, userId: Snowflake, options: BanOptions = {}): Promise<GuildBan> {
    return this.rest.put<GuildBan>(`/guilds/${segment(guildId)}/bans/${segment(userId)}`, {
      ...(options.reason === undefined ? {} : { reason: options.reason }),
      ...(options.deleteMessageSeconds === undefined ? {} : { delete_message_seconds: options.deleteMessageSeconds }),
    });
  }

  async unban(guildId: Snowflake, userId: Snowflake): Promise<void> {
    await this.rest.delete(`/guilds/${segment(guildId)}/bans/${segment(userId)}`);
  }

  moderateVoice(guildId: Snowflake, userId: Snowflake, body: VoiceModeration): Promise<VoiceState> {
    return this.rest.patch<VoiceState>(`/guilds/${segment(guildId)}/voice-states/${segment(userId)}`, defined({ ...body }));
  }

  auditLogs(guildId: Snowflake, query: AuditLogQuery = {}): Promise<AuditLogPage> {
    return this.rest.get<AuditLogPage>(`/guilds/${segment(guildId)}/audit-logs`, { query: { ...query } });
  }

  webhooks(guildId: Snowflake): Promise<Webhook[]> {
    return this.rest.get<Webhook[]>(`/guilds/${segment(guildId)}/webhooks`);
  }

  createWebhook(guildId: Snowflake, body: { channelId: Snowflake; name: string; avatarUrl?: string }): Promise<Webhook> {
    return this.rest.post<Webhook>(`/guilds/${segment(guildId)}/webhooks`, {
      channel_id: body.channelId,
      name: body.name,
      ...(body.avatarUrl === undefined ? {} : { avatar_url: body.avatarUrl }),
    });
  }

  async deleteWebhook(webhookId: Snowflake): Promise<void> {
    await this.rest.delete(`/webhooks/${segment(webhookId)}`);
  }

  executeWebhook(webhookId: Snowflake, token: string, body: WebhookMessage): Promise<Message> {
    return this.rest.post<Message>(`/webhooks/${segment(webhookId)}/${segment(token)}`, defined({ ...body }), { auth: false });
  }

  invites(guildId: Snowflake): Promise<InviteInfo[]> {
    return this.rest.get<InviteInfo[]>(`/guilds/${segment(guildId)}/invites`);
  }

  createInvite(guildId: Snowflake, options: InviteOptions = {}): Promise<Invite> {
    return this.rest.post<Invite>(`/guilds/${segment(guildId)}/invites`, {
      max_uses: options.maxUses ?? null,
      ttl_secs: options.ttlSecs ?? null,
    });
  }

  async revokeInvite(guildId: Snowflake, code: string): Promise<void> {
    await this.rest.delete(`/guilds/${segment(guildId)}/invites/${segment(code)}`);
  }

  commands(applicationId: Snowflake, guildId?: Snowflake): Promise<ApplicationCommand[]> {
    return this.rest.get<ApplicationCommand[]>(`/applications/${segment(applicationId)}/commands`, { query: { guild_id: guildId } });
  }

  setCommands(applicationId: Snowflake, commands: readonly CommandSpec[], guildId?: Snowflake): Promise<ApplicationCommand[]> {
    return this.rest.put<ApplicationCommand[]>(`/applications/${segment(applicationId)}/commands`, [...commands], { query: { guild_id: guildId } });
  }
}
