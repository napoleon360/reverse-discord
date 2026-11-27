import { readable } from "svelte/store";

export const MINUTE_MS = 60_000;

export const minuteClock = readable(Date.now(), (set) => {
  let interval: ReturnType<typeof setInterval> | null = null;
  const align = setTimeout(() => {
    set(Date.now());
    interval = setInterval(() => set(Date.now()), MINUTE_MS);
  }, MINUTE_MS - (Date.now() % MINUTE_MS));
  set(Date.now());
  return () => {
    clearTimeout(align);
    if (interval !== null) {
      clearInterval(interval);
    }
  };
});
