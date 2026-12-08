import { get } from "svelte/store";
import type { Id } from "./api";
import { showSystemNotification, windowIsActive } from "./notify";
import { reminderDecision } from "./notifyRule";
import { DESKTOP } from "./platform";
import { readEventReminder, reminderHeadline } from "./socialView";
import type { EventReminder } from "./socialView";
import { app, playFx, selectGuild } from "./store";
import { streamerQuiet } from "./streamerMode";
import { pushToast } from "./toasts";
import { joinVoiceChannel } from "./voiceDock";

const TOAST_LIFETIME_MS = 90_000;
const JOIN_ACTION = "join-voice";
const PENDING_MAX = 20;

const pendingJoins = new Map<string, () => void>();

if (typeof navigator !== "undefined" && "serviceWorker" in navigator) {
  navigator.serviceWorker.addEventListener("message", (event: MessageEvent) => {
    const data = event.data as { type?: unknown; tag?: unknown; action?: unknown } | null;
    if (data?.type !== "rcord-notification" || typeof data.tag !== "string") {
      return;
    }
    const join = pendingJoins.get(data.tag);
    pendingJoins.delete(data.tag);
    if (data.action === JOIN_ACTION) {
      join?.();
    }
  });
}

export async function joinEventVoice(guildId: Id, channelId: Id): Promise<void> {
  if (get(app).activeGuildId !== guildId || get(app).mode !== "guild") {
    await selectGuild(guildId);
  }
  await joinVoiceChannel(channelId);
}

async function notifyWithButton(
  title: string,
  body: string,
  tag: string,
  join: () => void,
): Promise<boolean> {
  if (DESKTOP || typeof Notification === "undefined" || Notification.permission !== "granted") {
    return false;
  }
  if (!("serviceWorker" in navigator)) {
    return false;
  }
  try {
    const registration = await navigator.serviceWorker.getRegistration();
    if (registration === undefined) {
      return false;
    }
    pendingJoins.set(tag, join);
    while (pendingJoins.size > PENDING_MAX) {
      const oldest = pendingJoins.keys().next();
      if (oldest.done === true) {
        break;
      }
      pendingJoins.delete(oldest.value);
    }
    const options: NotificationOptions & { actions: { action: string; title: string }[] } = {
      body,
      tag,
      actions: [{ action: JOIN_ACTION, title: "Rejoindre le vocal" }],
    };
    await registration.showNotification(title, options);
    return true;
  } catch {
    pendingJoins.delete(tag);
    return false;
  }
}

function deliver(reminder: EventReminder, guildName: string | null): void {
  const state = get(app);
  const body = reminderHeadline(reminder, guildName);
  const channelId = reminder.event.channel_id;
  const join =
    channelId === null ? null : () => void joinEventVoice(reminder.guildId, channelId);
  pushToast(
    {
      title: "Événement bientôt",
      body,
      tone: "event",
      action: join === null ? null : { label: "Rejoindre le vocal", testid: "event-reminder-join", run: join },
    },
    TOAST_LIFETIME_MS,
  );
  if (reminderDecision(state.settings, state.selfStatus, Math.floor(Date.now() / 1000)) === "silent") {
    return;
  }
  if (state.notifications.sound) {
    playFx("chat.reminder");
  }
  if (!state.notifications.desktop || windowIsActive() || streamerQuiet("notifications")) {
    return;
  }
  const tag = `rcord-event-${reminder.event.id}`;
  const title = `Bientôt : ${reminder.event.name}`;
  const fallback = (): void => {
    showSystemNotification({ title, body, tag, onActivate: join ?? undefined });
  };
  if (join === null) {
    fallback();
    return;
  }
  void notifyWithButton(title, body, tag, join).then((shown) => {
    if (!shown) {
      fallback();
    }
  });
}

export function remindEvent(payload: Record<string, unknown>): void {
  const reminder = readEventReminder(payload);
  if (reminder === null) {
    return;
  }
  const guild = get(app).guilds.find((entry) => entry.id === reminder.guildId) ?? null;
  deliver(reminder, guild?.name ?? null);
}
