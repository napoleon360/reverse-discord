import { app } from "./store";

export function perAccount(reset: () => void): void {
  let owner: string | null | undefined;
  app.subscribe(({ user }) => {
    const next = user?.id ?? null;
    const changed = owner !== undefined && owner !== next;
    owner = next;
    if (changed) {
      reset();
    }
  });
}
