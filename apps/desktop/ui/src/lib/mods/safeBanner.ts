import { mount, unmount } from "svelte";
import SafeModeBanner from "../../components/mods/SafeModeBanner.svelte";

let instance: ReturnType<typeof mount> | null = null;
let host: HTMLElement | null = null;

export function syncSafeBanner(on: boolean): void {
  if (on && instance === null) {
    host = document.createElement("div");
    host.className = "rcord-safe-banner-host";
    document.body.append(host);
    instance = mount(SafeModeBanner, { target: host });
    return;
  }
  if (!on && instance !== null) {
    void unmount(instance);
    instance = null;
    host?.remove();
    host = null;
  }
}
