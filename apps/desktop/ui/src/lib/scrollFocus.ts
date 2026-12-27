import type { ActionReturn } from "svelte/action";

export function scrollFocus(node: HTMLElement, label: string): ActionReturn<string> {
  let name = label;
  const sync = (): void => {
    if (node.scrollHeight > node.clientHeight + 1 || node.scrollWidth > node.clientWidth + 1) {
      node.tabIndex = 0;
      node.setAttribute("role", "region");
      node.setAttribute("aria-label", name);
    } else {
      node.removeAttribute("tabindex");
      node.removeAttribute("role");
      node.removeAttribute("aria-label");
    }
  };
  const observer = new ResizeObserver(sync);
  observer.observe(node);
  for (const child of node.children) {
    observer.observe(child);
  }
  sync();
  return {
    update(next: string) {
      name = next;
      sync();
    },
    destroy() {
      observer.disconnect();
    },
  };
}
