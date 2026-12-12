import { get } from "svelte/store";
import * as bridge from "./desktopBridge";
import type { OverlayNoticeInput, OverlayState } from "./desktopBridge";
import { detectedActivity } from "./desktopState";
import type { ActivityReport } from "./desktopState";
import { avatarSource, displayName } from "./format";
import { overlayRoster } from "./overlayModel";
import type { OverlayLabel, OverlayParticipant } from "./overlayModel";
import { streamerQuiet } from "./streamerMode";
import { app, dmTitle, findUser, toggleDeafen, toggleMute } from "./store";
import { watchAlerts } from "./lateActions";
import type { AppState } from "./store";
import { shortcutLabel } from "../overlay/view";

const WELCOME_DELAY_MS = 1_500;
const FRIENDS_SETTLE_MS = 10_000;

let started = false;
let lastState = "";
let liveSeen = new Set<string>();
let playingSeen = new Map<string, string>();
let friendsSince: number | null = null;
let wasConnected = false;
let myGame: string | null = null;

function notify(notice: OverlayNoticeInput): void {
  if (streamerQuiet("notifications")) {
    return;
  }
  void bridge.overlayNotify(notice).catch(() => undefined);
}

function channelName(state: AppState): string | null {
  const id = state.voice.channelId;
  if (id === null) {
    return null;
  }
  const call = state.dms.find((entry) => entry.id === id);
  if (call !== undefined) {
    return dmTitle(state, call);
  }
  return (
    state.channels.find((entry) => entry.id === id)?.name ??
    state.channelIndex.find((entry) => entry.id === id)?.name ??
    null
  );
}

function activityLine(report: ActivityReport): string | null {
  if (report.game !== null) {
    return `Joue à ${report.game.name}`;
  }
  if (report.media !== null && report.media.playing) {
    return `${report.media.video ? "Regarde" : "Écoute"} ${report.media.title}`;
  }
  return null;
}

function rosterOf(state: AppState): OverlayParticipant[] {
  const { voice } = state;
  const label = (userId: string): OverlayLabel => {
    const user = findUser(state, userId);
    const profile =
      voice.guildId !== null && voice.guildId === state.activeGuildId ? state.memberProfiles[userId] : undefined;
    return {
      name: profile?.nick ?? displayName(user, userId),
      avatar: avatarSource(profile?.avatar_url ?? user?.avatar_url),
    };
  };
  return overlayRoster({
    selfId: state.user?.id ?? null,
    channelId: voice.channelId,
    connected: voice.connected,
    voiceStates: state.voiceStates,
    speaking: state.speaking,
    whisperTargets: state.whisper.targets,
    whisperFrom: state.whisper.from,
    label,
  });
}

function watchGoLive(state: AppState, roster: OverlayParticipant[]): void {
  const selfId = state.user?.id ?? null;
  const live = new Set(roster.filter((entry) => entry.streaming && entry.id !== selfId).map((entry) => entry.id));
  if (state.voice.connected) {
    for (const entry of roster) {
      if (live.has(entry.id) && !liveSeen.has(entry.id)) {
        notify({ kind: "go_live", title: `${entry.name} est en direct`, body: "Partage d'écran lancé dans votre salon.", avatar: entry.avatar });
      }
    }
  }
  liveSeen = live;
}

function watchFriendGames(state: AppState): void {
  if (state.user === null) {
    friendsSince = null;
    return;
  }
  friendsSince ??= Date.now();
  const settled = Date.now() - friendsSince > FRIENDS_SETTLE_MS;
  const next = new Map<string, string>();
  for (const relation of state.relationships) {
    if (relation.kind !== "friend") {
      continue;
    }
    const game = state.rich[relation.user.id]?.activities.find((activity) => activity.kind === "playing");
    if (game === undefined) {
      continue;
    }
    next.set(relation.user.id, game.name);
    if (settled && playingSeen.get(relation.user.id) !== game.name) {
      notify({
        kind: "game_activity",
        title: `${relation.nickname ?? displayName(relation.user, relation.user.id)} joue à ${game.name}`,
        body: "",
        avatar: avatarSource(relation.user.avatar_url),
      });
    }
  }
  playingSeen = next;
}

function push(state: AppState): void {
  const roster = rosterOf(state);
  const payload: OverlayState = {
    participants: roster,
    channel: channelName(state),
    self_muted: state.voice.muted || state.voice.serverMuted,
    self_deafened: state.voice.deafened || state.voice.serverDeafened,
    activity: activityLine(get(detectedActivity)),
  };
  const key = JSON.stringify(payload);
  if (key !== lastState) {
    lastState = key;
    void bridge.updateOverlayState(payload).catch(() => undefined);
  }
  watchGoLive(state, roster);
  watchFriendGames(state);
  if (state.voice.connected && !wasConnected) {
    setTimeout(() => void welcome(), WELCOME_DELAY_MS);
  }
  wasConnected = state.voice.connected;
}

async function welcome(): Promise<void> {
  const state = get(app);
  if (!state.voice.connected) {
    return;
  }
  const prefs = await bridge.overlaySettings().catch(() => null);
  if (prefs === null || !prefs.enabled) {
    return;
  }
  const shortcut = prefs.lock_shortcut ?? null;
  notify({
    kind: "welcome",
    title: "Overlay rcord actif",
    body: shortcut === null ? "Déverrouillez-le depuis les paramètres pour le déplacer." : `${shortcutLabel(shortcut)} pour le déverrouiller et le déplacer.`,
    avatar: null,
  });
}

export function startOverlayFeed(): void {
  if (started) {
    return;
  }
  started = true;
  void bridge
    .onOverlayAction((action) => {
      if (action === "toggle-mute") {
        toggleMute();
      } else {
        toggleDeafen();
      }
    })
    .catch(() => undefined);
  watchAlerts((alert) => notify({ kind: "message", title: alert.title, body: alert.body, avatar: null }));
  detectedActivity.subscribe((report) => {
    const game = report.game?.name ?? null;
    if (game !== null && game !== myGame && get(app).voice.connected) {
      notify({ kind: "playing", title: `Vous jouez à ${game}`, body: "Votre activité est visible par vos amis.", avatar: null });
    }
    myGame = game;
    push(get(app));
  });
  app.subscribe(push);
}
