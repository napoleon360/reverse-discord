import type { ActionReturn } from "svelte/action";

export function headerFit(node: HTMLElement, key: string): ActionReturn<string> {
  let need = 0;
  let current = key;
  let queued = false;
  const fit = (): void => {
    const width = node.clientWidth;
    const narrow = need > 0 && width < need;
    node.classList.toggle("narrow", narrow);
    if (!narrow && node.scrollWidth > width + 1) {
      need = node.scrollWidth + 1;
      node.classList.add("narrow");
    }
  };
  const remeasure = (): void => {
    queued = false;
    node.classList.remove("narrow");
    need = 0;
    fit();
  };
  const schedule = (): void => {
    if (!queued) {
      queued = true;
      queueMicrotask(remeasure);
    }
  };
  const resizes = new ResizeObserver(fit);
  const changes = new MutationObserver(schedule);
  resizes.observe(node);
  changes.observe(node, { childList: true, subtree: true, characterData: true });
  window.addEventListener("resize", schedule);
  fit();
  return {
    update(next: string) {
      if (next !== current) {
        current = next;
        schedule();
      }
    },
    destroy() {
      resizes.disconnect();
      changes.disconnect();
      window.removeEventListener("resize", schedule);
    },
  };
}
