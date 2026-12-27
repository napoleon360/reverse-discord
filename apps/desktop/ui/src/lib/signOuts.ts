import { get } from "svelte/store";
import * as api from "./api";
import type { Id, Session } from "./api";
import { SIGN_OUT_OWED, app, oweSignOut, owedSignOuts } from "./store";

export const SESSION_CLOSED = 40067;
export const SIGN_OUT_RETRY_MS = 30_000;

let timer: ReturnType<typeof setInterval> | null = null;

function attempt(): void {
  void api.inTurn(settle);
}

function rest(): void {
  if (timer !== null) {
    clearInterval(timer);
    timer = null;
    window.removeEventListener("online", attempt);
  }
}

async function close(userId: Id): Promise<boolean> {
  try {
    const session = await api.request<Session>("POST", "/auth/refresh", { user_id: userId }, false);
    if (!stillOwed(userId)) {
      return false;
    }
    const response = await fetch(`${api.getBaseUrl()}/api/v1/auth/logout`, {
      method: "POST",
      headers: { authorization: `Bearer ${session.token}` },
    });
    return response.ok;
  } catch (failure) {
    return failure instanceof api.ApiError && failure.code === SESSION_CLOSED;
  }
}

function entering(): boolean {
  return get(app).user === null && api.getToken() !== null;
}

function stillOwed(userId: Id): boolean {
  return !entering() && get(app).user?.id !== userId && owedSignOuts().includes(userId);
}

export async function silencePush(): Promise<void> {
  const worker = await navigator.serviceWorker?.getRegistration();
  const subscription = await worker?.pushManager?.getSubscription();
  await subscription?.unsubscribe();
}

async function settle(): Promise<void> {
  for (const userId of owedSignOuts()) {
    if (stillOwed(userId) && (await close(userId))) {
      oweSignOut(userId, false);
    }
  }
  if (owedSignOuts().length === 0) {
    app.update((state) => (state.error === SIGN_OUT_OWED ? { ...state, error: null } : state));
    rest();
  }
}

export function settleSignOuts(): void {
  if (timer === null) {
    timer = setInterval(attempt, SIGN_OUT_RETRY_MS);
    window.addEventListener("online", attempt);
  }
  attempt();
}
