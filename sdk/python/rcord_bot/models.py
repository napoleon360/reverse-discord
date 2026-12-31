from __future__ import annotations

from typing import Any, Literal, NotRequired, TypedDict

Snowflake = str
JsonObject = dict[str, Any]

ChannelKind = Literal["text", "voice", "category", "forum", "stage", "media"]
ButtonStyle = Literal["primary", "secondary", "success", "danger", "link"]
InteractionContext = Literal["guild", "bot_dm", "private_channel"]

IntegrationType = Literal["guild_install", "user_install"]
EntitySelectType = Literal["user_select", "role_select", "mentionable_select", "channel_select"]
TextInputStyle = Literal["short", "paragraph"]
OverwriteTarget = Literal["role", "member"]
VoiceMode = Literal["sfu", "p2p"]
CommandOptionType = Literal[
    "string",
    "integer",
    "boolean",
    "user",
    "channel",
    "role",
    "number",
    "mentionable",
    "subcommand",
    "subcommand_group",
]
InteractionKind = Literal["command", "component", "modal_submit", "autocomplete", "user_command", "message_command"]
CommandTypeValue = Literal[1, 2, 3]


class ProfileTheme(TypedDict):
    primary: int
    accent: int


NameFont = Literal["default", "mono", "serif", "condensed", "rounded"]


class DisplayNameStyle(TypedDict):
    font: NameFont
    color: NotRequired[int]
    gradient: NotRequired[int]


class CustomDecoration(TypedDict):
    id: Snowflake
    url: str
    still_url: str
    animated: bool


class ActiveTag(TypedDict):
    guild_id: Snowflake
    text: str
    badge: str
    color: int


class UserCosmetics(TypedDict):
    theme: NotRequired[ProfileTheme]
    avatar_decoration: NotRequired[str]
    profile_effect: NotRequired[str]
    nameplate: NotRequired[str]
    profile_frame: NotRequired[str]
    display_name_style: NotRequired[DisplayNameStyle]
    custom_decoration: NotRequired[CustomDecoration]
    tag: NotRequired[ActiveTag]


class User(TypedDict):
    id: Snowflake
    username: str
    display_name: NotRequired[str | None]
    avatar_url: NotRequired[str | None]
    banner_url: NotRequired[str | None]
    bio: NotRequired[str | None]
    custom_status: NotRequired[str | None]
    bot: NotRequired[bool]
    system: NotRequired[bool]
    official: NotRequired[bool]
    cosmetics: NotRequired[UserCosmetics]


class Guild(TypedDict):
    id: Snowflake
    name: str
    owner_id: Snowflake
    icon_url: NotRequired[str | None]
    banner_url: NotRequired[str | None]
    summaries_enabled: NotRequired[bool]


class Channel(TypedDict):
    id: Snowflake
    guild_id: Snowflake
    name: str
    kind: ChannelKind
    parent_id: Snowflake | None
    position: int
    topic: NotRequired[str]
    slowmode_secs: NotRequired[int]
    user_limit: NotRequired[int]
    voice_status: NotRequired[str]
    is_temp_voice_generator: NotRequired[bool]
    is_announcement: NotRequired[bool]
    summaries_disabled: NotRequired[bool]
    voice_encrypted: NotRequired[bool]
    nsfw: NotRequired[bool]
    adult_until: NotRequired[Snowflake]
    public_web: NotRequired[bool]
    permission_overwrites: NotRequired[list[PermissionOverwrite]]


class PermissionOverwrite(TypedDict):
    id: Snowflake
    type: Literal[0, 1]
    allow: int
    deny: int


class ChannelPermissionOverwrite(TypedDict):
    id: Snowflake
    type: OverwriteTarget
    allow: int
    deny: int


RoleStyle = Literal["solid", "gradient", "holographic"]


class Role(TypedDict):
    id: Snowflake
    guild_id: Snowflake
    name: str
    permissions: int
    position: int
    color: NotRequired[int]
    color_secondary: NotRequired[int]
    style: NotRequired[RoleStyle]
    hoist: NotRequired[bool]
    mentionable: NotRequired[bool]


class EmbedField(TypedDict):
    name: str
    value: str
    inline: NotRequired[bool]


class EmbedFooter(TypedDict):
    text: str
    icon_url: NotRequired[str]


class EmbedAuthor(TypedDict):
    name: str
    url: NotRequired[str]
    icon_url: NotRequired[str]


class EmbedMedia(TypedDict):
    url: str


class RichEmbed(TypedDict, total=False):
    title: str
    description: str
    url: str
    color: int
    fields: list[EmbedField]
    footer: EmbedFooter
    thumbnail: EmbedMedia
    image: EmbedMedia
    author: EmbedAuthor
    timestamp: int


class SelectOption(TypedDict):
    label: str
    value: str
    description: NotRequired[str]
    emoji: NotRequired[str]
    default: NotRequired[bool]


class TextInputSpec(TypedDict):
    custom_id: str
    label: str
    style: NotRequired[TextInputStyle]
    placeholder: NotRequired[str]
    value: NotRequired[str]
    required: NotRequired[bool]
    min_length: NotRequired[int]
    max_length: NotRequired[int]


class ModalSpec(TypedDict):
    custom_id: str
    title: str
    components: list[TextInputSpec]


class ModalValue(TypedDict):
    custom_id: str
    value: str


class ActionRow(TypedDict):
    type: NotRequired[Literal["action_row"]]
    components: list[JsonObject]


class MediaReference(TypedDict):
    url: str


class MediaItem(TypedDict):
    media: MediaReference
    description: NotRequired[str]
    spoiler: NotRequired[bool]


class TextDisplayComponent(TypedDict):
    type: Literal["text_display"]
    content: str


class ThumbnailComponent(TypedDict):
    type: Literal["thumbnail"]
    media: MediaReference
    description: NotRequired[str]
    spoiler: NotRequired[bool]


class SectionComponent(TypedDict):
    type: Literal["section"]
    components: list[TextDisplayComponent]
    accessory: ThumbnailComponent | JsonObject


class MediaGalleryComponent(TypedDict):
    type: Literal["media_gallery"]
    items: list[MediaItem]


class FileComponent(TypedDict):
    type: Literal["file"]
    file: MediaReference
    spoiler: NotRequired[bool]


SeparatorSpacing = Literal["small", "large"]


class SeparatorComponent(TypedDict):
    type: Literal["separator"]
    divider: NotRequired[bool]
    spacing: NotRequired[SeparatorSpacing]


ContainerChild = ActionRow | TextDisplayComponent | SectionComponent | MediaGalleryComponent | FileComponent | SeparatorComponent


class ContainerComponent(TypedDict):
    type: Literal["container"]
    accent_color: NotRequired[int]
    spoiler: NotRequired[bool]
    components: list[ContainerChild]


LayoutComponent = ContainerChild | ContainerComponent


class MessageInteraction(TypedDict):
    id: Snowflake
    name: str
    user_id: Snowflake
    deferred: NotRequired[bool]
    context_menu: NotRequired[bool]
    personal: NotRequired[bool]


class AppMessage(TypedDict, total=False):
    application_id: Snowflake
    webhook_id: Snowflake
    automation_id: Snowflake
    author_name: str
    author_avatar_url: str
    embeds: list[RichEmbed]
    components: list[ActionRow]
    layout: list[LayoutComponent]
    interaction: MessageInteraction
    ephemeral: bool


class ReactionCountDetails(TypedDict):
    normal: int
    burst: int


class ReactionSummary(TypedDict):
    emoji: str
    count: int
    count_details: NotRequired[ReactionCountDetails]
    me: NotRequired[bool]
    me_burst: NotRequired[bool]


class ReactionUsers(TypedDict):
    emoji: str
    count: int
    users: list[User]
    burst: NotRequired[bool]


class Attachment(TypedDict):
    id: Snowflake
    filename: str
    content_type: NotRequired[str | None]
    size: NotRequired[int]
    url: NotRequired[str]
    spoiler: NotRequired[bool]
    sensitive: NotRequired[bool]
    description: NotRequired[str | None]


class AttachmentRef(TypedDict):
    id: int | Snowflake
    filename: NotRequired[str]
    description: NotRequired[str]
    spoiler: NotRequired[bool]


class Message(TypedDict):
    id: Snowflake
    channel_id: Snowflake
    author_id: Snowflake
    content: str
    flags: NotRequired[int]
    attachments: NotRequired[list[Attachment]]
    guild_id: NotRequired[Snowflake]
    edited: NotRequired[bool]
    reply_to: NotRequired[Snowflake | None]
    pinned: NotRequired[bool]
    reactions: NotRequired[list[ReactionSummary]]
    mentions: NotRequired[list[User]]
    mention_roles: NotRequired[list[Snowflake]]
    mention_everyone: NotRequired[bool]
    thread_id: NotRequired[Snowflake]
    silent: NotRequired[bool]
    spoiler: NotRequired[bool]
    author_bot: NotRequired[bool]
    app: NotRequired[AppMessage]


class CommandChoice(TypedDict):
    name: str
    value: str | int | float


class CommandOption(TypedDict):
    name: str
    description: str
    type: CommandOptionType
    required: NotRequired[bool]
    choices: NotRequired[list[CommandChoice]]
    options: NotRequired[list[CommandOption]]
    min_value: NotRequired[int | float]
    max_value: NotRequired[int | float]
    min_length: NotRequired[int]
    max_length: NotRequired[int]
    autocomplete: NotRequired[bool]


class CommandSpec(TypedDict):
    name: str
    description: str
    options: NotRequired[list[CommandOption]]
    type: NotRequired[CommandTypeValue]
    default_member_permissions: NotRequired[int | None]
    contexts: NotRequired[list[InteractionContext]]
    integration_types: NotRequired[list[IntegrationType]]


class ApplicationCommand(TypedDict):
    id: Snowflake
    application_id: Snowflake
    name: str
    description: str
    options: NotRequired[list[CommandOption]]
    guild_id: NotRequired[Snowflake | None]
    type: NotRequired[CommandTypeValue]
    default_member_permissions: NotRequired[int | None]
    contexts: NotRequired[list[InteractionContext]]
    integration_types: NotRequired[list[IntegrationType]]


class ResolvedMember(TypedDict):
    role_ids: list[Snowflake]
    permissions: int
    nick: NotRequired[str]
    timed_out_until: NotRequired[int]


class TargetMember(TypedDict):
    user: User
    role_ids: list[Snowflake]
    permissions: int
    nick: NotRequired[str]
    timed_out_until: NotRequired[int]


class ResolvedData(TypedDict, total=False):
    users: dict[Snowflake, User]
    members: dict[Snowflake, ResolvedMember]
    messages: dict[Snowflake, Message]


class ResolvedOption(TypedDict):
    name: str
    type: CommandOptionType
    value: str | int | float | bool | None
    options: NotRequired[list[ResolvedOption]]
    focused: NotRequired[bool]


class OfficialAi(TypedDict):
    enabled: bool
    endpoint: NotRequired[str | None]
    model: NotRequired[str | None]
    place: NotRequired[Literal["machine", "network", "external"]]
    ai_pause: NotRequired[Literal["awaiting_admin", "unverified"]]


class GuildCounts(TypedDict):
    member_count: int
    online_count: int


class GuildMemberDetail(TypedDict):
    user: User
    role_ids: list[Snowflake]
    nick: NotRequired[str]
    timed_out_until: NotRequired[int]


class GuildMemberProfile(TypedDict):
    guild_id: Snowflake
    user_id: Snowflake
    nick: NotRequired[str | None]
    avatar_url: NotRequired[str | None]
    bio: NotRequired[str | None]
    accent_color: NotRequired[int | None]
    theme: NotRequired[ProfileTheme]
    avatar_decoration: NotRequired[str]
    profile_effect: NotRequired[str]


class MemberUpdate(TypedDict):
    guild_id: Snowflake
    user_id: Snowflake
    role_ids: list[Snowflake]
    communication_disabled_until: NotRequired[int]


class MemberRoles(TypedDict):
    user_id: Snowflake
    role_ids: list[Snowflake]


class MemberTimeout(TypedDict):
    user_id: Snowflake
    communication_disabled_until: int


class GuildBan(TypedDict):
    guild_id: Snowflake
    user: User
    moderator_id: Snowflake | None
    reason: str | None
    created_at: int


class ChannelOverwrite(TypedDict):
    channel_id: Snowflake
    target_id: Snowflake
    target_kind: OverwriteTarget
    allow: int
    deny: int


class ChannelPermissions(TypedDict):
    channel_id: Snowflake
    permissions: int


class Thread(TypedDict):
    id: Snowflake
    guild_id: Snowflake
    parent_channel_id: Snowflake
    creator_id: Snowflake
    name: str
    created_at: int
    starter_message_id: NotRequired[Snowflake | None]
    archived: NotRequired[bool]
    message_count: NotRequired[int]
    last_message_id: NotRequired[Snowflake | None]


class Webhook(TypedDict):
    id: Snowflake
    guild_id: Snowflake
    channel_id: Snowflake
    name: str
    created_at: int
    avatar_url: NotRequired[str | None]
    created_by: NotRequired[Snowflake | None]
    token: NotRequired[str]
    url: NotRequired[str]


class Invite(TypedDict):
    code: str
    guild_id: Snowflake


class InviteInfo(TypedDict):
    code: str
    guild_id: Snowflake
    inviter_id: Snowflake
    max_uses: int | None
    uses: int
    expires_at: int | None
    created_at: int


class AuditLogEntry(TypedDict):
    id: Snowflake
    guild_id: Snowflake
    actor_id: Snowflake | None
    target_id: Snowflake | None
    action_type: str
    changes: Any
    reason: str | None
    created_at: int


class AuditLogPage(TypedDict):
    entries: list[AuditLogEntry]
    users: list[User]


class AuditLogItem(TypedDict):
    id: Snowflake
    guild_id: Snowflake
    actor_id: Snowflake | None
    target_id: Snowflake | None
    action_type: str
    changes: Any
    reason: str | None
    created_at: int
    actor: User | None


class DmChannel(TypedDict):
    id: Snowflake
    is_group: bool
    name: str | None
    recipients: list[User]
    owner_id: NotRequired[Snowflake | None]
    icon_url: NotRequired[str | None]


class DmMessage(TypedDict):
    id: Snowflake
    dm_id: Snowflake
    author_id: Snowflake
    content: str
    flags: NotRequired[int]
    edited: NotRequired[bool]
    reply_to: NotRequired[Snowflake | None]
    attachments: NotRequired[list[Attachment]]
    app: NotRequired[AppMessage]
    group_event: NotRequired[Literal["leave"]]


class BulkDeleteResult(TypedDict):
    ids: list[Snowflake]
    channel_id: Snowflake
    guild_id: Snowflake


class VoiceState(TypedDict):
    guild_id: Snowflake | None
    channel_id: Snowflake | None
    user_id: Snowflake
    dm_id: NotRequired[Snowflake]
    self_mute: NotRequired[bool]
    self_deaf: NotRequired[bool]
    server_mute: NotRequired[bool]
    server_deaf: NotRequired[bool]
    bot: NotRequired[bool]
    encrypted: NotRequired[bool]


class VoiceServerUpdate(TypedDict):
    guild_id: Snowflake
    channel_id: Snowflake
    endpoint: str
    ticket: str
    expires_in_secs: int
    mode: VoiceMode
    frame_ms: int
    packet_max_bytes: int
    frames_per_second: int
    encrypted: NotRequired[bool]


class VoiceStateRefused(TypedDict):
    code: int
    message: str
    guild_id: NotRequired[Snowflake | None]
    channel_id: NotRequired[Snowflake | None]


class ApplicationInfo(TypedDict):
    id: Snowflake
    intents: int
    sessions: NotRequired[int]


class ReadyPayload(TypedDict):
    session_id: str
    user: User
    guilds: list[Guild]
    resume_gateway_url: NotRequired[str]
    channels: NotRequired[list[Channel]]
    voice_states: NotRequired[list[VoiceState]]
    application: NotRequired[ApplicationInfo]
    shard: NotRequired[list[int]]


class SessionStartLimit(TypedDict):
    total: int
    remaining: int
    reset_after: int
    max_concurrency: int


class GatewayBot(TypedDict):
    url: str
    shards: int
    session_start_limit: SessionStartLimit


class GuildCreatePayload(TypedDict):
    guild: Guild
    channels: NotRequired[list[Channel]]
    voice_states: NotRequired[list[VoiceState]]


class MemberAddPayload(TypedDict):
    guild_id: Snowflake
    user: User
    status: NotRequired[str]


class MemberRemovePayload(TypedDict):
    guild_id: Snowflake
    user_id: Snowflake


class ChannelDeletePayload(TypedDict):
    id: Snowflake
    guild_id: Snowflake


class RoleDeletePayload(TypedDict):
    guild_id: Snowflake
    role_id: Snowflake


class CreateMessage(TypedDict, total=False):
    content: str
    embeds: list[JsonObject]
    components: list[JsonObject]
    flags: int
    reply_to: Snowflake
    silent: bool
    ttl_secs: int
    mention_replied_user: bool
    public_web: bool
    attachments: list[AttachmentRef]


class EditMessage(TypedDict, total=False):
    content: str
    embeds: list[JsonObject]
    components: list[JsonObject]
    flags: int
    suppress_embeds: bool
    attachments: list[AttachmentRef]


class WebhookMessage(TypedDict, total=False):
    content: str
    username: str
    avatar_url: str
    embeds: list[JsonObject]
    components: list[JsonObject]
    flags: int


PresenceStatus = Literal["online", "idle", "dnd", "offline"]
ActivityKind = Literal["playing", "listening", "watching", "streaming", "custom"]


class Activity(TypedDict):
    kind: ActivityKind
    name: str
    details: NotRequired[str]
    state: NotRequired[str]
    started_at: NotRequired[int]
    ends_at: NotRequired[int]
    app_icon_hint: NotRequired[str]


class MemberActivities(TypedDict):
    activities: list[Activity]


class CustomStatus(TypedDict, total=False):
    text: str
    emoji: str
    expires_at: int


class PresenceUpdate(TypedDict, total=False):
    status: PresenceStatus
    custom_status: CustomStatus | None
    activities: list[Activity]
    activities_in_guilds: bool


class InteractionPayload(TypedDict):
    id: Snowflake
    token: str
    application_id: Snowflake
    guild_id: NotRequired[Snowflake]
    context: NotRequired[InteractionContext]
    integration_type: NotRequired[IntegrationType]
    locale: NotRequired[str]
    dm_id: NotRequired[Snowflake]
    channel_id: Snowflake
    user: User
    data: JsonObject
    message: NotRequired[Message]
    app_permissions: NotRequired[int]
