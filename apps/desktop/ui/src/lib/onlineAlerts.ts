import { get } from "svelte/store";
import { idSegment, request } from "./api";
import type { Id } from "./api";
import { ONLINE_ALERTS_MAX, onlineAlertsFull } from "./socialText";
import { app, readCloseFriends, run, updateSettings } from "./store";

export const ONLINE_ALERTS_FULL = `Vous suivez déjà ${ONLINE_ALERTS_MAX} amis : retirez-en un pour en suivre un autre`;

export async function setOnlineAlert(userId: Id, on: boolean): Promise<boolean> {
  if (on && onlineAlertsFull(get(app).onlineAlerts, userId)) {
    app.update((state) => ({ ...state, error: ONLINE_ALERTS_FULL }));
    return false;
  }
  const outcome = await run(async () => {
    const listed = await request<unknown>(on ? "PUT" : "DELETE", `/users/@me/online-alerts/${idSegment(userId)}`);
    const onlineAlerts = readCloseFriends(listed);
    app.update((state) => ({ ...state, onlineAlerts, error: null }));
    return true;
  });
  return outcome === true;
}

export function setFriendOnlineAlerts(enabled: boolean): void {
  updateSettings({ ui: { friend_online_alerts: enabled } });
}

export function setMissedDigest(enabled: boolean): void {
  updateSettings({ ui: { missed_digest: enabled } });
}
