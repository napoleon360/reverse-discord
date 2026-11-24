import { get } from "svelte/store";
import { toasts } from "./panels";
import type { Toast } from "./panels";

export const TOAST_LIFETIME_MS = 8_000;
export const TOASTS_MAX = 4;

let seed = 0;
const timers = new Map<number, ReturnType<typeof setTimeout>>();

export function dismissToast(id: number): void {
  const timer = timers.get(id);
  if (timer !== undefined) {
    clearTimeout(timer);
    timers.delete(id);
  }
  toasts.update((listed) => listed.filter((toast) => toast.id !== id));
}

export function pushToast(toast: Omit<Toast, "id">, lifetimeMs = TOAST_LIFETIME_MS): number {
  seed += 1;
  const id = seed;
  const kept = get(toasts).slice(-(TOASTS_MAX - 1));
  for (const dropped of get(toasts).filter((entry) => !kept.includes(entry))) {
    dismissToast(dropped.id);
  }
  toasts.set([...kept, { ...toast, id }]);
  timers.set(
    id,
    setTimeout(() => dismissToast(id), lifetimeMs),
  );
  return id;
}
