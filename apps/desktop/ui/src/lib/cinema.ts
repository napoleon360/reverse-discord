export const CINEMA_IDLE_MS = 3000;
export const STRIP_STORAGE_KEY = "rcord.stageParticipants";

export type IdleClock = {
  set: (run: () => void, delay: number) => unknown;
  clear: (handle: unknown) => void;
};

export type Point = { x: number; y: number };

const SYSTEM_CLOCK: IdleClock = {
  set: (run, delay) => setTimeout(run, delay),
  clear: (handle) => clearTimeout(handle as ReturnType<typeof setTimeout>),
};

export class IdleTimer {
  private readonly delay: number;
  private readonly changed: (idle: boolean) => void;
  private readonly clock: IdleClock;
  private readonly allowed: () => boolean;
  private readonly holds = new Set<string>();
  private handle: unknown = null;
  private idle = false;

  constructor(
    delay: number,
    changed: (idle: boolean) => void,
    clock: IdleClock = SYSTEM_CLOCK,
    allowed: () => boolean = () => true,
  ) {
    this.delay = delay;
    this.changed = changed;
    this.clock = clock;
    this.allowed = allowed;
  }

  get isIdle(): boolean {
    return this.idle;
  }

  wake(): void {
    this.cancel();
    this.mark(false);
    this.arm();
  }

  hold(reason: string, active: boolean): void {
    if (active) {
      this.holds.add(reason);
      this.cancel();
      this.mark(false);
      return;
    }
    if (this.holds.delete(reason)) {
      this.arm();
    }
  }

  dispose(): void {
    this.cancel();
    this.holds.clear();
  }

  private arm(): void {
    if (this.holds.size > 0 || this.handle !== null) {
      return;
    }
    this.handle = this.clock.set(() => {
      this.handle = null;
      if (this.holds.size > 0) {
        return;
      }
      if (this.allowed()) {
        this.mark(true);
      } else {
        this.arm();
      }
    }, this.delay);
  }

  private cancel(): void {
    if (this.handle !== null) {
      this.clock.clear(this.handle);
      this.handle = null;
    }
  }

  private mark(idle: boolean): void {
    if (this.idle !== idle) {
      this.idle = idle;
      this.changed(idle);
    }
  }
}

export function pointerMoved(last: Point | null, next: Point): boolean {
  return last === null || Math.abs(last.x - next.x) >= 1 || Math.abs(last.y - next.y) >= 1;
}

const NOMINAL_HEIGHTS = [144, 240, 360, 480, 540, 720, 1080, 1440, 2160];

export function nominalHeight(lines: number): number {
  const rounded = Math.round(lines);
  const nearest = NOMINAL_HEIGHTS.reduce((best, candidate) =>
    Math.abs(candidate - rounded) < Math.abs(best - rounded) ? candidate : best,
  );
  return Math.abs(nearest - rounded) <= nearest * 0.03 ? nearest : rounded;
}

function measured(value: number | null | undefined): value is number {
  return typeof value === "number" && Number.isFinite(value) && value > 0;
}

export function qualityBadge(
  width: number | null | undefined,
  height: number | null | undefined,
  fps: number | null | undefined,
): string | null {
  if (!measured(height)) {
    return null;
  }
  const lines = measured(width) ? Math.min(width, height) : height;
  const label = `${nominalHeight(lines)}p`;
  return measured(fps) ? `${label} · ${Math.round(fps)} FPS` : label;
}

export function streamTitle(source: "screen" | "camera", name: string): string {
  return source === "screen" ? `Écran de ${name}` : `Caméra de ${name}`;
}

export function readStripOpen(read: () => string | null): boolean {
  try {
    return read() !== "0";
  } catch {
    return true;
  }
}

export function writeStripOpen(write: (value: string) => void, open: boolean): void {
  try {
    write(open ? "1" : "0");
  } catch {
    return;
  }
}
