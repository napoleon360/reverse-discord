import { mount, unmount } from "svelte";
import type { Component } from "svelte";
import type { ApplicationTarget } from "./admission";
import { pushToast } from "./toasts";

type Closable = { onclose: () => void };

let shown: Record<string, unknown> | null = null;

function close(): void {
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
  try {
    const loaded = await load();
    close();
    shown = mount(loaded.default, { target: document.body, props: { ...props, onclose: close } as P });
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
