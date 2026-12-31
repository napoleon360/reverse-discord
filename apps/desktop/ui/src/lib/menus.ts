import { get } from "svelte/store";
import * as api from "./apiAll";
import { ApiError, getBaseUrl, request } from "./apiAll";
import type { DmChannel, DmMessage, Id, Message, NotificationLevel } from "./apiAll";
import { composerInsert, openChatOverlay } from "./chatOverlay";
import { contextMenu, menuRefresh, uiIntent } from "./contextMenu";
import { TIMEOUT_PRESETS } from "./timeoutDurations";
import type { MenuAction, MenuItem, MenuTarget, MenuView, UiIntent } from "./contextMenu";
import type { IconName } from "./icons";
import { messageLink } from "./messageLinks";
import { MUTE_FOREVER_AT, muteEndText, muteUntilLabel } from "./muteTimes";
import { openFullProfile } from "./profileModal";
import { pushToast } from "./toasts";
import { exportModal, reminderModal, threadPanel, voiceTools } from "./panels";
import type { ReminderTarget } from "./panels";
import { reminderPresets } from "./reminderTimes";
import {
  ADD_REACTIONS,
  MANAGE_CHANNELS,
  MANAGE_GUILD,
  MANAGE_MESSAGES,
  SEND_MESSAGES,
  USE_EXTERNAL_APPS,
  VIEW_AUDIT_LOG,
  grants,
} from "./permissions";
import { dmScope, scopedDm } from "./interactionTrace";
import { PERSONAL_BADGE } from "./personalApps";
import type { AvailableCommand } from "./appTypes";
import { LEVEL_LABELS, MUTE_CHOICES } from "./notificationChoices";
import { beginSelection } from "./selection";
import { whisperMenuLabel } from "./whisperView";
import { normalizedFor } from "./normalizePrefs";
import { normalizePrefs, toggleUserNormalized } from "./voiceExtras";
import { displayName } from "./format";
import { displayNow } from "./displayPrefs";
import { developerIdentifier } from "./displayPrefsEdit";
import type { IdentifierTarget } from "./displayPrefs";
import { VOLUME_PERCENT_MAX, app, channelMentions, channelUnread, editableContent, findUser, guildBadge, guildPermissions, ignores, inLocalSet, isCloseFriend, launcherOf, leaveGuild, markChannelRead, moderateVoice, notificationSetting, openOverwriteEditor, openProfile, openReport, run, savedKey, scopeMuted, selectChannel, selectGuild, setReplyTarget, timeoutEnd, toggleReaction, updateSettings } from "./store";
import { joinDmCall } from "./voiceSession";
import { removeMessage, togglePin } from "./messageActions";
import { attempt, inheritedNotificationLevel, muteNotifications, setMemberRole } from "./lateActions";
import { blockFriend, delegableRoles, markConversationRead, mayRename, memberModerationRights, openDirectMessage, refreshGuilds, removeChannel, removeDirectMessage, removeFriend, setCloseFriend, setIgnored, setLocalSet, setNotificationLevel, setSuppressEveryone, setDmReplyTarget, setUserVolume, toggleDmPin, toggleWhisper, toggleDmReaction, unmuteNotifications, voiceModerationRights } from "./sharedActions";
import { secretDm } from "./dmActions";
import { banMember, kickMember, timeoutMember } from "./moderation";
import type { AppState } from "./store";
import { commandsFor, contextCommands, contextLists, runContext } from "./slashCommands";
import type { ContextTarget } from "./slashCommands";
import { issueInvite, sendInvite } from "./inviteActions";
import { DEFAULT_INVITE } from "./inviteOptions";
import { inviteLink } from "./invites";
import { openWatch, watchEvent } from "./watchTogether";

type ActionOptions = { danger?: boolean; confirm?: boolean; disabled?: boolean; hint?: string };

type MuteScope = "guild" | "channel" | "dm";

const CONFIRM_MS = 2_500;
const LEVELS: readonly NotificationLevel[] = ["all", "mentions", "nothing"];

const HELD_VOLUMES_KEY = "rcord.mutedVolumes";
const STREAM_REQUEST_REFUSED_CODE = 40086;
const QUICK_REACTIONS: readonly string[] = ["👍", "❤️", "😂", "🎉", "😮", "😢"];
const LABELS: Readonly<Record<MenuTarget["kind"], string>> = {
  member: "Actions sur le membre",
  "voice-member": "Actions sur le participant",
  channel: "Actions sur le salon",
  message: "Actions sur le message",
  guild: "Actions sur le serveur",
  folder: "Actions sur le dossier",
  thread: "Actions sur le fil",
  dm: "Actions sur la conversation",
};

function action(
  id: string,
  label: string,
  icon: IconName | undefined,
  perform: () => void,
  options: ActionOptions = {},
): MenuAction {
  return { kind: "action", id, label, icon, run: perform, ...options };
}

function separator(id: string): MenuItem {
  return { kind: "separator", id: `separator-${id}` };
}

function tidy(items: MenuItem[]): MenuItem[] {
  const kept: MenuItem[] = [];
  for (const item of items) {
    const previous = kept[kept.length - 1];
    if (item.kind === "separator" && (previous === undefined || previous.kind === "separator")) {
      continue;
    }
    kept.push(item.kind === "submenu" ? { ...item, items: tidy(item.items) } : item);
  }
  while (kept[kept.length - 1]?.kind === "separator") {
    kept.pop();
  }
  return kept;
}

function fail(message: string): void {
  app.update((state) => ({ ...state, error: message }));
}

function confirmed(title: string, body = ""): void {
  pushToast({ title, body, tone: "info", action: null }, CONFIRM_MS);
}

function copy(value: string, done: string): void {
  navigator.clipboard
    .writeText(value)
    .then(() => confirmed(done))
    .catch(() => fail("Copie refusée par le navigateur"));
}

function identifierItems(target: IdentifierTarget): MenuItem[] {
  const identifier = developerIdentifier(displayNow().developer, target);
  if (identifier === null) {
    return [];
  }
  return [
    separator("identifier"),
    action("copy-id", "Copier l'identifiant", "copy", () => copy(identifier, "Identifiant copié")),
  ];
}

function nowUnix(): number {
  return Math.floor(Date.now() / 1000);
}

function muteBranch(scope: MuteScope, scopeId: Id, label: string, subject: string): MenuItem {
  const state = get(app);
  const now = nowUnix();
  const until = scopeMuted(state, scope, scopeId)
    ? (notificationSetting(state, scope, scopeId)?.muted_until ?? null)
    : null;
  const note = muteUntilLabel(until, now);
  const items: MenuItem[] = note === null ? [] : [{ kind: "note", id: "mute-until", label: note, icon: "clock" }];
  items.push(
    ...MUTE_CHOICES.map((choice) =>
      action(`mute-${choice.id}`, choice.label, undefined, () => {
        muteNotifications(scope, scopeId, choice.id);
        const end = choice.seconds === null ? MUTE_FOREVER_AT : now + choice.seconds;
        confirmed("Son coupé", `${subject} ${muteEndText(end, now)}`);
      }),
    ),
  );
  if (until !== null) {
    items.push(
      separator("unmute"),
      action("unmute", "Réactiver le son", "bell", () => {
        unmuteNotifications(scope, scopeId);
        confirmed("Son réactivé", subject);
      }),
    );
  }
  return { kind: "submenu", id: "mute", label: until === null ? label : "Son coupé", icon: "bell-off", items };
}

function partnerDm(userId: Id): DmChannel | null {
  return (
    get(app).dms.find(
      (channel) =>
        !channel.is_group && channel.saved_notes !== true && channel.recipients.some((user) => user.id === userId),
    ) ?? null
  );
}

function nameOf(userId: Id): string {
  const state = get(app);
  return state.memberProfiles[userId]?.nick ?? displayName(findUser(state, userId), userId);
}

function blocks(userId: Id): boolean {
  return get(app).relationships.some((entry) => entry.user.id === userId && entry.kind === "blocked");
}

function ignoreItem(userId: Id): MenuItem {
  return {
    kind: "check",
    id: "ignore",
    label: "Ignorer",
    hint: "Masque ses messages, mentions et alertes, sans l'avertir. « Bloquer » l'empêche aussi de vous écrire.",
    checked: ignores(get(app), userId),
    run: (checked) =>
      void setIgnored(userId, checked).then((done) => {
        if (done) {
          confirmed(checked ? "Membre ignoré" : "Membre de nouveau visible", nameOf(userId));
        }
      }),
  };
}

function blockItem(userId: Id): MenuItem {
  if (blocks(userId)) {
    return action("unblock", "Débloquer", "ban", () =>
      void removeFriend(userId).then(() => {
        if (!blocks(userId)) {
          confirmed("Utilisateur débloqué", nameOf(userId));
        }
      }),
    );
  }
  return action(
    "block",
    "Bloquer",
    "ban",
    () =>
      void blockFriend(userId).then(() => {
        if (blocks(userId)) {
          confirmed("Utilisateur bloqué", nameOf(userId));
        }
      }),
    { danger: true, confirm: true },
  );
}

function personalItems(userId: Id, guildId: Id | null): MenuItem[] {
  const state = get(app);
  const friend = state.relationships.some((entry) => entry.user.id === userId && entry.kind === "friend");
  const items: MenuItem[] = [
    action("note", "Ajouter une note", "pencil", () => openFullProfile(userId, guildId, "note")),
  ];
  if (friend) {
    items.push(
      action("friend-nickname", "Modifier le surnom d'ami", "user", () =>
        openFullProfile(userId, guildId, "nickname"),
      ),
    );
  }
  return items;
}

async function closeDm(dmId: Id): Promise<void> {
  const loaded = await import("./inboxApi");
  const outcome = await attempt(() => loaded.closeDirectMessage(dmId));
  if (outcome.ok) {
    confirmed("Conversation fermée", "Elle reviendra au prochain message.");
  } else {
    fail(outcome.error);
  }
}

function settle(outcome: Promise<{ ok: true } | { ok: false; error: string }>): void {
  void outcome.then((result) => {
    if (!result.ok) {
      fail(result.error);
    }
  });
}

function intend(intent: UiIntent): void {
  uiIntent.set(intent);
}

async function within(guildId: Id, intent: UiIntent): Promise<void> {
  await selectGuild(guildId);
  const state = get(app);
  if (state.mode === "guild" && state.activeGuildId === guildId) {
    intend(intent);
  }
}

function heldVolumes(): Record<Id, number> {
  try {
    const parsed: unknown = JSON.parse(localStorage.getItem(HELD_VOLUMES_KEY) ?? "{}");
    if (parsed === null || typeof parsed !== "object") {
      return {};
    }
    const held: Record<Id, number> = {};
    for (const [userId, percent] of Object.entries(parsed)) {
      if (typeof percent === "number" && percent > 0 && percent <= VOLUME_PERCENT_MAX) {
        held[userId] = percent;
      }
    }
    return held;
  } catch {
    return {};
  }
}

function setLocalMute(userId: Id, muted: boolean): void {
  const held = heldVolumes();
  if (muted) {
    held[userId] = get(app).userVolumes[userId] ?? 100;
    setUserVolume(userId, 0);
  } else {
    const previous = held[userId] ?? 100;
    delete held[userId];
    setUserVolume(userId, previous > 0 ? previous : 100);
  }
  try {
    localStorage.setItem(HELD_VOLUMES_KEY, JSON.stringify(held));
  } catch {
    return;
  }
}

async function call(userId: Id): Promise<void> {
  if (!(await openDirectMessage(userId))) {
    return;
  }
  const dmId = get(app).activeDmId;
  if (dmId !== null) {
    await joinDmCall(dmId, false);
  }
}

function voiceInviteItems(userId: Id): MenuItem[] {
  const state = get(app);
  const reachable =
    state.voice.connected &&
    state.voice.guildId !== null &&
    userId !== state.user?.id &&
    findUser(state, userId)?.bot !== true &&
    findUser(state, userId)?.system !== true &&
    state.voiceStates[userId]?.channelId !== state.voice.channelId;
  return reachable
    ? [
        action("voice-invite", "Inviter au vocal", "phone-incoming", () =>
          void import("./voiceInvites").then((invites) => invites.inviteFromMenu(userId)),
        ),
      ]
    : [];
}

function memberItems(userId: Id): MenuItem[] {
  const state = get(app);
  if (state.user === null) {
    return [];
  }
  const self = state.user.id === userId;
  const inGuild = state.mode === "guild" && state.activeGuildId !== null;
  const guildId = inGuild ? state.activeGuildId : null;
  const items: MenuItem[] = [
    action("profile", "Profil", "user", () => openFullProfile(userId, guildId)),
  ];
  if (findUser(state, userId)?.system === true) {
    return items;
  }
  if (!self) {
    const volume = state.userVolumes[userId] ?? 100;
    const dm = partnerDm(userId);
    items.push(
      action("message", "Message", "message", () => void openDirectMessage(userId)),
      action("call", "Appeler", "phone", () => void call(userId)),
      ...voiceInviteItems(userId),
      separator("personal"),
      ...personalItems(userId, guildId),
      ...(dm === null ? [] : [muteBranch("dm", dm.id, "Couper le son", nameOf(userId))]),
      separator("audio"),
      {
        kind: "slider",
        id: "volume",
        label: "Volume de l'utilisateur",
        min: 0,
        max: VOLUME_PERCENT_MAX,
        step: 5,
        value: volume,
        unit: "%",
        run: (value) => setUserVolume(userId, value),
      },
      {
        kind: "check",
        id: "local-mute",
        label: "Rendre muet localement",
        checked: volume === 0,
        run: (checked) => setLocalMute(userId, checked),
      },
      {
        kind: "check",
        id: "normalize",
        label: `Normaliser le volume de ${state.memberProfiles[userId]?.nick ?? displayName(findUser(state, userId), userId)}${get(normalizePrefs).all ? " (actif pour tous)" : ""}`,
        checked: normalizedFor(get(normalizePrefs), userId),
        run: () => toggleUserNormalized(userId),
      },
    );
    const sameVoice =
      state.voice.connected &&
      state.voice.channelId !== null &&
      state.voiceStates[userId]?.channelId === state.voice.channelId;
    if (sameVoice) {
      const whispering = state.whisper.targets.includes(userId);
      const name = state.memberProfiles[userId]?.nick ?? displayName(findUser(state, userId), userId);
      items.push({
        kind: "check",
        id: "whisper",
        label: whisperMenuLabel(name, whispering),
        icon: "radio",
        checked: whispering,
        run: () => toggleWhisper(userId),
      });
    }

    const friendship = state.relationships.find((entry) => entry.user.id === userId);
    if (friendship?.kind === "friend") {
      items.push(separator("friendship"), {
        kind: "check",
        id: "close-friend",
        label: "Ami proche (contourne NPD)",
        icon: "star",
        checked: isCloseFriend(state, userId),
        run: (checked) => void setCloseFriend(userId, checked),
      }, {
        kind: "check",
        id: "online-alert",
        label: "M'avertir quand cette personne se connecte",
        icon: "bell",
        checked: state.onlineAlerts.includes(userId),
        run: (checked) => void import("./onlineAlerts").then((alerts) => alerts.setOnlineAlert(userId, checked)),
      });
    }
    items.push(separator("block"), ignoreItem(userId), blockItem(userId));
  } else if (inGuild) {
    items.push(
      action("nickname", "Changer le pseudo", "pencil", () =>
        intend({ kind: "guild-settings", section: "profile" }),
      ),
    );
  }
  if (inGuild && guildId !== null) {
    items.push(...applicationItems({ kind: "user", userId }, guildId, interactionChannel(guildId, null)));
  } else if (state.mode === "home") {
    items.push(...dmApplicationItems({ kind: "user", userId }, state.activeDmId));
  }
  if (inGuild) {
    const presence = state.voiceStates[userId];
    const voice = voiceModerationRights(state, userId);
    if (presence !== undefined && presence.guildId === state.activeGuildId) {
      items.push(separator("voice"));
      if (voice.mute) {
        items.push({
          kind: "check",
          id: "server-mute",
          label: "Couper le micro (serveur)",
          checked: presence.serverMuted && presence.suppressed !== true,
          danger: true,
          run: (checked) => void moderateVoice(userId, { server_mute: checked }),
        });
      }
      if (voice.deafen) {
        items.push({
          kind: "check",
          id: "server-deaf",
          label: "Couper le casque (serveur)",
          checked: presence.serverDeafened,
          danger: true,
          run: (checked) => void moderateVoice(userId, { server_deaf: checked }),
        });
      }
      const destinations = state.channels.filter(
        (channel) =>
          channel.guild_id === presence.guildId &&
          channel.kind === "voice" &&
          channel.id !== presence.channelId,
      );
      if (voice.move && destinations.length > 0) {
        items.push({
          kind: "submenu",
          id: "voice-move",
          label: "Déplacer vers…",
          icon: "volume",
          items: destinations.map((channel) =>
            action(`voice-move-${channel.id}`, channel.name, undefined, () =>
              void moderateVoice(userId, { channel_id: channel.id }),
            ),
          ),
        });
      }
      if (voice.move) {
        items.push(
          action(
            "disconnect",
            "Déconnecter",
            "phone-off",
            () => void moderateVoice(userId, { disconnect: true }),
            { danger: true },
          ),
        );
      }
    }
    const rights = memberModerationRights(state, userId);
    items.push(separator("moderation"));
    if (timeoutEnd(state, userId) !== null) {
      if (rights.untimeout) {
        items.push(
          action("untimeout", "Lever l'exclusion", "clock", () =>
            settle(timeoutMember(userId, null, "")),
          ),
        );
      }
    } else if (rights.timeout) {
      items.push({
        kind: "submenu",
        id: "timeout",
        label: "Exclure temporairement",
        icon: "clock",
        items: [
          ...TIMEOUT_PRESETS.map((choice) =>
            action(`timeout-${choice.id}`, choice.label, undefined, () =>
              settle(timeoutMember(userId, choice.seconds, "")),
            ),
          ),
          separator("timeout-custom"),
          action("timeout-custom", "Durée personnalisée…", "pencil", () => {
            const view = get(contextMenu);
            openProfile(userId, view?.x ?? 0, view?.y ?? 0, "timeout");
          }),
        ],
      });
    }
    if (rights.kick) {
      items.push(
        action("kick", "Expulser", "logout", () => settle(kickMember(userId, "")), {
          danger: true,
          confirm: true,
        }),
      );
    }
    if (rights.ban) {
      items.push(
        action("ban", "Bannir", "ban", () => settle(banMember(userId, "", 0)), {
          danger: true,
          confirm: true,
        }),
      );
    }
  }
  items.push(...identifierItems({ kind: "member", userId }));
  return items;
}

function markRead(channelId: Id): void {
  if (get(app).activeChannelId === channelId) {
    void markChannelRead();
    return;
  }
  void run(() => api.ackChannel(channelId));
}

function channelLink(guildId: Id, channelId: Id): string {
  return `${api.getBaseUrl().replace(/\/+$/, "")}/channels/${guildId}/${channelId}`;
}

function channelItems(channelId: Id): MenuItem[] {
  const state = get(app);
  const channel = state.channels.find((entry) => entry.id === channelId);
  if (channel === undefined) {
    return [];
  }
  const manage = grants(guildPermissions(state), MANAGE_CHANNELS);
  const chat = channel.kind === "text" || channel.kind === "voice";
  const items: MenuItem[] = [];
  if (chat) {
    const pending = channelUnread(state, channelId) || channelMentions(state, channelId) > 0;
    items.push(
      action(
        "mark-read",
        "Marquer comme lu",
        "check",
        () => {
          markRead(channelId);
          confirmed("Marqué comme lu", `#${channel.name}`);
        },
        { disabled: !pending },
      ),
    );
  }
  if (channel.kind !== "category") {
    items.push(
      action("invite", "Inviter des gens", "user-plus", () => intend({ kind: "invite" })),
    );
  }
  if (chat) {
    items.push(
      muteBranch("channel", channelId, "Couper le son", `#${channel.name}`),
      action("notifications", "Paramètres de notification", "bell", () =>
        intend({ kind: "notifications", scope: "channel", id: channelId }),
      ),
    );
  }
  if (channel.kind !== "category") {
    items.push(
      action("copy-link", "Copier le lien", "link", () =>
        copy(channelLink(channel.guild_id, channelId), "Lien du salon copié"),
      ),
    );
  }
  if (channel.kind === "text") {
    items.push(
      action("export", "Exporter l'archive", "download", () =>
        exportModal.set({ kind: "channel", guildId: channel.guild_id, channelId }),
      ),
    );
  }
  if (manage) {
    items.push(
      separator("manage"),
      action(
        "edit",
        channel.kind === "category" ? "Modifier la catégorie" : "Modifier le salon",
        "settings",
        () => intend({ kind: "channel-edit", channelId }),
      ),
      action("permissions", "Permissions", "shield", () => void openOverwriteEditor(channelId)),
    );
  }
  items.push(...identifierItems({ kind: "channel", channelId }));
  if (manage) {
    items.push(
      action(
        "delete",
        channel.kind === "category" ? "Supprimer la catégorie" : "Supprimer le salon",
        "trash",
        () => void removeChannel(channelId),
        { danger: true, confirm: true },
      ),
    );
  }
  return items;
}

function requestEdit(messageId: Id): void {
  app.update((state) => ({ ...state, editRequest: { messageId, nonce: Date.now() } }));
}

function reactions(messageId: Id, react: (messageId: Id, emoji: string, burst?: boolean) => unknown, burst = false): MenuItem {
  return {
    kind: "submenu",
    id: burst ? "super-react" : "react",
    label: burst ? "Ajouter une Super Réaction" : "Ajouter une réaction",
    icon: burst ? "sparkle" : "smile",
    items: QUICK_REACTIONS.map((emoji, index) =>
      action(`${burst ? "super-react" : "react"}-${index}`, emoji, undefined, () => void react(messageId, emoji, burst)),
    ),
  };
}

function remind(target: ReminderTarget): MenuItem {
  return {
    kind: "submenu",
    id: "remind",
    label: "Me rappeler",
    icon: "clock",
    items: [
      ...reminderPresets(Date.now()).map((preset) =>
        action(`remind-${preset.key}`, preset.label, undefined, () =>
          void import("./reminders").then((loaded) => loaded.remindLater(target, preset.key)),
        ),
      ),
      separator("remind"),
      action("remind-custom", "Personnalisé…", "pencil", () => reminderModal.set(target)),
    ],
  };
}

function shared(
  message: Message | DmMessage,
  link: string,
  place: { channelId: Id } | { dmId: Id },
  target: ReminderTarget,
  moderate = false,
): MenuItem[] {
  const state = get(app);
  const saved = savedKey(state, message.id, null) !== null;
  const inNotes =
    "dmId" in place && state.dms.some((entry) => entry.id === place.dmId && entry.saved_notes === true);
  return [
    action(
      "save",
      saved ? "Retirer des signets" : "Ajouter aux signets",
      "bookmark",
      () =>
        void import("./collections").then((loaded) =>
          loaded.toggleSaved(place, message.id, null),
        ),
    ),
    ...(inNotes
      ? []
      : [
          action("forward-notes", "Transférer vers Messages enregistrés", "notebook", () =>
            void import("./savedNotes").then((loaded) => loaded.forwardToSavedNotes(message)),
          ),
        ]),
    action("forward", "Transférer…", "reply", () =>
      openChatOverlay({ kind: "forward", place, messageId: message.id }),
    ),
    action("mark-unread", "Marquer comme non lu", "eye-off", () =>
      void import("./chatActions").then((loaded) => loaded.markUnread(place, message.id)),
    ),
    ...((message.reactions ?? []).length === 0
      ? []
      : [
          action("reactions", "Voir les réactions", "smile", () =>
            openChatOverlay({ kind: "reactions", place, messageId: message.id, emoji: null, moderate }),
          ),
        ]),
    remind(target),
    separator("copy"),
    action("copy-text", "Copier le texte", "copy", () => copy(editableContent(state, message), "Texte copié"), {
      disabled: message.content === "",
    }),
    action("copy-link", "Copier le lien du message", "link", () => copy(link, "Lien du message copié")),
    ...identifierItems({ kind: "message", messageId: message.id }),
  ];
}

function guildMessageItems(messageId: Id): MenuItem[] {
  const state = get(app);
  const message = state.messages.find((entry) => entry.id === messageId);
  const guildId = state.activeGuildId;
  if (message === undefined || state.user === null || guildId === null) {
    return [];
  }
  const own = state.user.id === message.author_id;
  const active = message.channel_id === state.activeChannelId;
  const silenced = timeoutEnd(state, state.user.id) !== null;
  const granted = active && !silenced ? state.channelPermissions : 0;
  const moderate = active && grants(state.channelPermissions, MANAGE_MESSAGES);
  const items: MenuItem[] = [];
  if (grants(granted, SEND_MESSAGES)) {
    items.push(action("reply", "Répondre", "reply", () => setReplyTarget(message)));
  }
  if (grants(granted, ADD_REACTIONS)) {
    items.push(reactions(messageId, toggleReaction), reactions(messageId, toggleReaction, true));
  }
  if (own) {
    items.push(action("edit", "Modifier", "pencil", () => requestEdit(messageId)));
  }
  if (moderate) {
    items.push(
      action("pin", message.pinned === true ? "Désépingler" : "Épingler", "pin", () =>
        void togglePin(messageId),
      ),
    );
    const files = message.attachments ?? [];
    if (files.length > 0 && !state.channels.some((entry) => entry.id === message.channel_id && entry.nsfw === true)) {
      const marked = files.every((file) => file.sensitive === true);
      items.push(
        action("sensitive", marked ? "Retirer la marque « sensible »" : "Marquer les fichiers comme sensibles", "eye-off", () =>
          void import("./safetyActions")
            .then((kit) => kit.markSensitive(message.channel_id, messageId, !marked))
            .catch(() => fail("Cette action n'a pas pu être chargée : vérifiez la connexion, puis réessayez.")),
        ),
      );
    }
  }
  const thread = message.thread;
  if (thread !== undefined) {
    items.push(
      action("thread", "Ouvrir le fil", "thread", () =>
        threadPanel.set({ channelId: message.channel_id, threadId: thread.id, starterId: null }),
      ),
    );
  } else if (active && grants(granted, SEND_MESSAGES)) {
    items.push(
      action("thread", "Créer un fil", "thread", () =>
        threadPanel.set({ channelId: message.channel_id, threadId: null, starterId: messageId }),
      ),
    );
  }
  items.push(
    ...shared(
      message,
      messageLink(api.getBaseUrl(), guildId, message.channel_id, messageId),
      { channelId: message.channel_id },
      { kind: "channel", guildId, channelId: message.channel_id, messageId },
      moderate,
    ),
  );
  items.push(
    ...applicationItems({ kind: "message", messageId }, guildId, interactionChannel(guildId, message.channel_id)),
  );
  if (moderate) {
    items.push(
      action("select", "Sélectionner des messages", "check-square", () =>
        beginSelection(message.channel_id, messageId),
      ),
    );
  }
  items.push(separator("danger"));
  if (!own && launcherOf(message) !== state.user.id) {
    items.push(
      action(
        "report",
        "Signaler",
        "flag",
        () =>
          openReport({
            kind: "message",
            guildId,
            channelId: message.channel_id,
            messageId,
            authorId: message.author_id,
          }),
        { danger: true },
      ),
    );
  }
  if (own || moderate || launcherOf(message) === state.user.id) {
    items.push(
      action("delete", "Supprimer", "trash", () => void removeMessage(messageId), {
        danger: true,
        confirm: true,
      }),
    );
  }
  return items;
}

function directMessageItems(messageId: Id): MenuItem[] {
  const state = get(app);
  const message = state.dmMessages.find((entry) => entry.id === messageId);
  if (message === undefined || state.user === null) {
    return [];
  }
  const own = state.user.id === message.author_id;
  const sealed = secretDm(state, message.dm_id);
  if (state.dms.some((entry) => entry.id === message.dm_id && entry.is_system_dm === true)) {
    return shared(
      message,
      messageLink(api.getBaseUrl(), null, message.dm_id, messageId),
      { dmId: message.dm_id },
      { kind: "dm", dmId: message.dm_id, messageId },
    );
  }
  const items: MenuItem[] = [
    action("reply", "Répondre", "reply", () => setDmReplyTarget(message)),
    reactions(messageId, toggleDmReaction),
    reactions(messageId, toggleDmReaction, true),
  ];
  if (own && !sealed) {
    items.push(action("edit", "Modifier", "pencil", () => requestEdit(messageId)));
  }
  items.push(
    action("pin", message.pinned === true ? "Désépingler" : "Épingler", "pin", () =>
      void toggleDmPin(messageId),
    ),
    ...shared(
      message,
      messageLink(api.getBaseUrl(), null, message.dm_id, messageId),
      { dmId: message.dm_id },
      { kind: "dm", dmId: message.dm_id, messageId },
    ).filter(
      (item) =>
        !sealed || item.kind !== "action" || (item.id !== "forward-notes" && item.id !== "forward" && item.id !== "copy-text"),
    ),
  );
  items.push(...dmApplicationItems({ kind: "message", messageId }, message.dm_id));
  if (own || launcherOf(message) === state.user.id) {
    items.push(
      separator("danger"),
      action("delete", "Supprimer", "trash", () => void removeDirectMessage(messageId), {
        danger: true,
        confirm: true,
      }),
    );
  }
  return items;
}

function acknowledgeGuild(guildId: Id): void {
  const state = get(app);
  if (state.mode === "guild" && state.activeGuildId === guildId) {
    app.update((current) => ({ ...current, unreadMarkerId: null, manualUnreadId: null }));
  }
  void run(() => api.request<unknown>("POST", `/guilds/${encodeURIComponent(guildId)}/ack`, {}));
}

function notificationBranch(guildId: Id): MenuItem {
  const state = get(app);
  const own = notificationSetting(state, "guild", guildId);
  const level = own?.level ?? inheritedNotificationLevel(state, "guild", guildId).level;
  return {
    kind: "submenu",
    id: "notify-settings",
    label: "Paramètres de notification",
    icon: "bell",
    items: [
      ...LEVELS.map(
        (choice): MenuItem => ({
          kind: "check",
          id: `level-${choice}`,
          label: LEVEL_LABELS[choice],
          checked: level === choice,
          run: () => {
            setNotificationLevel("guild", guildId, choice);
            confirmed("Notifications du serveur", LEVEL_LABELS[choice]);
          },
        }),
      ),
      {
        kind: "check",
        id: "suppress-everyone",
        label: "Ignorer @everyone et @here",
        checked: own?.suppress_everyone === true,
        run: (checked) => setSuppressEveryone("guild", guildId, checked),
      },
      separator("notify-more"),
      action("notify-all", "Tous les réglages…", "settings", () =>
        void within(guildId, { kind: "notifications", scope: "guild", id: guildId }),
      ),
    ],
  };
}

async function leave(guildId: Id): Promise<void> {
  if (get(app).activeGuildId === guildId) {
    await leaveGuild();
    return;
  }
  await run(async () => {
    await api.leaveGuild(guildId);
    await refreshGuilds();
  });
}

function guildItems(guildId: Id): MenuItem[] {
  const state = get(app);
  const guild = state.guilds.find((entry) => entry.id === guildId);
  if (guild === undefined || state.user === null) {
    return [];
  }
  const badge = guildBadge(state, guildId);
  const owner = guild.owner_id === state.user.id;
  const known = state.mode === "guild" && state.activeGuildId === guildId;
  const authorized = owner || (known && grants(guildPermissions(state), MANAGE_GUILD));
  const hidden = state.hiddenMutedGuilds.includes(guildId);
  const items: MenuItem[] = [
    action(
      "mark-read",
      "Marquer comme lu",
      "check",
      () => {
        acknowledgeGuild(guildId);
        confirmed("Marqué comme lu", guild.name);
      },
      { disabled: !badge.unread && badge.mentions === 0 },
    ),
    separator("invite"),
    action("invite", "Inviter des gens", "user-plus", () => void within(guildId, { kind: "invite" })),
    separator("settings"),
    muteBranch("guild", guildId, "Couper le son du serveur", guild.name),
    notificationBranch(guildId),
    {
      kind: "check",
      id: "hide-muted",
      label: "Masquer les salons en sourdine",
      checked: hidden,
      run: (checked) => void import("./channelTools").then((tools) => tools.setHideMuted(guildId, checked)),
    },
    separator("profile"),
    action("profile", "Modifier le profil de serveur", "pencil", () =>
      void within(guildId, { kind: "guild-settings", section: "profile" }),
    ),
    ...(authorized
      ? [
          action("settings", "Paramètres du serveur", "settings", () =>
            void within(guildId, { kind: "guild-settings", section: "overview" }),
          ),
        ]
      : []),
    ...identifierItems({ kind: "guild", guildId }),
  ];
  if (!owner) {
    items.push(
      action("leave", "Quitter le serveur", "logout", () => void leave(guildId), {
        danger: true,
        confirm: true,
      }),
    );
  }
  return items;
}

const STREAM_ASK_MS = 60_000;
const askedAt = new Map<Id, number>();
let commandsAsked: Id | null = null;

function voiceGuildOf(state: AppState, channelId: Id): Id | null {
  return (
    state.channels.find((entry) => entry.id === channelId)?.guild_id ??
    state.channelIndex.find((entry) => entry.id === channelId)?.guild_id ??
    null
  );
}

function usernameOf(userId: Id): string | null {
  const user = findUser(get(app), userId);
  return user === null ? null : user.username;
}

function mentionIn(userId: Id, voiceChannelId: Id, guildId: Id | null): void {
  const username = usernameOf(userId);
  if (username === null) {
    fail("Ce membre n'a pas pu être retrouvé");
    return;
  }
  const state = get(app);
  const active = state.mode === "guild" && state.activeGuildId === guildId ? state.activeChannelId : null;
  const target = guildId === null ? null : (active ?? voiceChannelId);
  if (target === null) {
    fail("Ouvrez un salon textuel pour mentionner ce membre");
    return;
  }
  composerInsert.set({ key: `channel:${target}`, text: `@${username} `, nonce: Date.now() });
  if (state.activeChannelId !== target) {
    void selectChannel(target);
  }
}

async function askToStream(userId: Id): Promise<void> {
  try {
    await request("POST", "/voice/stream-request", { user_id: userId });
    askedAt.set(userId, Date.now());
    menuRefresh.update((tick) => tick + 1);
    confirmed("Demande envoyée", `${nameOf(userId)} est invité à partager son écran.`);
  } catch (failure) {
    if (failure instanceof ApiError && failure.status === 429) {
      askedAt.set(userId, Date.now());
      menuRefresh.update((tick) => tick + 1);
      fail("Vous avez déjà demandé il y a moins d'une minute");
    } else if (failure instanceof ApiError && failure.code === STREAM_REQUEST_REFUSED_CODE) {
      fail("Ce membre ne peut pas recevoir de demande de stream");
    } else {
      fail(failure instanceof ApiError ? failure.message : "La demande n'a pas pu être envoyée");
    }
  }
}

function askedRecently(userId: Id): boolean {
  return Date.now() - (askedAt.get(userId) ?? 0) < STREAM_ASK_MS;
}

function interactionChannel(guildId: Id, preferred: Id | null): Id | null {
  const state = get(app);
  const usable = (channelId: Id | null): boolean =>
    channelId !== null &&
    state.channels.some(
      (channel) => channel.id === channelId && channel.guild_id === guildId && channel.kind === "text",
    );
  if (state.mode === "guild" && state.activeGuildId === guildId && usable(state.activeChannelId)) {
    return state.activeChannelId;
  }
  if (usable(preferred)) {
    return preferred;
  }
  return state.channels.find((channel) => channel.guild_id === guildId && channel.kind === "text")?.id ?? null;
}

function dmApplicationItems(target: ContextTarget, dmId: Id | null): MenuItem[] {
  const state = get(app);
  const place = state.dms.find((entry) => entry.id === dmId);
  if (
    place === undefined ||
    place.is_system_dm === true ||
    place.saved_notes === true ||
    secretDm(state, place.id) ||
    place.recipients.some((user) => user.bot === true)
  ) {
    return [];
  }
  return applicationItems(target, dmScope(place.id), place.id);
}

function answersQuietly(channelId: Id): boolean {
  const state = get(app);
  return state.activeChannelId === channelId && !grants(state.channelPermissions, USE_EXTERNAL_APPS);
}

function originOf(command: AvailableCommand, quiet: boolean): string {
  if (command.personal !== true) {
    return command.application_name;
  }
  return `${command.application_name} · ${PERSONAL_BADGE}${quiet ? " · vous seul verrez la réponse" : ""}`;
}

function applicationItems(target: ContextTarget, scope: string, channelId: Id | null): MenuItem[] {
  const listed = get(contextLists)[scope];
  if (listed === undefined) {
    if (commandsAsked !== scope) {
      commandsAsked = scope;
      void commandsFor(scope).then(() => menuRefresh.update((tick) => tick + 1));
    }
    return [];
  }
  const fitting = contextCommands(listed, target.kind);
  if (fitting.length === 0 || channelId === null) {
    return [];
  }
  const quiet = scopedDm(scope) === null && answersQuietly(channelId);
  return [
    {
      kind: "submenu",
      id: "applications",
      label: "Applications",
      icon: "bot",
      items: fitting.map((command) =>
        action(
          `app-${command.id}`,
          command.name,
          undefined,
          () =>
            void runContext(channelId, command, target).then((problem) => {
              if (problem !== null) {
                fail(problem);
              }
            }),
          { hint: originOf(command, quiet) },
        ),
      ),
    },
  ];
}

async function inviteTo(userId: Id, guildId: Id): Promise<void> {
  const issued = await issueInvite(guildId, DEFAULT_INVITE, false);
  if (!issued.ok) {
    fail(issued.error);
    return;
  }
  const sent = await sendInvite(
    { key: `user:${userId}`, dmId: partnerDm(userId)?.id ?? null, userId, title: nameOf(userId), subtitle: "", avatarUrl: null, group: false },
    inviteLink(getBaseUrl(), issued.value.code),
  );
  if (sent.ok) {
    confirmed("Invitation envoyée", `${nameOf(userId)} a reçu le lien en message privé.`);
  } else {
    fail(sent.error);
  }
}

function serverInviteItems(userId: Id, voiceGuild: Id | null): MenuItem[] {
  const state = get(app);
  const guilds = state.guilds.filter((guild) => guild.id !== voiceGuild);
  if (guilds.length === 0 || findUser(state, userId)?.bot === true) {
    return [];
  }
  return [
    {
      kind: "submenu",
      id: "server-invite",
      label: "Inviter sur le serveur",
      icon: "user-plus",
      items: guilds.slice(0, 25).map((guild) =>
        action(`server-invite-${guild.id}`, guild.name, undefined, () => void inviteTo(userId, guild.id)),
      ),
    },
  ];
}

function roleItems(userId: Id): MenuItem[] {
  const state = get(app);
  const roles = delegableRoles(state);
  if (roles.length === 0 || !state.members.some((member) => member.id === userId)) {
    return [];
  }
  const held = state.memberRoles[userId] ?? [];
  return [
    {
      kind: "submenu",
      id: "roles",
      label: "Rôles",
      icon: "shield",
      items: roles.map((role) => ({
        kind: "check" as const,
        id: `role-${role.id}`,
        label: role.name,
        checked: held.includes(role.id),
        run: (checked: boolean) => void setMemberRole(userId, role.id, checked),
      })),
    },
  ];
}

function verifiable(state: AppState, userId: Id): boolean {
  const secret = state.dms.some(
    (channel) =>
      channel.is_encrypted === true && !channel.is_group && channel.recipients.some((user) => user.id === userId),
  );
  return secret || (state.voice.mode === "p2p" && state.voice.peers[userId] === "connected");
}

function watchItems(userId: Id, sameVoice: boolean): MenuItem[] {
  if (!sameVoice) {
    return voiceInviteItems(userId).map((item) =>
      item.kind === "action" ? { ...item, label: "Inviter à rejoindre le vocal" } : item,
    );
  }
  const running = get(watchEvent)?.state != null;
  return [
    action("watch-together", running ? "Regarder ensemble (Watch Together en cours)" : "Inviter à regarder ensemble", "play", () =>
      openWatch(),
    ),
  ];
}

function voiceMemberItems(userId: Id, channelId: Id): MenuItem[] {
  const state = get(app);
  if (state.user === null) {
    return [];
  }
  const self = state.user.id === userId;
  const presence = state.voiceStates[userId];
  const guildId = presence?.guildId ?? voiceGuildOf(state, channelId);
  const inGuild = guildId !== null && state.mode === "guild" && state.activeGuildId === guildId;
  const sameVoice =
    state.voice.connected && state.voice.channelId !== null && presence?.channelId === state.voice.channelId;
  const user = findUser(state, userId);
  const items: MenuItem[] = [];
  if (!self && sameVoice && presence !== undefined && !presence.streaming && user?.bot !== true) {
    const waiting = askedRecently(userId);
    items.push(
      action("ask-stream", "Lui demander de streamer", "screen-share", () => void askToStream(userId), {
        disabled: waiting,
        hint: waiting ? "Demande envoyée, réessayez dans une minute" : undefined,
      }),
      separator("ask"),
    );
  }
  items.push(
    action("profile", "Profil", "user", () => openFullProfile(userId, guildId)),
    action("mention", "Mentionner", "at", () => mentionIn(userId, channelId, guildId), {
      disabled: guildId === null,
    }),
  );
  if (user?.system === true) {
    return items;
  }
  const friendship = state.relationships.find((entry) => entry.user.id === userId);
  if (!self) {
    items.push(
      action("message", "Envoyer un message", "message", () => void openDirectMessage(userId)),
      action("call", "Commencer un appel", "phone", () => void call(userId)),
      action("note", "Ajouter une note", "pencil", () => openFullProfile(userId, guildId, "note"), {
        hint: "Seulement visible par vous",
      }),
    );
    if (friendship?.kind === "friend") {
      items.push(
        action(
          "friend-nickname",
          friendship.nickname ? "Modifier le pseudo d'ami" : "Ajouter un pseudo d'ami",
          "user",
          () => openFullProfile(userId, guildId, "nickname"),
        ),
      );
    }
    const volume = state.userVolumes[userId] ?? 100;
    items.push(
      separator("audio"),
      {
        kind: "slider",
        id: "volume",
        label: "Volume de l'utilisateur",
        min: 0,
        max: VOLUME_PERCENT_MAX,
        step: 5,
        value: volume,
        unit: "%",
        run: (value) => setUserVolume(userId, value),
      },
      {
        kind: "check",
        id: "normalize",
        label: `Normaliser le volume${get(normalizePrefs).all ? " (actif pour tous)" : ""}`,
        checked: normalizedFor(get(normalizePrefs), userId),
        run: () => toggleUserNormalized(userId),
      },
      separator("activity"),
      ...watchItems(userId, sameVoice),
      separator("local"),
      {
        kind: "check",
        id: "local-mute",
        label: "Rendre muet",
        checked: volume === 0,
        run: (checked) => setLocalMute(userId, checked),
      },
      {
        kind: "check",
        id: "soundboard-mute",
        label: "Rendre le Soundboard muet",
        hint: "Coupe sa voix le temps de ses sons",
        checked: inLocalSet(state, "soundboardMuted", userId),
        run: (checked) => setLocalSet("soundboardMuted", userId, checked),
      },
      {
        kind: "check",
        id: "video-off",
        label: "Désactiver la vidéo",
        checked: inLocalSet(state, "videoBlocked", userId),
        run: (checked) => setLocalSet("videoBlocked", userId, checked),
      },
    );
  }
  items.push(separator("secondary"));
  if (!self && verifiable(state, userId)) {
    items.push(
      action("verify", "Voir le code de vérification", "shield-check", () => voiceTools.set({ kind: "verify", userId })),
    );
  }
  if (inGuild && guildId !== null && mayRename(state, userId)) {
    items.push(
      action("nickname", "Changer le pseudo", "pencil", () => voiceTools.set({ kind: "nick", guildId, userId })),
    );
  }
  if (!self) {
    if (inGuild && guildId !== null) {
      items.push(...applicationItems({ kind: "user", userId }, guildId, interactionChannel(guildId, null)));
    }
    items.push(...serverInviteItems(userId, guildId));
    if (friendship?.kind === "friend") {
      items.push(
        action(
          "remove-friend",
          "Retirer l'ami",
          "user",
          () =>
            void removeFriend(userId).then(() => {
              if (!get(app).relationships.some((entry) => entry.user.id === userId && entry.kind === "friend")) {
                confirmed("Ami retiré", nameOf(userId));
              }
            }),
          { danger: true, confirm: true },
        ),
      );
    }
    items.push(ignoreItem(userId), blockItem(userId));
  }
  if (inGuild && guildId !== null && presence !== undefined) {
    const rights = voiceModerationRights(state, userId);
    const moderation = memberModerationRights(state, userId);
    const auditor = grants(guildPermissions(state), VIEW_AUDIT_LOG);
    items.push(separator("moderation"), ...roleItems(userId));
    if (!self && (auditor || moderation.kick || moderation.ban || moderation.timeout || rights.mute)) {
      items.push(
        action("moderator-view", "Ouvrir en vue du modérateur", "shield", () =>
          voiceTools.set({ kind: "moderator", guildId, userId }),
        ),
      );
    }
    if (rights.mute) {
      items.push({
        kind: "check",
        id: "server-mute",
        label: "Rendre muet sur le serveur",
        checked: presence.serverMuted && presence.suppressed !== true,
        danger: true,
        run: (checked) => void moderateVoice(userId, { server_mute: checked }),
      });
    }
    if (rights.deafen) {
      items.push({
        kind: "check",
        id: "server-deaf",
        label: "Mettre en sourdine sur le serveur",
        checked: presence.serverDeafened,
        danger: true,
        run: (checked) => void moderateVoice(userId, { server_deaf: checked }),
      });
    }
    const destinations = state.channels.filter(
      (channel) => channel.guild_id === presence.guildId && channel.kind === "voice" && channel.id !== presence.channelId,
    );
    if (rights.move && destinations.length > 0) {
      items.push({
        kind: "submenu",
        id: "voice-move",
        label: "Déplacer vers",
        icon: "volume",
        items: destinations.map((channel) =>
          action(`voice-move-${channel.id}`, channel.name, undefined, () =>
            void moderateVoice(userId, { channel_id: channel.id }),
          ),
        ),
      });
    }
    if (rights.move) {
      items.push(
        action("disconnect", "Déconnecter du vocal", "phone-off", () => void moderateVoice(userId, { disconnect: true }), {
          danger: true,
        }),
      );
    }
  }
  items.push(...identifierItems({ kind: "member", userId }));
  return items;
}

export function menuItems(target: MenuTarget): MenuItem[] {
  if (target.kind === "member") {
    return tidy(memberItems(target.userId));
  }
  if (target.kind === "voice-member") {
    return tidy(voiceMemberItems(target.userId, target.channelId));
  }
  if (target.kind === "channel") {
    return tidy(channelItems(target.channelId));
  }
  if (target.kind === "guild") {
    return tidy(guildItems(target.guildId));
  }
  if (target.kind === "folder") {
    return folderItems(target.folderId);
  }
  if (target.kind === "thread") {
    return threadItems(target.channelId, target.threadId);
  }
  if (target.kind === "dm") {
    return tidy(dmItems(target.dmId));
  }
  return tidy(target.dm ? directMessageItems(target.messageId) : guildMessageItems(target.messageId));
}

function threadItems(channelId: Id, threadId: Id): MenuItem[] {
  const channel = get(app).channels.find((entry) => entry.id === channelId);
  if (channel === undefined) {
    return [];
  }
  return [
    action("thread-open", "Ouvrir le fil", "thread", () =>
      threadPanel.set({ channelId, threadId, starterId: null }),
    ),
    action("thread-export", "Exporter l'archive", "download", () =>
      exportModal.set({ kind: "thread", guildId: channel.guild_id, channelId, threadId }),
    ),
  ];
}

function dmItems(dmId: Id): MenuItem[] {
  const state = get(app);
  const channel = state.dms.find((entry) => entry.id === dmId);
  if (channel === undefined) {
    return [];
  }
  const unread = (state.readStates[dmId]?.unreadCount ?? 0) > 0;
  const notes = channel.saved_notes === true;
  const official = channel.is_system_dm === true;
  const partner =
    channel.is_group || notes ? null : (channel.recipients.find((user) => user.id !== state.user?.id) ?? null);
  const title = partner === null ? (channel.name ?? "Groupe") : nameOf(partner.id);
  const items: MenuItem[] = [
    action(
      "dm-read",
      "Marquer comme lu",
      "check",
      () => {
        void markConversationRead("dm", dmId);
        confirmed("Marqué comme lu", title);
      },
      { disabled: !unread },
    ),
  ];
  if (partner !== null && !official) {
    items.push(
      action("profile", "Profil", "user", () => openFullProfile(partner.id)),
      action("call", "Appeler", "phone", () => void call(partner.id)),
      ...voiceInviteItems(partner.id),
      separator("personal"),
      ...personalItems(partner.id, null),
    );
  }
  if (!notes) {
    items.push(muteBranch("dm", dmId, "Couper le son", title));
  }
  items.push(separator("dm-close"));
  if (partner !== null) {
    items.push(action("dm-close", "Fermer la MP", "close", () => void closeDm(dmId)));
    if (!official) {
      items.push(ignoreItem(partner.id), blockItem(partner.id));
    }
  } else if (channel.is_group) {
    items.push(
      action(
        "dm-leave",
        "Quitter le groupe",
        "logout",
        () => void import("./groupDm").then((group) => group.leaveGroup(dmId, false)),
        { danger: true, confirm: true },
      ),
      action(
        "dm-leave-silent",
        "Quitter sans prévenir le groupe",
        "logout",
        () => void import("./groupDm").then((group) => group.leaveGroup(dmId, true)),
        { danger: true, confirm: true },
      ),
    );
  }
  items.push(
    action("dm-export", "Exporter l'archive", "download", () => exportModal.set({ kind: "dm", dmId })),
    ...identifierItems({ kind: "channel", channelId: dmId }),
  );
  return items;
}

function folderItems(folderId: number): MenuItem[] {
  const folders = get(app).settings.ui.guild_folders ?? [];
  const folder = folders.find((entry) => entry.id === folderId);
  if (folder === undefined) {
    return [];
  }
  const read = folder.guild_ids.filter((id) => guildBadge(get(app), id).unread);
  return [
    action("folder-settings", "Paramètres du dossier", "settings", () =>
      intend({ kind: "folder-settings", folderId }),
    ),
    action(
      "folder-read",
      "Marquer comme lu",
      "check",
      () => {
        for (const guildId of read) {
          acknowledgeGuild(guildId);
        }
      },
      { disabled: read.length === 0 },
    ),
    separator("folder"),
    action(
      "folder-dissolve",
      "Dissoudre le dossier",
      "folder",
      () => void import("./guildFolderOps").then(({ dissolveFolder }) =>
        updateSettings({ ui: { guild_folders: dissolveFolder(folders, folderId) } }),
      ),
      { danger: true },
    ),
  ];
}

export function buildMenu(target: MenuTarget, x: number, y: number): MenuView {
  return {
    x,
    y,
    label: LABELS[target.kind],
    scope: target.kind,
    build: () => menuItems(target),
  };
}
