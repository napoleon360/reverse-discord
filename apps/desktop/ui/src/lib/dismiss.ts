import type { ActionReturn } from "svelte/action";
import { holds } from "./portal";

export type DismissOptions = {
  active: boolean;
  onclose: () => void;
  outside?: boolean;
  anchors?: () => Array<HTMLElement | null>;
};

export function dismissable(node: HTMLElement, initial: DismissOptions): ActionReturn<DismissOptions> {
  let options = initial;

  function within(target: Node): boolean {
    if (holds(node, target)) {
      return true;
    }
    return (options.anchors?.() ?? []).some((anchor) => anchor !== null && holds(anchor, target));
  }

  function onKeydown(event: KeyboardEvent): void {
    if (!options.active || event.key !== "Escape" || event.defaultPrevented) {
      return;
    }
    const focused = document.activeElement;
    if (focused instanceof Node && focused !== document.body && !within(focused)) {
      return;
    }
    event.stopPropagation();
    options.onclose();
  }

  function onPointer(event: PointerEvent): void {
    if (!options.active || options.outside !== true) {
      return;
    }
    const target = event.target;
    if (target instanceof Node && !within(target)) {
      options.onclose();
    }
  }

  document.addEventListener("keydown", onKeydown, true);
  document.addEventListener("pointerdown", onPointer, true);

  return {
    update(next: DismissOptions) {
      options = next;
    },
    destroy() {
      document.removeEventListener("keydown", onKeydown, true);
      document.removeEventListener("pointerdown", onPointer, true);
    },
  };
}
