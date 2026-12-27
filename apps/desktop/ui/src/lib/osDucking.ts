import { get, writable } from "svelte/store";
import type { Readable } from "svelte/store";
import type { Id } from "./api";

export type OsDuckingPrefs = { enabled: boolean; whenSelf: boolean; amount: number };

export type DuckingInput = {
  connected: boolean;
  channelId: Id | null;
  self: Id | null;
  sending: boolean;
  deafened: boolean;
  speaking: Readonly<Record<Id, boolean>>;
  states: Readonly<Record<Id, { channelId: Id }>>;
};

export const OS_DUCKING_KEY = "rcord.osDucking";
export const OS_DUCKING_DEFAULT: OsDuckingPrefs = { enabled: false, whenSelf: false, amount: 50 };
export const HEARTBEAT_MS = 1000;

export function readOsDucking(raw: string | null): OsDuckingPrefs {
  if (raw === null) {
    return OS_DUCKING_DEFAULT;
  }
  try {
    const parsed = JSON.parse(raw) as Partial<Record<keyof OsDuckingPrefs, unknown>> | null;
    if (parsed === null || typeof parsed !== "object") {
      return OS_DUCKING_DEFAULT;
    }
    const amount = typeof parsed.amount === "number" && Number.isFinite(parsed.amount) ? parsed.amount : OS_DUCKING_DEFAULT.amount;
    return {
      enabled: parsed.enabled === true,
      whenSelf: parsed.whenSelf === true,
      amount: Math.round(Math.min(100, Math.max(0, amount))),
    };
  } catch {
    return OS_DUCKING_DEFAULT;
  }
}

export function shouldDuck(prefs: OsDuckingPrefs, input: DuckingInput): boolean {
  if (!prefs.enabled || prefs.amount === 0 || !input.connected || input.channelId === null) {
    return false;
  }
  if (prefs.whenSelf && input.sending) {
    return true;
  }
  if (input.deafened) {
    return false;
  }
  return Object.entries(input.speaking).some(
    ([id, talking]) => talking && id !== input.self && input.states[id]?.channelId === input.channelId,
  );
}

function stored(): OsDuckingPrefs {
  try {
    return readOsDucking(localStorage.getItem(OS_DUCKING_KEY));
  } catch {
    return OS_DUCKING_DEFAULT;
  }
}

const prefsStore = writable<OsDuckingPrefs>(stored());

export const osDucking: Readable<OsDuckingPrefs> = { subscribe: prefsStore.subscribe };

const blockedStore = writable(false);

export const osDuckingBlocked: Readable<boolean> = { subscribe: blockedStore.subscribe };

export function setOsDucking(patch: Partial<OsDuckingPrefs>): void {
  const next = readOsDucking(JSON.stringify({ ...get(prefsStore), ...patch }));
  prefsStore.set(next);
  try {
    localStorage.setItem(OS_DUCKING_KEY, JSON.stringify(next));
  } catch {
    return;
  }
}

type Invoke = (command: string, args?: Record<string, unknown>) => Promise<unknown>;

let holders = 0;
let stopDriver: (() => void) | null = null;

export function holdOsDucking(source: Readable<DuckingInput>, invoke: Invoke): () => void {
  holders += 1;
  stopDriver ??= driveOsDucking(source, invoke);
  let released = false;
  return () => {
    if (released) {
      return;
    }
    released = true;
    holders -= 1;
    if (holders === 0) {
      stopDriver?.();
      stopDriver = null;
    }
  };
}

export function driveOsDucking(source: Readable<DuckingInput>, invoke: Invoke): () => void {
  let engaged = false;
  let sentAmount = -1;
  let input: DuckingInput | null = null;
  const push = (force: boolean): void => {
    if (input === null) {
      return;
    }
    const prefs = get(prefsStore);
    const wanted = shouldDuck(prefs, input);
    if (!force && wanted === engaged && prefs.amount === sentAmount) {
      return;
    }
    if (!wanted && !engaged && !force) {
      return;
    }
    engaged = wanted;
    sentAmount = prefs.amount;
    void invoke("set_attenuation", { engaged: wanted, amount: prefs.amount })
      .then((accepted) => {
        if (wanted) {
          blockedStore.set(accepted === false);
        }
      })
      .catch(() => undefined);
  };
  const stopInput = source.subscribe((next) => {
    input = next;
    push(false);
  });
  const stopPrefs = prefsStore.subscribe(() => push(false));
  const beat = setInterval(() => {
    if (engaged) {
      push(true);
    }
  }, HEARTBEAT_MS);
  return () => {
    clearInterval(beat);
    stopInput();
    stopPrefs();
    void invoke("release_attenuation").catch(() => undefined);
  };
}
