import { idSegment, request } from "./apiAll";
import type { DmChannel, Id } from "./apiAll";
import { app, run } from "./store";

export async function encryptCalls(dmId: Id, encrypted: boolean): Promise<boolean> {
  const channel = await run(() =>
    request<DmChannel>("PATCH", `/dms/${idSegment(dmId)}`, { call_encrypted: encrypted }),
  );
  if (channel === undefined) {
    return false;
  }
  app.update((state) => ({
    ...state,
    dms: state.dms.map((entry) => (entry.id === channel.id ? channel : entry)),
  }));
  return true;
}
