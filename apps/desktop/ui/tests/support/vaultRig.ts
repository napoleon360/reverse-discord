import type { Copy, Shelf, VaultBridge } from "../../src/lib/sessionVault.ts";

export const HOME = "https://chat.example.org";
export const WORK = "http://127.0.0.1:9444/rcord";
export type Seat = { server: string; id: string };
export type Granted = { token: string; refresh_token: string; user: { id: string } };

export class Cut extends Error {}

export class Power {
  left = Number.POSITIVE_INFINITY;
  spent = 0;
  trace: string[] = [];

  check(step: string): void {
    if (this.left <= 0) {
      throw new Cut(step);
    }
  }

  use(step: string): void {
    this.check(step);
    this.left -= 1;
    this.spent += 1;
    this.trace.push(step);
  }
}

export class Disk {
  entries = new Map<string, string>();
  readonly history: Map<string, string>[] = [];

  shelf(power: Power): Shelf {
    return {
      getItem: (key) => this.entries.get(key) ?? null,
      setItem: (key, value) => {
        power.use(`note ${key}`);
        this.history.push(new Map(this.entries));
        this.entries.set(key, value);
      },
      removeItem: (key) => {
        if (this.entries.has(key)) {
          power.use(`wipe ${key}`);
          this.history.push(new Map(this.entries));
          this.entries.delete(key);
        }
      },
    };
  }
}

export class Coffer {
  readonly entries = new Map<string, Copy>();
  absent = false;
  full = false;
  mute = false;

  bridge(power: Power): VaultBridge {
    const nameOf = (server: string, id: string): string => {
      if (/[A-Z ]/.test(server)) {
        throw "invalid";
      }
      if (this.mute) {
        throw "unavailable";
      }
      return `${server} ${id}`;
    };
    const write = (name: string, copy: Copy): Copy => {
      if (this.full) {
        throw "refused";
      }
      this.entries.set(name, copy);
      return copy;
    };
    return {
      state: async () => ({ ready: !this.absent }),
      read: async (server, id) => {
        power.use("read");
        return this.entries.get(nameOf(server, id)) ?? null;
      },
      adopt: async (server, id, token) => {
        const name = nameOf(server, id);
        power.use("adopt");
        return this.entries.get(name) ?? write(name, { turn: 0, token });
      },
      store: async (server, id, token, after) => {
        const name = nameOf(server, id);
        power.use("store");
        return write(name, { turn: Math.max(after, this.entries.get(name)?.turn ?? 0, 1_800_000_000_000) + 1, token });
      },
      erase: async (server, id) => {
        const name = nameOf(server, id);
        power.use("erase");
        this.entries.delete(name);
      },
    };
  }
}

export class Instance {
  private serial = 0;
  private readonly tokens = new Map<string, { family: string; seat: string; used: boolean }>();
  readonly revoked = new Set<string>();
  readonly thefts: string[] = [];
  readonly presented: string[] = [];
  down = false;

  private issue(family: string, seat: string): string {
    this.serial += 1;
    const token = this.serial.toString(16).padStart(64, "0");
    this.tokens.set(token, { family, seat, used: false });
    return token;
  }

  signIn({ server, id }: Seat): string {
    this.serial += 1;
    return this.issue(`f${this.serial}`, `${server} ${id}`);
  }

  expire(token: string): void {
    this.tokens.delete(token);
  }

  present({ server, id }: Seat, token: string): Granted | "refused" | "unavailable" {
    if (this.down) {
      return "unavailable";
    }
    this.presented.push(token);
    const known = this.tokens.get(token);
    if (known === undefined || known.seat !== `${server} ${id}` || this.revoked.has(known.family)) {
      return "refused";
    }
    if (known.used) {
      this.revoked.add(known.family);
      this.thefts.push(known.seat);
      return "refused";
    }
    known.used = true;
    return { token: `access ${id}`, refresh_token: this.issue(known.family, known.seat), user: { id } };
  }
}
