import type { Action, ActionReturn } from "svelte/action";
import type { FormatFieldOptions } from "./formatAction";
import type { FormatTarget } from "./formatKeys";

export const formatField: Action<FormatTarget> = (field) => {
  const node: HTMLElement = field;
  let held: ActionReturn<FormatFieldOptions> | null = null;
  let busy = false;
  let gone = false;

  const attach = (): void => {
    if (busy || held !== null) {
      return;
    }
    busy = true;
    void import("./formatAction")
      .then((loaded) => {
        if (!gone) {
          held = loaded.formatField(field, undefined) ?? null;
        }
      })
      .catch(() => undefined)
      .finally(() => (busy = false));
  };

  node.addEventListener("focus", attach);
  attach();

  return {
    destroy() {
      gone = true;
      node.removeEventListener("focus", attach);
      held?.destroy?.();
    },
  };
};

export function previewMarkdown(field: HTMLTextAreaElement): void {
  field.focus({ preventScroll: true });
  void import("./formatAction")
    .then((loaded) => loaded.previewMarkdown(field))
    .catch(() => undefined);
}
