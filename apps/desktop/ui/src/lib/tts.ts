import { get } from "svelte/store";
import { displayNow, spoilerHidden } from "./displayPrefs";
import { displayName } from "./format";
import { veiledExcerpt } from "./markdown";
import { onDispatch } from "./panels";
import { app, findUser } from "./store";
import { streamerQuiet } from "./streamerMode";

const SPOKEN_LIMIT = 300;

let started = false;

function record(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null ? (value as Record<string, unknown>) : null;
}

function speak(line: string): void {
  const utterance = new SpeechSynthesisUtterance(line);
  const prefs = displayNow();
  utterance.rate = prefs.accessibility.ttsRate;
  utterance.lang = prefs.locale === "en" ? "en-US" : "fr-FR";
  window.speechSynthesis.speak(utterance);
}

function heard(event: string, payload: Record<string, unknown>): void {
  if (displayNow().accessibility.tts !== "active" || streamerQuiet("sounds")) {
    return;
  }
  const state = get(app);
  let message: Record<string, unknown> | null = null;
  if (event === "MESSAGE_CREATE") {
    const open = state.mode === "guild" && state.activeChannelId === payload.channel_id;
    message = open && (payload.thread_id === undefined || payload.thread_id === null) ? payload : null;
  } else if (event === "DM_MESSAGE_CREATE") {
    const channel = record(payload.channel);
    message = state.mode === "home" && channel !== null && state.activeDmId === channel.id ? record(payload.message) : null;
  }
  if (message === null || message.silent === true || typeof message.author_id !== "string") {
    return;
  }
  if (message.author_id === state.user?.id || typeof message.content !== "string") {
    return;
  }
  const hidden = spoilerHidden(message.spoiler === true, false, displayNow().chat.spoilers);
  const content = veiledExcerpt(message.content, hidden, SPOKEN_LIMIT).trim();
  if (content === "") {
    return;
  }
  const author = displayName(findUser(state, message.author_id), message.author_id);
  speak(`${author} : ${content}`);
}

export function followSpeaker(
  watch: (listener: (state: { user: { id: string } | null }) => void) => unknown,
  hush: () => void,
): void {
  let speaking: string | null = null;
  watch(({ user }) => {
    const next = user?.id ?? null;
    if (speaking !== null && speaking !== next) {
      hush();
    }
    speaking = next;
  });
}

export function startReader(): void {
  if (started || typeof window === "undefined" || !("speechSynthesis" in window)) {
    return;
  }
  started = true;
  const hush = (): void => window.speechSynthesis.cancel();
  followSpeaker((listener) => app.subscribe(listener), hush);
  window.addEventListener("pagehide", hush);
  onDispatch(heard);
}
