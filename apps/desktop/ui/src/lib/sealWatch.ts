import type { Channel, DmChannel } from "./api";
import { noteSeen } from "./sealMemory";
import { app } from "./store";

let watching = false;

export function watchSeals(): void {
  if (watching) {
    return;
  }
  watching = true;
  let channels: Channel[] | null = null;
  let dms: DmChannel[] | null = null;
  app.subscribe((state) => {
    if (state.user === null || (state.channels === channels && state.dms === dms)) {
      return;
    }
    channels = state.channels;
    dms = state.dms;
    noteSeen(state.user.id, [
      ...channels.filter((channel) => channel.voice_encrypted === true).map((channel) => channel.id),
      ...dms.filter((dm) => dm.call_encrypted === true).map((dm) => dm.id),
    ]);
  });
}
