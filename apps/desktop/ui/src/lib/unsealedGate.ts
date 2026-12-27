import { mount, unmount } from "svelte";
import type { Id } from "./api";

let pending: ((entering: boolean) => void) | null = null;

export async function askUnsealed(roomId: Id): Promise<boolean> {
  const { default: UnsealedDialog } = await import("../components/UnsealedDialog.svelte");
  pending?.(false);
  return new Promise<boolean>((resolve) => {
    let shown: ReturnType<typeof mount> | null = null;
    const settle = (entering: boolean): void => {
      if (pending !== settle) {
        return;
      }
      pending = null;
      if (shown !== null) {
        void unmount(shown);
      }
      resolve(entering);
    };
    pending = settle;
    shown = mount(UnsealedDialog, { target: document.body, props: { roomId, settle } });
  });
}
