import type { ActionReturn } from "svelte/action";
import { get } from "svelte/store";
import { chatStacked } from "./panels";

const PHONE_QUERY = "(max-width: 767px)";
const covering = new Set<HTMLElement>();

export function layeredPanels(): boolean {
  return get(chatStacked) || window.matchMedia(PHONE_QUERY).matches;
}

export function coverConversation(node: HTMLElement): ActionReturn {
  const phone = window.matchMedia(PHONE_QUERY);
  const conversation = node.parentElement?.querySelector<HTMLElement>(":scope > .conversation") ?? null;
  const sync = (): void => {
    if (conversation !== null) {
      conversation.inert = covering.size > 0 && layeredPanels();
    }
  };
  covering.add(node);
  const stop = chatStacked.subscribe(sync);
  phone.addEventListener("change", sync);
  return {
    destroy() {
      covering.delete(node);
      stop();
      phone.removeEventListener("change", sync);
      sync();
    },
  };
}
