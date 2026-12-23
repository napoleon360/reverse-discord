import { get, writable } from "svelte/store";
import { request } from "./api";
import type { Id, User } from "./api";

type OfficialBotStatus = { user: User | null; online: boolean };

export type OfficialBotState = { loaded: boolean; user: User | null; online: boolean; failed: boolean };

export const OFFICIAL_RETRY_MS = 10_000;
export const OFFICIAL_RETRIES = 18;

const EMPTY: OfficialBotState = { loaded: false, user: null, online: false, failed: false };

export const officialBot = writable<OfficialBotState>(EMPTY);

let owner: Id | null = null;
let ticket = 0;
let timer: ReturnType<typeof setTimeout> | null = null;
let tries = 0;

function officialBotStatus(): Promise<OfficialBotStatus> {
  return request<OfficialBotStatus>("GET", "/official-bot");
}

function stopTimer(): void {
  if (timer !== null) {
    clearTimeout(timer);
    timer = null;
  }
}

export async function refreshOfficialBot(): Promise<OfficialBotState> {
  const asked = ++ticket;
  try {
    const status = await officialBotStatus();
    if (asked === ticket) {
      officialBot.set({ loaded: true, user: status.user, online: status.online, failed: false });
    }
  } catch {
    if (asked === ticket) {
      officialBot.update((state) => ({ ...state, loaded: true, failed: true }));
    }
  }
  return get(officialBot);
}

function schedule(): void {
  stopTimer();
  const state = get(officialBot);
  if (owner === null || (state.loaded && state.user === null && !state.failed) || state.online || tries >= OFFICIAL_RETRIES) {
    return;
  }
  timer = setTimeout(() => {
    timer = null;
    tries += 1;
    void refreshOfficialBot().then(schedule);
  }, OFFICIAL_RETRY_MS);
}

export function followOfficialBot(userId: Id): void {
  if (owner !== userId) {
    owner = userId;
    officialBot.set(EMPTY);
  }
  tries = 0;
  void refreshOfficialBot().then(schedule);
}

export function forgetOfficialBot(): void {
  owner = null;
  ticket += 1;
  tries = 0;
  stopTimer();
  officialBot.set(EMPTY);
}

export function officialOnline(state: OfficialBotState, presence: string | undefined): boolean {
  return state.online || presence === "online" || presence === "idle" || presence === "dnd";
}
