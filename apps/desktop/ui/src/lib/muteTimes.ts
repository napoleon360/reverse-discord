export const MUTE_FOREVER_AT = 32_503_680_000;

function two(value: number): string {
  return String(value).padStart(2, "0");
}

function clock(date: Date): string {
  return `${two(date.getHours())}:${two(date.getMinutes())}`;
}

export function muteEndText(until: number, now: number): string {
  if (until >= MUTE_FOREVER_AT) {
    return "jusqu'à réactivation";
  }
  const end = new Date(until * 1000);
  const today = new Date(now * 1000);
  if (end.toDateString() === today.toDateString()) {
    return `jusqu'à ${clock(end)}`;
  }
  const tomorrow = new Date(today);
  tomorrow.setDate(today.getDate() + 1);
  if (end.toDateString() === tomorrow.toDateString()) {
    return `jusqu'à demain ${clock(end)}`;
  }
  return `jusqu'au ${two(end.getDate())}/${two(end.getMonth() + 1)} à ${clock(end)}`;
}

export function muteUntilLabel(until: number | null, now: number): string | null {
  if (until === null || until <= now) {
    return null;
  }
  return `Son coupé ${muteEndText(until, now)}`;
}
