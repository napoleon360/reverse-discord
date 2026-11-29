import type { EchoTimer } from "./echoFeed";
import type { CustomStatus } from "./richPresence";

export const TIMERS_FORMAT = 1;
export const TIMER_CAP_MS = 24 * 3_600_000;

export type TimerLookup = { kind: "found"; timer: EchoTimer } | { kind: "none" } | { kind: "ambiguous"; matches: EchoTimer[] };

export function isPaused(timer: EchoTimer): boolean {
  return timer.pausedLeft !== null;
}

export function remainingMs(timer: EchoTimer, now: number): number {
  return Math.max(0, timer.pausedLeft ?? timer.endsAt - now);
}

export function pauseTimer(timer: EchoTimer, now: number): EchoTimer {
  return isPaused(timer) ? timer : { ...timer, pausedLeft: Math.max(0, timer.endsAt - now) };
}

export function resumeTimer(timer: EchoTimer, now: number): EchoTimer {
  return timer.pausedLeft === null ? timer : { ...timer, endsAt: now + timer.pausedLeft, pausedLeft: null };
}

export function extendTimer(timer: EchoTimer, ms: number, now: number): EchoTimer {
  const left = remainingMs(timer, now);
  const added = Math.max(0, Math.min(ms, TIMER_CAP_MS - left));
  if (added === 0) {
    return timer;
  }
  return timer.pausedLeft === null
    ? { ...timer, endsAt: timer.endsAt + added, totalMs: timer.totalMs + added }
    : { ...timer, pausedLeft: timer.pausedLeft + added, totalMs: timer.totalMs + added };
}

export function dueTimers(list: readonly EchoTimer[], now: number): EchoTimer[] {
  return list.filter((timer) => timer.pausedLeft === null && timer.endsAt <= now);
}

export function nextDueIn(list: readonly EchoTimer[], now: number): number | null {
  const running = list.filter((timer) => timer.pausedLeft === null);
  if (running.length === 0) {
    return null;
  }
  return Math.max(0, Math.min(...running.map((timer) => timer.endsAt - now)));
}

function folded(text: string): string {
  return text.trim().toLowerCase().normalize("NFD").replace(/\p{M}/gu, "");
}

export function findTimer(list: readonly EchoTimer[], target: string): TimerLookup {
  const wanted = folded(target);
  if (wanted === "") {
    return list.length === 1 ? { kind: "found", timer: list[0] } : list.length === 0 ? { kind: "none" } : { kind: "ambiguous", matches: [...list] };
  }
  if (/^\d{1,2}$/.test(wanted)) {
    const byIndex = list[Number(wanted) - 1];
    return byIndex === undefined ? { kind: "none" } : { kind: "found", timer: byIndex };
  }
  const exact = list.filter((timer) => folded(timer.label) === wanted || timer.id === target.trim());
  if (exact.length === 1) {
    return { kind: "found", timer: exact[0] };
  }
  const partial = list.filter((timer) => folded(timer.label).includes(wanted));
  if (partial.length === 1) {
    return { kind: "found", timer: partial[0] };
  }
  return partial.length === 0 ? { kind: "none" } : { kind: "ambiguous", matches: partial };
}

export type PomodoroSetup = {
  id: string;
  key: string;
  now: number;
  focusMs: number;
  breakMs: number;
  longMs: number;
  rounds: number;
  previousStatus: CustomStatus | null;
};

export function pomodoroLabel(phase: "focus" | "break" | "long", round: number, rounds: number): string {
  if (phase === "focus") {
    return `Pomodoro ${round}/${rounds} : concentration`;
  }
  return phase === "break" ? `Pomodoro ${round}/${rounds} : pause` : "Pomodoro : grande pause";
}

export function startPomodoro(setup: PomodoroSetup): EchoTimer {
  return {
    id: setup.id,
    key: setup.key,
    label: pomodoroLabel("focus", 1, setup.rounds),
    endsAt: setup.now + setup.focusMs,
    pausedLeft: null,
    totalMs: setup.focusMs,
    kind: "pomodoro",
    phase: "focus",
    round: 1,
    rounds: setup.rounds,
    focusMs: setup.focusMs,
    breakMs: setup.breakMs,
    longMs: setup.longMs,
    previousStatus: setup.previousStatus,
  };
}

export function advancePomodoro(timer: EchoTimer, now: number): EchoTimer | null {
  if (timer.kind !== "pomodoro" || timer.phase === null) {
    return null;
  }
  if (timer.phase === "focus") {
    const last = timer.round >= timer.rounds;
    const phase = last ? "long" : "break";
    const length = last ? timer.longMs : timer.breakMs;
    return { ...timer, phase, label: pomodoroLabel(phase, timer.round, timer.rounds), endsAt: now + length, totalMs: length, pausedLeft: null };
  }
  if (timer.phase === "break") {
    const round = timer.round + 1;
    return { ...timer, phase: "focus", round, label: pomodoroLabel("focus", round, timer.rounds), endsAt: now + timer.focusMs, totalMs: timer.focusMs, pausedLeft: null };
  }
  return null;
}

function readNumber(value: unknown, fallback: number): number {
  return typeof value === "number" && Number.isFinite(value) ? value : fallback;
}

function readStatus(value: unknown): CustomStatus | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const record = value as Record<string, unknown>;
  return {
    text: typeof record.text === "string" ? record.text.slice(0, 128) : null,
    emoji: typeof record.emoji === "string" ? record.emoji.slice(0, 64) : null,
    expires_at: typeof record.expires_at === "number" ? record.expires_at : null,
  };
}

function readTimer(value: unknown): EchoTimer | null {
  if (typeof value !== "object" || value === null) {
    return null;
  }
  const record = value as Record<string, unknown>;
  if (typeof record.id !== "string" || typeof record.key !== "string" || typeof record.label !== "string" || typeof record.endsAt !== "number") {
    return null;
  }
  const kind = record.kind === "pomodoro" ? "pomodoro" : "timer";
  const phase = record.phase === "focus" || record.phase === "break" || record.phase === "long" ? record.phase : null;
  const pausedLeft = typeof record.pausedLeft === "number" && record.pausedLeft >= 0 ? Math.min(record.pausedLeft, TIMER_CAP_MS) : null;
  return {
    id: record.id.slice(0, 80),
    key: record.key.slice(0, 80),
    label: record.label.slice(0, 80),
    endsAt: record.endsAt,
    pausedLeft,
    totalMs: readNumber(record.totalMs, 0),
    kind,
    phase: kind === "pomodoro" ? (phase ?? "focus") : null,
    round: Math.max(1, Math.trunc(readNumber(record.round, 1))),
    rounds: Math.max(1, Math.trunc(readNumber(record.rounds, 1))),
    focusMs: readNumber(record.focusMs, 0),
    breakMs: readNumber(record.breakMs, 0),
    longMs: readNumber(record.longMs, 0),
    previousStatus: readStatus(record.previousStatus),
  };
}

export function serializeTimers(list: readonly EchoTimer[]): string {
  return JSON.stringify({ format: TIMERS_FORMAT, timers: list });
}

export function restoreTimers(raw: string | null, now: number, limit: number): { running: EchoTimer[]; overdue: EchoTimer[] } {
  if (raw === null || raw === "") {
    return { running: [], overdue: [] };
  }
  let parsed: unknown;
  try {
    parsed = JSON.parse(raw);
  } catch {
    return { running: [], overdue: [] };
  }
  const listed = typeof parsed === "object" && parsed !== null && Array.isArray((parsed as Record<string, unknown>).timers)
    ? ((parsed as Record<string, unknown>).timers as unknown[])
    : [];
  const timers = listed.map(readTimer).filter((timer): timer is EchoTimer => timer !== null).slice(0, limit);
  const unique = timers.filter((timer, index) => timers.findIndex((other) => other.id === timer.id) === index);
  return {
    running: unique.filter((timer) => timer.pausedLeft !== null || timer.endsAt > now),
    overdue: unique.filter((timer) => timer.pausedLeft === null && timer.endsAt <= now),
  };
}
