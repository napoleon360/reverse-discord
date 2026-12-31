import { DESKTOP } from "./platform";
import type { SessionVault } from "./sessionVault";

let opened: Promise<SessionVault> | null = null;
let vault: SessionVault | null = null;

export function sessionVault(): Promise<SessionVault> | null {
  if (!DESKTOP) {
    return null;
  }
  opened ??= import("./sessionVault").then((loaded) => (vault = loaded.openVault()));
  return opened;
}

export function vaultHolds(server: string, id: string | null): boolean {
  return vault !== null && vault.holds(server, id);
}

export function vaultIssue(): Error | null {
  return vault && vault.issue;
}

export function releaseSession(server: string, id: string | null, decided = true): void {
  if (id !== null) {
    void sessionVault()?.then((found) => found.release(server, id, decided));
  }
}
