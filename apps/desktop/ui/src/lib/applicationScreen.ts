import { mount, unmount } from "svelte";
import type { Component } from "svelte";
import { get } from "svelte/store";
import type { ApplicationTarget } from "./admission";
import { app } from "./store";
import { pushToast } from "./toasts";

type Closable = { onclose: () => void };

let shown: Record<string, unknown> | null = null;
let unwatch: (() => void) | null = null;

function reader(): string | null {
  return get(app).user?.id ?? null;
}

function close(): void {
  unwatch?.();
  unwatch = null;
  const current = shown;
  shown = null;
  if (current !== null) {
    void unmount(current);
  }
}

async function open<P extends Closable>(
  load: () => Promise<{ default: Component<P> }>,
  props: Omit<P, "onclose">,
  name: string,
): Promise<void> {
  const owner = reader();
  try {
    const loaded = await load();
    close();
    if (reader() !== owner) {
      return;
    }
    shown = mount(loaded.default, { target: document.body, props: { ...props, onclose: close } as P });
    unwatch = app.subscribe((state) => {
      if ((state.user?.id ?? null) !== owner) {
        close();
      }
    });
  } catch {
    pushToast({
      title: `${name} n'a pas pu s'ouvrir`,
      body: "Vérifiez la connexion au serveur, puis réessayez.",
      tone: "warning",
      action: null,
    });
  }
}

export function openApplication(target: ApplicationTarget): Promise<void> {
  return open(() => import("../components/ApplicationModal.svelte"), { target }, "Le formulaire de candidature");
}

export function openMyApplications(): Promise<void> {
  return open(() => import("../components/MyApplications.svelte"), {}, "La liste de vos candidatures");
}
