import { mount } from "svelte";
import { get, writable } from "svelte/store";
import type { Id } from "./api";
import { ApiError, request } from "./api";
import { showSystemNotification, windowIsActive } from "./notify";
import { perAccount } from "./perAccount";
import { app, playFx, selectGuild } from "./store";
import { joinVoiceChannel } from "./voiceDock";
import { inviteLine, inviteRefusal, liveInvites, readVoiceInvite } from "./voicePro";
import type { VoiceInvite } from "./voicePro";

export type InviteOutcome = { ok: boolean; text: string };

export const voiceInvites = writable<VoiceInvite[]>([]);
export const inviteNotice = writable<InviteOutcome | null>(null);

const NOTICE_MS = 4_000;

let mounted = false;
let noticeTimer: ReturnType<typeof setTimeout> | null = null;

perAccount(() => {
  voiceInvites.set([]);
  inviteNotice.set(null);
});

function now(): number {
  return Date.now() / 1000;
}

function prune(): void {
  voiceInvites.update((list) => liveInvites(list, now()));
}

async function showToasts(): Promise<void> {
  if (mounted || typeof document === "undefined") {
    return;
  }
  mounted = true;
  const { default: VoiceInviteToast } = await import("../components/VoiceInviteToast.svelte");
  mount(VoiceInviteToast, { target: document.body });
}

export function dismissVoiceInvite(id: string): void {
  voiceInvites.update((list) => list.filter((entry) => entry.id !== id));
}

export async function acceptVoiceInvite(id: string): Promise<boolean> {
  const invite = get(voiceInvites).find((entry) => entry.id === id) ?? null;
  dismissVoiceInvite(id);
  if (invite === null || invite.expiresAt <= now()) {
    return false;
  }
  const state = get(app);
  if (state.mode !== "guild" || state.activeGuildId !== invite.guildId) {
    await selectGuild(invite.guildId);
  }
  if (!get(app).channels.some((entry) => entry.id === invite.channelId)) {
    app.update((current) => ({ ...current, error: "Ce salon vocal n'est plus accessible" }));
    return false;
  }
  const outcome = await joinVoiceChannel(invite.channelId);
  return outcome === "joined" || outcome === "toggled";
}

export function receiveVoiceInvite(payload: Record<string, unknown>): void {
  const invite = readVoiceInvite(payload);
  const state = get(app);
  if (invite === null || invite.expiresAt <= now() || state.user?.id === invite.fromId) {
    return;
  }
  if (state.voice.connected && state.voice.channelId === invite.channelId) {
    return;
  }
  voiceInvites.update((list) => liveInvites([...list, invite], now()));
  void showToasts();
  setTimeout(prune, Math.max(0, (invite.expiresAt - now()) * 1000) + 500);
  if (state.selfStatus === "dnd") {
    return;
  }
  playFx("chat.message");
  if (!windowIsActive()) {
    showSystemNotification({
      title: "Invitation vocale",
      body: inviteLine(invite),
      tag: `voice-invite-${invite.id}`,
      onActivate: () => void acceptVoiceInvite(invite.id),
    });
  }
}

export async function sendVoiceInvite(userId: Id): Promise<InviteOutcome> {
  try {
    await request("POST", "/voice/invite", { user_id: userId });
    return { ok: true, text: "Invitation envoyée : ça sonne chez votre ami." };
  } catch (failure) {
    if (failure instanceof ApiError) {
      return { ok: false, text: inviteRefusal(failure.code, failure.status, failure.message) };
    }
    return { ok: false, text: inviteRefusal(null, 0) };
  }
}

export async function inviteFromMenu(userId: Id): Promise<void> {
  const outcome = await sendVoiceInvite(userId);
  inviteNotice.set(outcome);
  void showToasts();
  if (noticeTimer !== null) {
    clearTimeout(noticeTimer);
  }
  noticeTimer = setTimeout(() => inviteNotice.set(null), NOTICE_MS);
}
