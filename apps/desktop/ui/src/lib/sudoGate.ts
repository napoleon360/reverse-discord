import { mount, unmount } from "svelte";

let pending: Promise<boolean> | null = null;

async function prompt(): Promise<boolean> {
  const { default: SudoPrompt } = await import("../components/SudoPrompt.svelte");
  return new Promise<boolean>((resolve) => {
    let shown: ReturnType<typeof mount> | null = null;
    const settle = (confirmed: boolean): void => {
      if (shown !== null) {
        void unmount(shown);
        shown = null;
      }
      resolve(confirmed);
    };
    shown = mount(SudoPrompt, { target: document.body, props: { settle } });
  });
}

export function askSudo(): Promise<boolean> {
  pending ??= prompt()
    .catch(() => false)
    .finally(() => {
      pending = null;
    });
  return pending;
}
