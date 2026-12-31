from __future__ import annotations


class ErrorCodes:
    BAD_REQUEST = 40000
    UNAUTHORIZED = 40001
    FORBIDDEN = 40003
    NOT_FOUND = 40004
    MFA_REQUIRED = 40011
    MFA_INVALID = 40012
    PAYLOAD_TOO_LARGE = 40013
    RATE_LIMITED = 40029
    SLOWMODE = 40031
    VOICE_CHANNEL_FULL = 40032
    THREAD_ARCHIVED = 40033
    AUTOMOD_BLOCKED = 40034
    TIMED_OUT = 40035
    FORUM_POST_LOCKED = 40036
    E2EE_PLAINTEXT_REFUSED = 40037
    E2EE_KEY = 40038
    APPLICATION_LIMIT = 40040
    APPLICATION_OFFLINE = 40041
    APP_ONLY = 40044
    APP_CHANNEL_REFUSED = 40045
    MEDIA_URL_REFUSED = 40046
    COMMAND_LIMIT = 40047
    BOT_PEER_REFUSED = 40048
    INTERACTION_ANSWERED = 40049
    AUTOMATION_LIMIT = 40050
    AUTOMATION_ROLE_REFUSED = 40051
    AUTOMATION_COMMAND_TAKEN = 40052
    AUTOMATION_COOLDOWN = 40053
    SYSTEM_ACCOUNT_LOCKED = 40054
    SYSTEM_DM_READ_ONLY = 40055
    RESERVED_NAME = 40056
    ADMIN_2FA_REQUIRED = 40057
    SUDO_REQUIRED = 40058
    ADMIN_NOT_ALLOWED = 40059
    PRIVILEGED_FIELD = 40060
    INVALID_CREDENTIALS = 40061
    WEAK_PASSWORD = 40062
    STORAGE_QUOTA = 40063
    LOGIN_LOCKED = 40064
    REGISTRATION_LOCKED = 40065
    ORIGIN_REFUSED = 40066
    REFRESH_REFUSED = 40067
    DISCOVERY_NOT_PUBLIC = 40068
    STAGE_LISTENER = 40070
    TEMPLATE_INVALID = 40071
    FEED_URL_REFUSED = 40072
    FEED_LIMIT = 40073
    FEED_UNREADABLE = 40074
    PUSH_ENDPOINT_REFUSED = 40075
    PUSH_KEY_REFUSED = 40076
    FORWARD_SEALED = 40077
    STICKER_UNUSABLE = 40078
    SCREENING_REQUIRED = 40079
    ANNOUNCEMENT_ONLY = 40080
    ALREADY_PUBLISHED = 40081
    FOLLOW_LIMIT = 40082
    STREAM_PREVIEW_NOT_STREAMING = 40083
    VOICE_INVITE_REFUSED = 40084
    KEYBIND_CONFLICT = 40085
    STREAM_REQUEST_REFUSED = 40086
    BOT_VOICE_REFUSED = 40087
    BOT_VOICE_CROWDED = 40088
    FOLLOWUP_LIMIT = 40089
    MODAL_INVALID = 40090
    CONNECTIONS_LIMIT = 40091
    DOMAIN_INVALID = 40092
    DOMAIN_UNVERIFIED = 40093
    DOMAIN_REFUSED = 40094
    CONNECTION_REVOKED = 40095
    DOMAIN_CHALLENGE_MISSING = 40096
    MANAGED_ROLE = 40097
    ANIMATION_TOO_LARGE = 40098
    IMAGE_TOO_LARGE = 40099
    IMAGE_UNREADABLE = 40100
    INVITES_PAUSED = 40101
    NEWCOMER_HOLD = 40102
    ONBOARDING_ROLE_REFUSED = 40103
    GIF_LIBRARY_CLOSED = 40104
    CONTEXT_COMMAND_LIMIT = 40105
    BOT_DM_NO_SHARED_GUILD = 40106
    BOT_DM_BLOCKED = 40107
    BOT_DM_CLOSED = 40108
    EMBED_FILE_TYPE = 40109
    FILES_LIMIT = 40110
    EPHEMERAL_FILES = 40111
    OVERWRITE_NOT_HELD = 40112
    OVERWRITE_MANAGE_ROLES = 40113
    OVERWRITE_ROLE_ABOVE = 40114
    ACTIVITY_CHANNEL_BUSY = 40115
    ACTIVITY_FULL = 40116
    ACTIVITY_NOT_IN_VOICE = 40117
    ACTIVITY_UNAVAILABLE = 40118
    ACTIVITY_ENTRY_URL_REFUSED = 40119
    ACTIVITY_LIMIT = 40120
    ACTIVITY_CODE_REFUSED = 40121
    ACTIVITY_GAME_IN_PROGRESS = 40122
    USERNAME_COOLDOWN = 40123
    INVALID_LINK = 40124
    EMAIL_DISABLED = 40125
    PASSKEY_LIMIT = 40126
    PASSKEY_REFUSED = 40127
    PASSKEY_CLONED = 40128
    QR_LOGIN_EXPIRED = 40129
    INVALID_EMAIL = 40130
    HANDLE_INVALID = 40131
    HANDLE_UNRESOLVED = 40132
    CLAIM_INVALID = 40133
    SCHEDULED_LIMIT = 40134
    SCHEDULED_WINDOW = 40135
    SCHEDULED_SECRET = 40136
    SCHEDULED_SETTLED = 40137
    MEDIA_REQUIRED = 40138
    FORUM_TAG_REQUIRED = 40139
    SUPER_REACTION_LIMIT = 40140
    SUPER_REACTIONS_UNAVAILABLE = 40141
    SUMMARIES_SECRET = 40142
    SUMMARIES_UNAVAILABLE = 40143
    CHESS_REVIEW_UNAVAILABLE = 40144
    CHESS_REVIEW_QUEUE_FULL = 40145
    CHESS_REVIEW_PERSONAL_FULL = 40146
    CHESS_REVIEW_ENGINE_MISSING = 40147
    UPLOAD_SESSION_LIMIT = 40148
    UPLOAD_CHUNK_CONFLICT = 40149
    UPLOAD_DIGEST_MISMATCH = 40150
    UPLOAD_INCOMPLETE = 40151
    E2EE_DEVICE = 40152
    MOD_ARCHIVE_REFUSED = 40153
    MARKETPLACE_CLOSED = 40154
    MOD_QUOTA = 40155
    MOD_CONFLICT = 40156
    MOD_REVOKED = 40157
    MOD_TEXT = 40158
    VOICE_SEAT_ENDED = 40159
    MESSAGE_REQUEST_LIMIT = 40160
    MESSAGE_REQUEST_WAITING = 40161
    VOICE_ENCRYPTION_REQUIRED = 40162
    VOICE_ENCRYPTED_FULL = 40163
    REMINDER_NOTE_ON_A_SECRET = 40164
    VOICE_MEMBER_AWAY = 40165
    VOICE_ENTRY_ENDED = 40166
    LOOKALIKE_NAME = 40167
    MIXED_ALPHABETS = 40168
    AGE_CONFIRMATION = 40169
    PROTECTED_ACCOUNT = 40170
    PROTECTION_LOCKED = 40171
    FAMILY_CODE_INVALID = 40172
    FAMILY_REFUSED = 40173
    APPLICATION_REQUIRED = 40174
    APPLICATION_COOLDOWN = 40175
    APPLICATIONS_FULL = 40176
    APPLICATION_SETTLED = 40177
    APPLICANT_UNAVAILABLE = 40178
    VANITY_TAKEN = 40179
    VANITY_RESERVED = 40180
    GUIDE_UNFINISHED = 40181
    VANITY_HOARDING = 40182
    SETTINGS_CHANGED = 40183
    BOOST_ACCOUNT_AGE = 40184
    BOOST_NONE_LEFT = 40185
    PUBLIC_WEB_OFF = 40186
    PUBLIC_WEB_PRIVATE = 40187
    PUBLIC_NAME_SHELTERED = 40188
    AI_EXTERNAL = 40189
    AUTOMOD_AI_OFF = 40190
    AUTOMOD_AI_HELD = 40191
    DELETIONS_PACED = 40192
    OAUTH_REDIRECT_REFUSED = 40193
    OAUTH_ACCOUNT_CHANGED = 40194
    OAUTH_GRANTS_FULL = 40195
    PERSONAL_ANSWER_REFUSED = 40196
    PERSONAL_INSTALL_REFUSED = 40197
    PERSONAL_APPS_FULL = 40198
    PERSONAL_CONTROLS = 40199
    LAYOUT_INVALID = 40200
    LAYOUT_MEDIA_REFUSED = 40201
    LAYOUT_LOCKED = 40202
    WRONG_SHARD = 40203
    INTERNAL = 50000
    UNAVAILABLE = 50003
    HASHING_BUSY = 50004
    VOICE_RIGHTS_UNREADABLE = 50005


ERROR_EXPLANATIONS: dict[int, str] = {
    40000: "the request is malformed or breaks a server rule",
    40001: "the token is missing, revoked or invalid",
    40003: "the bot lacks a permission needed for this action",
    40004: "the resource does not exist or the bot cannot see it",
    40011: "this action needs a second factor",
    40012: "the second factor code is wrong",
    40013: "the request body or file is larger than the instance allows",
    40029: "too many requests: wait before retrying",
    40031: "the channel slowmode is active: wait before posting again",
    40032: "the voice channel is full",
    40033: "the thread is archived",
    40034: "AutoMod blocked this message",
    40035: "the bot is timed out in this server",
    40036: "the forum post is locked",
    40037: "an encrypted conversation refuses plaintext messages",
    40038: "the end-to-end encryption key is missing or invalid",
    40040: "the owner reached the application limit",
    40041: "the application is offline: its bot is not connected to the gateway",
    40044: "only an application can use this field",
    40045: "the application cannot post in this channel",
    40046: "an embed media URL is not an instance media or a public https:// link",
    40047: "an application registers at most 50 slash commands",
    40048: "a member cannot write to a bot in a direct message, nor a bot to another bot",
    40049: "the interaction has already been answered",
    40050: "the server reached its automation limit",
    40051: "an automation cannot hand out this role",
    40052: "another automation already owns this command",
    40053: "the automation is cooling down",
    40054: "the system account is locked",
    40055: "the system conversation is read only",
    40056: "this name is reserved",
    40057: "the instance administrator must enable two-factor authentication first",
    40058: "this action needs a recent password confirmation",
    40059: "the instance administrator cannot do this",
    40060: "this field is reserved to the server",
    40061: "the credentials are wrong",
    40062: "the password is too weak",
    40063: "the storage quota is reached",
    40064: "too many failed logins: the account is locked for a while",
    40065: "registrations are closed",
    40066: "the request origin is refused",
    40067: "the refresh token is refused",
    40068: "the server is not public",
    40070: "a stage listener cannot speak",
    40071: "the server template is invalid",
    40072: "the feed URL is refused",
    40073: "the channel reached its feed limit",
    40074: "the feed cannot be read",
    40075: "the push endpoint is refused",
    40076: "the push key is refused",
    40077: "a message of an encrypted conversation cannot be forwarded",
    40078: "this sticker cannot be used here",
    40079: "the member must accept the server rules first",
    40080: "only announcements can be published from this channel",
    40081: "the message is already published",
    40082: "the channel reached its follow limit",
    40083: "the member is not streaming",
    40084: "the voice invitation is refused",
    40085: "the keybind conflicts with another one",
    40086: "the stream request is refused",
    40087: "the bot cannot join this voice channel (VIEW_CHANNEL, CONNECT and SPEAK are needed)",
    40088: "too many bots are in voice (per channel, per owner or RCORD_BOT_VOICE_MAX on the instance)",
    40089: "an interaction takes at most 10 follow-up messages",
    40090: "the modal is invalid",
    40091: "the connection limit is reached",
    40092: "the domain is invalid",
    40093: "the domain is not verified",
    40094: "the domain is refused",
    40095: "the connection was revoked",
    40096: "the domain challenge is missing",
    40097: "a managed role cannot be changed by hand",
    40098: "the animation is too large",
    40099: "the image is too large",
    40100: "the image cannot be read",
    40101: "the server paused its invitations",
    40102: "the member just arrived and is held during a raid lockdown",
    40103: "the onboarding cannot hand out this role",
    40104: "the server GIF library is closed",
    40105: "an application registers at most 5 USER and 5 MESSAGE context menus per scope",
    40106: "the bot shares no server with this member",
    40107: "the member blocked the bot, or the bot blocked the member",
    40108: "the member only accepts direct messages from friends",
    40109: "an attachment:// reference names no image file of this message",
    40110: "a message carries at most 10 files",
    40111: "an ephemeral response cannot carry files",
    40112: "the bot can only grant or deny permissions it holds in this channel, its category or the server",
    40113: "only an administrator can grant or deny Manage Permissions in an overwrite",
    40114: "the role is placed above the highest role of the bot",
    40115: "an activity already runs in this voice channel: only its host or a moderator replaces it",
    40116: "every player seat of this activity is taken",
    40117: "join the voice channel before launching or joining its activity",
    40118: "this activity is unknown, disabled or not approved on this instance",
    40119: "the entry url must be https on a public host name, with no port, credentials or fragment",
    40120: "too many open activities: close one first",
    40121: "the activity code is unknown, expired, already used or issued for another application",
    40122: "a game is in progress: its players keep their seats and its options change from the game lobby",
    40123: "the username was changed recently: the next change date is in next_change_at",
    40124: "this link is invalid, already used or expired",
    40125: "this instance does not send e-mail",
    40126: "an account keeps at most 10 passkeys",
    40127: "the passkey could not be verified",
    40128: "the signature counter of this passkey went backwards; it may have been copied",
    40129: "this QR code expired or was already used",
    40130: "this e-mail address is not valid",
    40131: "the Bluesky handle is not valid",
    40132: "the Bluesky account could not be resolved",
    40133: "the connection code is not valid",
    40134: "too many messages are already scheduled",
    40135: "a scheduled message is sent between one minute and thirty days from now",
    40136: "a message cannot be scheduled in an end-to-end encrypted conversation",
    40137: "this scheduled message was already sent, canceled or is being sent",
    40138: "a post in a media channel needs at least one image or video",
    40139: "this forum asks for at least one tag on each post",
    40140: "the hourly super reaction limit is reached: wait before the next one",
    40141: "super reactions are not available here, and bots cannot send them",
    40142: "secret conversations are never summarized",
    40143: "the instance AI is not available, so conversation summaries cannot be turned on",
    40144: "this game cannot be reviewed: it is not a chess game or its moves were not kept",
    40145: "too many chess reviews are waiting on this instance: retry in a few minutes",
    40146: "you already have 4 chess reviews waiting or running: wait until one of them is done",
    40147: "a deep review needs the chess engine, which is not installed on this instance",
    40148: "you already have 10 uploads in progress: finish or cancel one of them first",
    40149: "this chunk was already received with a different content",
    40150: "the received file does not match its declared SHA-256: the upload was discarded",
    40151: "some chunks of this upload are still missing",
    40152: "the end-to-end device list, prekeys or sending device are invalid or out of date",
    40153: "the mod archive was refused by the validator: see the message for the rule",
    40154: "the marketplace or this mod class is disabled on this instance",
    40155: "your marketplace publication quota is reached",
    40156: "this mod id, version or class conflicts with an existing publication",
    40157: "this mod was revoked by the instance administration",
    40158: "a marketplace text is empty, too long or holds control or direction characters",
    40159: "this voice seat was ended or taken by another device: only a new entry opens another one",
    40160: "this person has to answer or accept the conversation first: three messages at most until then",
    40161: "accept the message request before interacting with this conversation",
    40162: "this call is encrypted and this device cannot encrypt its sound and image",
    40163: "an encrypted call holds 64 people at most",
    40164: "a reminder set in an encrypted conversation holds no note: the server could read it",
    40165: "this member is away from the voice channel for now: move them once they are back",
    40166: "this entry ended before it was confirmed: ask for the voice channel again",
    40167: "this name looks like one already taken",
    40168: "this name mixes alphabets whose letters look alike",
    40169: "this channel is for adults: the account has not confirmed its age",
    40170: "a protected account cannot do this",
    40171: "a linked parent has locked the protection of this account",
    40172: "this family code is not valid",
    40173: "this family link is not possible",
    40174: "this server reviews applications: send one instead of joining",
    40175: "this server refused an application less than a day ago",
    40176: "too many applications are already waiting",
    40177: "this application no longer waits for an answer",
    40178: "this person cannot join the server for now",
    40179: "this address is already taken",
    40180: "this address is reserved",
    40181: "every task of the guide comes first",
    40182: "this server already holds five former addresses",
    40183: "these settings changed since they were read",
    40184: "this account is too recent to boost a server",
    40185: "no boost is available for this server",
    40186: "public pages are off on this instance or on this server",
    40187: "only a text channel that everyone may see, without an age limit, can be public on the web",
    40188: "a protected account always appears as a member",
    40189: "this AI engine sends what it reads to an external service: it must be confirmed first",
    40190: "AutoMod by AI is not available on this instance",
    40191: "the message was held back because the AI of this server does not answer: try again in a moment",
    40192: "too many channels, roles or webhooks deleted in a row in this server: wait before the next one",
    40193: "this return address is not registered for the application, or cannot be",
    40194: "the account that answers is not the account that was shown",
    40195: "this account has already authorized the maximum number of applications",
    40196: "this answer was not delivered: the person who ran the command was told why, the application is not",
    40197: "this application cannot be installed for a person right now",
    40198: "this account already installed 50 applications",
    40199: "only the person who ran this command can use the buttons and menus of its answer",
    40200: "these IS_COMPONENTS_V2 components are not valid: the message says which limit is passed",
    40201: "a component media must be attachment://name of a file of this message, or a media address given by this server",
    40202: "a message sent with IS_COMPONENTS_V2 keeps this flag: edit it with components only",
    40203: "this server belongs to another shard: send opcode 4 on the connection of that shard",
    50000: "the server failed: see its logs",
    50003: "the service is unavailable: retry later",
    50004: "authentication is busy: retry in a few seconds",
    50005: "the voice rights could not be read, nothing was refused: retry in a few seconds",
}

_NAMES: dict[int, str] = {value: name for name, value in vars(ErrorCodes).items() if isinstance(value, int) and name.isupper()}


def error_code_name(code: int | None) -> str | None:
    return None if code is None else _NAMES.get(code)


def explain_error_code(code: int | None) -> str | None:
    return None if code is None else ERROR_EXPLANATIONS.get(code)
