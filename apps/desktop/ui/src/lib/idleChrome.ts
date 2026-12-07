import { CINEMA_IDLE_MS, IdleTimer } from "./cinema";

export const FULLSCREEN_IDLE_MS = CINEMA_IDLE_MS;

export type IdleChrome = { active: boolean; delay?: number };

export function idleChrome(node: HTMLElement, initial: IdleChrome) {
  let options = initial;
  const timer = new IdleTimer(options.delay ?? FULLSCREEN_IDLE_MS, (idle) => {
    node.dataset.chromeIdle = idle && options.active ? "true" : "false";
  });
  const wake = (): void => {
    if (options.active) {
      timer.wake();
    }
  };
  const over = (event: PointerEvent): void => {
    const bar = event.target instanceof Element ? event.target.closest("[data-fullscreen-bar]") : null;
    timer.hold("bar", bar !== null && options.active);
    wake();
  };
  const focusIn = (event: FocusEvent): void => {
    const bar = event.target instanceof Element ? event.target.closest("[data-fullscreen-bar]") : null;
    timer.hold("keyboard", bar !== null && options.active);
  };
  node.addEventListener("pointermove", over);
  node.addEventListener("pointerdown", wake);
  node.addEventListener("keydown", wake);
  node.addEventListener("focusin", focusIn);
  node.dataset.chromeIdle = "false";
  if (options.active) {
    timer.wake();
  }
  return {
    update(next: IdleChrome): void {
      const was = options.active;
      options = next;
      if (!next.active) {
        timer.dispose();
        node.dataset.chromeIdle = "false";
      } else if (!was) {
        timer.wake();
      }
    },
    destroy(): void {
      timer.dispose();
      node.removeEventListener("pointermove", over);
      node.removeEventListener("pointerdown", wake);
      node.removeEventListener("keydown", wake);
      node.removeEventListener("focusin", focusIn);
    },
  };
}
