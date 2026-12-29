import { UnreachableError, baseUrl, hooks, idSegment, isId, me, memberPath, normalizeBaseUrl, reactionPath, request, sameAccount, shaped, toApiError, token } from "./api";
import { arriving } from "./linkAge";
import type { AdminGuild, AdminOverview, AdminUser, AdminUserPatch, Attachment, AuditLogPage, AuditLogQuery, BackupReport, Bookmark, BulkDeleteResult, Channel, ChannelKind, ChannelOverwrite, ChannelPatch, CustomEmoji, DmMessage, DmSearchResults, Guild, GuildArtwork, GuildBan, GuildMemberProfile, GuildPatch, GuildProfilePatch, GuildSound, GuildTemplate, Id, InstanceInvite, InstancePrivacy, InstanceSettings, InstanceSettingsPatch, Invite, InviteInfo, InvitePreview, MemberUpdate, Message, OverwriteTarget, Poll, PollTarget, ProfilePatch, PurgeReport, ReactionSummary, ReactionUsers, Relationship, Report, ReportRequest, ReportStatus, RevokedSessions, Role, RoleSpec, SearchFilters, SearchResults, SearchSort, SessionInfo, SoundboardEvent, SoundboardPlay, StatusUpdate, TotpBackupCodes, TotpEnabled, TotpSetup, TotpStatus, User } from "./api";

function retentionDays(value: unknown): number | null {
  return typeof value === "number" && Number.isFinite(value) ? value : null;
}

function readPrivacy(payload: unknown): InstancePrivacy {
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

export const EMOJI_MAX_BYTES = 2 * 1024 * 1024;

export const BANNER_MAX_BYTES = 10 * 1024 * 1024;

export const ADMIN_2FA_CODE = 40057;

export const RETENTION_DAYS_MAX = 3650;

export const PRIVACY_POLICY_MAX = 20_000;

export function createGuild(name: string, template: GuildTemplate | null = null): Promise<Guild> {
  return request<Guild>("POST", "/guilds", template === null ? { name } : { name, template });
}

export function updateGuild(guildId: Id, patch: GuildPatch): Promise<Guild> {
  return request<Guild>("PATCH", `/guilds/${idSegment(guildId)}`, patch);
}

export function deleteGuild(guildId: Id): Promise<void> {
  return request<void>("DELETE", `/guilds/${idSegment(guildId)}`);
}

export function transferGuild(guildId: Id, userId: Id): Promise<Guild> {
  return request<Guild>("PUT", `/guilds/${idSegment(guildId)}/owner`, {
    user_id: idSegment(userId),
  });
}

export function listInvites(guildId: Id): Promise<InviteInfo[]> {
  return request<InviteInfo[]>("GET", `/guilds/${idSegment(guildId)}/invites`);
}

export function revokeInvite(guildId: Id, code: string): Promise<void> {
  const path = `/guilds/${idSegment(guildId)}/invites/${encodeURIComponent(code)}`;
  return request<void>("DELETE", path);
}

export function createChannel(
  guildId: Id,
  name: string,
  kind: ChannelKind,
  parentId: Id | null = null,
): Promise<Channel> {
  return request<Channel>("POST", `/guilds/${idSegment(guildId)}/channels`, {
    name,
    kind,
    parent_id: parentId,
  }).then(shaped);
}

export function updateChannel(channelId: Id, patch: ChannelPatch): Promise<Channel> {
  return request<Channel>("PATCH", `/channels/${idSegment(channelId)}`, patch).then(shaped);
}

export function deleteChannel(channelId: Id): Promise<void> {
  return request<void>("DELETE", `/channels/${idSegment(channelId)}`);
}

export function createInvite(
  guildId: Id,
  options: { maxUses?: number; ttlSecs?: number } = {},
): Promise<Invite> {
  return request<Invite>("POST", `/guilds/${idSegment(guildId)}/invites`, {
    max_uses: options.maxUses ?? null,
    ttl_secs: options.ttlSecs ?? null,
  });
}

export function previewInvite(code: string): Promise<InvitePreview> {
  return request<InvitePreview>("GET", `/invites/${encodeURIComponent(code)}`, undefined, false);
}

export function listDmAttachments(dmId: Id, messageId: Id): Promise<Attachment[]> {
  const path = `/dms/${idSegment(dmId)}/messages/${idSegment(messageId)}/attachments`;
  return request<Attachment[]>("GET", path);
}

export function sendDmTyping(dmId: Id): Promise<void> {
  return request<void>("POST", `/dms/${idSegment(dmId)}/typing`);
}

export function putOverwrite(
  channelId: Id,
  targetId: Id,
  targetKind: OverwriteTarget,
  allow: number,
  deny: number,
): Promise<ChannelOverwrite> {
  const path = `/channels/${idSegment(channelId)}/overwrites/${idSegment(targetId)}`;
  return request<ChannelOverwrite>("PUT", path, { target_kind: targetKind, allow, deny });
}

export function deleteOverwrite(channelId: Id, targetId: Id): Promise<void> {
  const path = `/channels/${idSegment(channelId)}/overwrites/${idSegment(targetId)}`;
  return request<void>("DELETE", path);
}

function readSound(value: unknown): GuildSound | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const sound = value as Record<string, unknown>;
  if (
    !isId(sound.id) ||
    !isId(sound.guild_id) ||
    !isId(sound.uploader_id) ||
    typeof sound.name !== "string" ||
    typeof sound.duration_ms !== "number" ||
    typeof sound.volume !== "number"
  ) {
    return null;
  }
  return {
    id: sound.id,
    guild_id: sound.guild_id,
    name: sound.name,
    emoji: typeof sound.emoji === "string" ? sound.emoji : null,
    uploader_id: sound.uploader_id,
    content_type: typeof sound.content_type === "string" ? sound.content_type : "application/octet-stream",
    duration_ms: sound.duration_ms,
    volume: sound.volume,
    created_at: typeof sound.created_at === "number" ? sound.created_at : 0,
  };
}

export async function listSounds(guildId: Id): Promise<GuildSound[]> {
  const listed = await request<unknown>("GET", `/guilds/${idSegment(guildId)}/sounds`);
  return (Array.isArray(listed) ? listed : []).map(readSound).filter((sound): sound is GuildSound => sound !== null);
}

export async function uploadSound(
  guildId: Id,
  file: File,
  name: string,
  emoji: string,
  volume: number,
): Promise<GuildSound> {
  const form = new FormData();
  form.append("name", name);
  if (emoji.trim() !== "") {
    form.append("emoji", emoji.trim());
  }
  form.append("volume", String(volume));
  form.append("file", file, file.name);
  const headers: Record<string, string> = {};
  if (token) {
    headers["authorization"] = `Bearer ${token}`;
  }
  const check = sameAccount();
  let response: Response;
  let text: string;
  try {
    response = await fetch(`${baseUrl}/api/v1/guilds/${idSegment(guildId)}/sounds`, {
      method: "POST",
      headers,
      body: form,
    });
    text = await response.text();
  } catch (failure) {
    throw new UnreachableError(failure);
  }
  check();
  if (!response.ok) {
    throw toApiError(response.status, text);
  }
  const sound = readSound(JSON.parse(text));
  if (sound === null) {
    throw new Error("Réponse du serveur illisible");
  }
  return sound;
}

export function deleteSound(guildId: Id, soundId: Id): Promise<void> {
  return request<void>("DELETE", `/guilds/${idSegment(guildId)}/sounds/${idSegment(soundId)}`);
}

export function updateProfile(patch: ProfilePatch): Promise<User> {
  return request<User>("PATCH", "/users/me", patch);
}

export function updateStatus(update: StatusUpdate): Promise<Record<string, unknown>> {
  return request<Record<string, unknown>>("PUT", "/users/@me/status", update);
}

export function requestFriendByName(username: string): Promise<Relationship> {
  return request<Relationship>("POST", "/friends", { username: username.trim() });
}

export function requestFriendById(userId: Id): Promise<Relationship> {
  return request<Relationship>("POST", "/friends", { user_id: idSegment(userId) });
}

export function acceptFriend(userId: Id): Promise<Relationship> {
  return request<Relationship>("PUT", `/friends/${idSegment(userId)}`);
}

export function removeRelationship(userId: Id): Promise<void> {
  return request<void>("DELETE", `/friends/${idSegment(userId)}`);
}

export function blockUser(userId: Id): Promise<Relationship> {
  return request<Relationship>("PUT", `/friends/${idSegment(userId)}/block`);
}

export function addCloseFriend(userId: Id): Promise<unknown> {
  return request<unknown>("PUT", `/users/@me/close-friends/${idSegment(userId)}`);
}

export function removeCloseFriend(userId: Id): Promise<unknown> {
  return request<unknown>("DELETE", `/users/@me/close-friends/${idSegment(userId)}`);
}

export function votePoll(target: PollTarget, messageId: Id, answerIds: number[]): Promise<Poll> {
  const base =
    target.kind === "channel"
      ? `/channels/${idSegment(target.channelId)}`
      : `/dms/${idSegment(target.dmId)}`;
  return request<Poll>("PUT", `${base}/messages/${idSegment(messageId)}/poll/votes`, {
    answer_ids: answerIds,
  });
}

export function searchDmMessages(options: {
  query: string;
  dmId?: Id | null;
  sort?: SearchSort;
  limit?: number;
  offset?: number;
  filters?: SearchFilters;
}): Promise<DmSearchResults> {
  const query = new URLSearchParams({
    ...options.filters,
    q: options.query,
    sort: options.sort ?? "relevance",
    limit: String(options.limit ?? 25),
    offset: String(options.offset ?? 0),
  });
  if (options.dmId) {
    query.set("dm_id", idSegment(options.dmId));
  }
  return arriving(request<DmSearchResults>("GET", `/dms/search?${query}`));
}

export function listBookmarks(before: Id | null, limit = 50): Promise<Bookmark[]> {
  const query = new URLSearchParams({ limit: String(limit) });
  if (before !== null) {
    query.set("before", idSegment(before));
  }
  return arriving(request<Bookmark[]>("GET", `/users/@me/bookmarks?${query}`));
}

export function saveBookmark(
  place: { channelId: Id } | { dmId: Id },
  messageId: Id,
  attachmentId: Id | null,
): Promise<Bookmark> {
  return request<Bookmark>("POST", "/users/@me/bookmarks", {
    ...("channelId" in place
      ? { channel_id: idSegment(place.channelId) }
      : { dm_id: idSegment(place.dmId) }),
    message_id: idSegment(messageId),
    attachment_id: attachmentId === null ? null : idSegment(attachmentId),
  });
}

export function removeBookmark(bookmarkId: Id): Promise<void> {
  return request<void>("DELETE", `/users/@me/bookmarks/${idSegment(bookmarkId)}`);
}

export function editDmMessage(
  dmId: Id,
  messageId: Id,
  content: string,
): Promise<DmMessage | undefined> {
  const path = `/dms/${idSegment(dmId)}/messages/${idSegment(messageId)}`;
  return request<DmMessage | undefined>("PATCH", path, { content });
}

export function deleteDmMessage(dmId: Id, messageId: Id): Promise<void> {
  return request<void>("DELETE", `/dms/${idSegment(dmId)}/messages/${idSegment(messageId)}`);
}

function dmReactionPath(dmId: Id, messageId: Id, emoji: string, burst: boolean): string {
  const message = `/dms/${idSegment(dmId)}/messages/${idSegment(messageId)}`;
  return `${message}/reactions/${encodeURIComponent(emoji)}${burst ? "?burst=true" : ""}`;
}

export function addDmReaction(dmId: Id, messageId: Id, emoji: string, burst = false): Promise<ReactionSummary[]> {
  return request<ReactionSummary[]>("PUT", dmReactionPath(dmId, messageId, emoji, burst));
}

export function removeDmReaction(
  dmId: Id,
  messageId: Id,
  emoji: string,
  burst = false,
): Promise<ReactionSummary[]> {
  return request<ReactionSummary[]>("DELETE", dmReactionPath(dmId, messageId, emoji, burst));
}

export function listDmReactionUsers(
  dmId: Id,
  messageId: Id,
  emoji: string,
  burst = false,
): Promise<ReactionUsers> {
  return request<ReactionUsers>("GET", dmReactionPath(dmId, messageId, emoji, burst));
}

export type SuperReactionQuota = {
  limit: number;
  used: number;
  remaining: number;
  scope: "instance" | "guild";
  reset_at: number | null;
  instance_limit: number;
  guild_limit: number | null;
};

export type GuildSuperReactions = {
  guild_id: Id;
  per_hour: number | null;
  instance_limit: number;
  effective: number;
};

export function superReactionQuota(guildId: Id | null): Promise<SuperReactionQuota> {
  const query = guildId === null ? "" : `?guild_id=${idSegment(guildId)}`;
  return request<SuperReactionQuota>("GET", `/users/@me/super-reactions${query}`);
}

export function guildSuperReactions(guildId: Id): Promise<GuildSuperReactions> {
  return request<GuildSuperReactions>("GET", `/guilds/${idSegment(guildId)}/super-reactions`);
}

export function setGuildSuperReactions(guildId: Id, perHour: number | null): Promise<GuildSuperReactions> {
  return request<GuildSuperReactions>("PUT", `/guilds/${idSegment(guildId)}/super-reactions`, { per_hour: perHour });
}

export function setDmPinned(dmId: Id, messageId: Id, pinned: boolean): Promise<void> {
  const path = `/dms/${idSegment(dmId)}/pins/${idSegment(messageId)}`;
  return request<void>(pinned ? "PUT" : "DELETE", path);
}

export function createRole(guildId: Id, spec: RoleSpec): Promise<Role> {
  return request<Role>("POST", `/guilds/${idSegment(guildId)}/roles`, spec);
}

export function updateRole(guildId: Id, roleId: Id, spec: RoleSpec): Promise<Role> {
  const path = `/guilds/${idSegment(guildId)}/roles/${idSegment(roleId)}`;
  return request<Role>("PATCH", path, spec);
}

export function deleteRole(guildId: Id, roleId: Id): Promise<void> {
  return request<void>("DELETE", `/guilds/${idSegment(guildId)}/roles/${idSegment(roleId)}`);
}

function reasonBody(reason: string | null): { reason: string } | undefined {
  const trimmed = reason?.trim() ?? "";
  return trimmed === "" ? undefined : { reason: trimmed };
}

function banPath(guildId: Id, userId: Id): string {
  return `/guilds/${idSegment(guildId)}/bans/${idSegment(userId)}`;
}

export function kickMember(guildId: Id, userId: Id, reason: string | null): Promise<void> {
  return request<void>("DELETE", memberPath(guildId, userId), reasonBody(reason));
}

export function banMember(
  guildId: Id,
  userId: Id,
  reason: string | null,
  deleteMessageSeconds: number,
): Promise<GuildBan> {
  return request<GuildBan>("PUT", banPath(guildId, userId), {
    ...reasonBody(reason),
    delete_message_seconds: deleteMessageSeconds,
  });
}

export function unbanMember(guildId: Id, userId: Id, reason: string | null): Promise<void> {
  return request<void>("DELETE", banPath(guildId, userId), reasonBody(reason));
}

export function listBans(guildId: Id): Promise<GuildBan[]> {
  return request<GuildBan[]>("GET", `/guilds/${idSegment(guildId)}/bans`);
}

export function setMemberTimeout(
  guildId: Id,
  userId: Id,
  durationSecs: number | null,
  reason: string | null,
): Promise<MemberUpdate> {
  return request<MemberUpdate>("PATCH", `${memberPath(guildId, userId)}/timeout`, {
    duration_secs: durationSecs,
    ...reasonBody(reason),
  });
}

export function listAuditLog(guildId: Id, options: AuditLogQuery = {}): Promise<AuditLogPage> {
  const query = new URLSearchParams();
  if (options.actionType) {
    query.set("action_type", options.actionType);
  }
  if (options.actorId) {
    query.set("actor_id", idSegment(options.actorId));
  }
  if (options.targetId) {
    query.set("target_id", idSegment(options.targetId));
  }
  if (options.before) {
    query.set("before", idSegment(options.before));
  }
  if (options.limit !== undefined) {
    query.set("limit", String(options.limit));
  }
  const encoded = query.toString();
  const suffix = encoded === "" ? "" : `?${encoded}`;
  return request<AuditLogPage>("GET", `/guilds/${idSegment(guildId)}/audit-logs${suffix}`);
}

export function createReport(guildId: Id, report: ReportRequest): Promise<Report> {
  const body: ReportRequest = { reason: report.reason };
  if (report.target_user_id !== undefined) {
    body.target_user_id = idSegment(report.target_user_id);
  }
  if (report.target_message_id !== undefined) {
    body.target_message_id = idSegment(report.target_message_id);
  }
  if (report.channel_id !== undefined) {
    body.channel_id = idSegment(report.channel_id);
  }
  return request<Report>("POST", `/guilds/${idSegment(guildId)}/reports`, body);
}

function statusQuery(status: ReportStatus | null): string {
  return status === null ? "" : `?${new URLSearchParams({ status })}`;
}

export function listReports(guildId: Id, status: ReportStatus | null): Promise<Report[]> {
  return request<Report[]>("GET", `/guilds/${idSegment(guildId)}/reports${statusQuery(status)}`);
}

export function updateReport(guildId: Id, reportId: Id, status: ReportStatus): Promise<Report> {
  const path = `/guilds/${idSegment(guildId)}/reports/${idSegment(reportId)}`;
  return request<Report>("PATCH", path, { status });
}

export function deleteAccount(password: string): Promise<void> {
  return request<void>("DELETE", "/users/@me", { password });
}

export function listSessions(): Promise<SessionInfo[]> {
  return request<SessionInfo[]>("GET", "/auth/sessions");
}

export async function exportData(): Promise<Blob> {
  const headers: Record<string, string> = {};
  if (token) {
    headers["authorization"] = `Bearer ${token}`;
  }
  const check = sameAccount();
  const response = await fetch(`${baseUrl}/api/v1/users/@me/export`, { method: "GET", headers });
  if (!response.ok) {
    const text = await response.text();
    check();
    throw toApiError(response.status, text);
  }
  const content = await response.blob();
  check();
  return content;
}

export async function postForm<T>(
  path: string,
  fields: Record<string, string>,
  file: File,
): Promise<T> {
  const form = new FormData();
  for (const [name, value] of Object.entries(fields)) {
    form.append(name, value);
  }
  form.append("file", file, file.name);
  const headers: Record<string, string> = {};
  if (token) {
    headers["authorization"] = `Bearer ${token}`;
  }
  const check = sameAccount();
  const response = await fetch(`${baseUrl}/api/v1${path}`, {
    method: "POST",
    headers,
    body: form,
  });
  const text = await response.text();
  check();
  if (!response.ok) {
    throw toApiError(response.status, text);
  }
  return JSON.parse(text) as T;
}

export function uploadAvatar(file: File, fields: Record<string, string> = {}): Promise<User> {
  return postForm<User>("/users/@me/avatar", fields, file);
}

export function removeAvatar(): Promise<User> {
  return request<User>("DELETE", "/users/@me/avatar");
}

export function uploadBanner(file: File, fields: Record<string, string> = {}): Promise<User> {
  return postForm<User>("/users/@me/banner", fields, file);
}

export function removeBanner(): Promise<User> {
  return request<User>("DELETE", "/users/@me/banner");
}

export function uploadGuildArtwork(guildId: Id, kind: GuildArtwork, file: File): Promise<Guild> {
  return postForm<Guild>(`/guilds/${idSegment(guildId)}/${kind}`, {}, file);
}

export function removeGuildArtwork(guildId: Id, kind: GuildArtwork): Promise<Guild> {
  return request<Guild>("DELETE", `/guilds/${idSegment(guildId)}/${kind}`);
}

export function uploadGuildEmoji(guildId: Id, name: string, file: File): Promise<CustomEmoji> {
  return postForm<CustomEmoji>(`/guilds/${idSegment(guildId)}/emojis`, { name }, file);
}

export function deleteGuildEmoji(guildId: Id, emojiId: Id): Promise<void> {
  return request<void>("DELETE", `/guilds/${idSegment(guildId)}/emojis/${idSegment(emojiId)}`);
}

export function myGuildProfile(guildId: Id): Promise<GuildMemberProfile> {
  return request<GuildMemberProfile>("GET", `/guilds/${idSegment(guildId)}/members/@me`);
}

export function updateGuildProfile(
  guildId: Id,
  patch: GuildProfilePatch,
): Promise<GuildMemberProfile> {
  return request<GuildMemberProfile>("PATCH", `/guilds/${idSegment(guildId)}/members/@me`, patch);
}

export function uploadGuildAvatar(
  guildId: Id,
  file: File,
  fields: Record<string, string> = {},
): Promise<GuildMemberProfile> {
  return postForm<GuildMemberProfile>(`/guilds/${idSegment(guildId)}/members/@me/avatar`, fields, file);
}

export function removeGuildAvatar(guildId: Id): Promise<GuildMemberProfile> {
  return request<GuildMemberProfile>("DELETE", `/guilds/${idSegment(guildId)}/members/@me/avatar`);
}

export function adminOverview(): Promise<AdminOverview> {
  return request<AdminOverview>("GET", "/admin/overview");
}

export function adminSettings(): Promise<InstanceSettings> {
  return request<InstanceSettings>("GET", "/admin/settings");
}

export function updateAdminSettings(patch: InstanceSettingsPatch): Promise<InstanceSettings> {
  return request<InstanceSettings>("PATCH", "/admin/settings", patch);
}

export async function updatePrivacyPolicy(policy: string): Promise<InstancePrivacy> {
  return readPrivacy(await request<unknown>("PUT", "/admin/privacy", { policy }));
}

export function listAdminInvites(): Promise<InstanceInvite[]> {
  return request<InstanceInvite[]>("GET", "/admin/invites");
}

export function listAdminUsers(
  options: { query?: string; limit?: number; offset?: number } = {},
): Promise<AdminUser[]> {
  const query = new URLSearchParams();
  const search = options.query?.trim() ?? "";
  if (search !== "") {
    query.set("query", search);
  }
  if (options.limit !== undefined) {
    query.set("limit", String(options.limit));
  }
  if (options.offset !== undefined && options.offset > 0) {
    query.set("offset", String(options.offset));
  }
  const encoded = query.toString();
  const suffix = encoded === "" ? "" : `?${encoded}`;
  return request<AdminUser[]>("GET", `/admin/users${suffix}`);
}

export function listAdminGuilds(): Promise<AdminGuild[]> {
  return request<AdminGuild[]>("GET", "/admin/guilds");
}

export function listAdminReports(status: ReportStatus | null): Promise<Report[]> {
  return request<Report[]>("GET", `/admin/reports${statusQuery(status)}`);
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
  return arriving(request<SearchResults>("GET", `/guilds/${idSegment(guildId)}/search?${query}`));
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

export function setMemberRole(
  guildId: Id,
  userId: Id,
  roleId: Id,
  assigned: boolean,
): Promise<void> {
  const member = `/guilds/${idSegment(guildId)}/members/${idSegment(userId)}`;
  return request<void>(assigned ? "PUT" : "DELETE", `${member}/roles/${idSegment(roleId)}`);
}

export function editMessage(
  channelId: Id,
  messageId: Id,
  content: string,
): Promise<Message | undefined> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<Message | undefined>("PATCH", path, { content });
}

export function bulkDeleteMessages(channelId: Id, messageIds: Id[]): Promise<BulkDeleteResult> {
  const path = `/channels/${idSegment(channelId)}/messages/bulk-delete`;
  return request<BulkDeleteResult>("POST", path, { messages: messageIds.map(idSegment) });
}

export function suppressEmbeds(channelId: Id, messageId: Id): Promise<Message | undefined> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<Message | undefined>("PATCH", path, { suppress_embeds: true });
}

export function playSoundboard(play: SoundboardPlay): Promise<SoundboardEvent> {
  const body = "sound_id" in play ? { sound_id: idSegment(play.sound_id) } : { builtin: play.builtin };
  return request<SoundboardEvent>("POST", "/voice/soundboard", body);
}

export function suppressDmEmbeds(dmId: Id, messageId: Id): Promise<DmMessage | undefined> {
  const path = `/dms/${idSegment(dmId)}/messages/${idSegment(messageId)}`;
  return request<DmMessage | undefined>("PATCH", path, { suppress_embeds: true });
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

export function listAttachments(channelId: Id, messageId: Id): Promise<Attachment[]> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}/attachments`;
  return request<Attachment[]>("GET", path);
}

export function setPinned(channelId: Id, messageId: Id, pinned: boolean): Promise<void> {
  const path = `/channels/${idSegment(channelId)}/pins/${idSegment(messageId)}`;
  return request<void>(pinned ? "PUT" : "DELETE", path);
}

export function resetAdminUserPassword(userId: Id, newPassword: string): Promise<RevokedSessions> {
  return request<RevokedSessions>("POST", `/admin/users/${idSegment(userId)}/password`, {
    new_password: newPassword,
  });
}

export function deleteMessage(channelId: Id, messageId: Id): Promise<void> {
  const path = `/channels/${idSegment(channelId)}/messages/${idSegment(messageId)}`;
  return request<void>("DELETE", path);
}

export function listReactionUsers(
  channelId: Id,
  messageId: Id,
  emoji: string,
  burst = false,
): Promise<ReactionUsers> {
  return request<ReactionUsers>("GET", reactionPath(channelId, messageId, emoji, burst));
}

export function regenerateBackupCodes(password: string, code: string): Promise<TotpBackupCodes> {
  return request<TotpBackupCodes>("POST", "/auth/totp/backup-codes", { password, code });
}

export function revokeAdminUserSessions(userId: Id): Promise<RevokedSessions> {
  return request<RevokedSessions>("POST", `/admin/users/${idSegment(userId)}/revoke-sessions`);
}

export function updateAdminUser(userId: Id, patch: AdminUserPatch): Promise<AdminUser> {
  return request<AdminUser>("PATCH", `/admin/users/${idSegment(userId)}`, patch);
}

export function disableTotp(password: string, code: string): Promise<TotpStatus> {
  return request<TotpStatus>("POST", "/auth/totp/disable", { password, code });
}

export function revokeSession(sessionId: Id): Promise<RevokedSessions> {
  return request<RevokedSessions>("DELETE", `/auth/sessions/${idSegment(sessionId)}`);
}

export function revokeAdminInvite(code: string): Promise<void> {
  return request<void>("DELETE", `/admin/invites/${encodeURIComponent(code)}`);
}

export function declineDmCall(dmId: Id): Promise<unknown> {
  return request<unknown>("POST", `/dms/${idSegment(dmId)}/call/decline`, {});
}

export function setupTotp(password: string): Promise<TotpSetup> {
  return request<TotpSetup>("POST", "/auth/totp/setup", { password });
}

export function deleteAdminGuild(guildId: Id): Promise<void> {
  return request<void>("DELETE", `/admin/guilds/${idSegment(guildId)}`);
}

export function enableTotp(code: string): Promise<TotpEnabled> {
  return request<TotpEnabled>("POST", "/auth/totp/enable", { code });
}

export function ringDmCall(dmId: Id): Promise<unknown> {
  return request<unknown>("POST", `/dms/${idSegment(dmId)}/call/ring`, {});
}

export function revokeOtherSessions(): Promise<RevokedSessions> {
  return request<RevokedSessions>("DELETE", "/auth/sessions");
}

export function backupInstance(): Promise<BackupReport> {
  return request<BackupReport>("POST", "/admin/backup");
}

export function purgeInstance(): Promise<PurgeReport> {
  return request<PurgeReport>("POST", "/admin/purge");
}

export async function elevate(): Promise<boolean> {
  return (await hooks.sudo?.()) ?? false;
}
