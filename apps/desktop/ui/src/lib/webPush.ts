import { request } from "./api";
import { DESKTOP } from "./platform";

export type PushSupport = "unsupported" | "insecure" | "denied" | "ready";

export type PushStatus = { support: PushSupport; subscribed: boolean };

function keyBytes(base64url: string): Uint8Array {
  const padded = base64url.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(base64url.length / 4) * 4, "=");
  const raw = atob(padded);
  const bytes = new Uint8Array(raw.length);
  for (let index = 0; index < raw.length; index += 1) {
    bytes[index] = raw.charCodeAt(index);
  }
  return bytes;
}

function support(): PushSupport {
  if (DESKTOP || !("serviceWorker" in navigator) || !("PushManager" in window) || !("Notification" in window)) {
    return "unsupported";
  }
  if (!window.isSecureContext) {
    return "insecure";
  }
  return Notification.permission === "denied" ? "denied" : "ready";
}

async function registration(): Promise<ServiceWorkerRegistration | null> {
  const found = await navigator.serviceWorker.getRegistration();
  return found ?? null;
}

export async function pushStatus(): Promise<PushStatus> {
  const level = support();
  if (level !== "ready") {
    return { support: level, subscribed: false };
  }
  const worker = await registration();
  const current = await worker?.pushManager.getSubscription();
  return { support: level, subscribed: current !== null && current !== undefined };
}

export async function enablePush(): Promise<PushStatus> {
  if (support() !== "ready") {
    return pushStatus();
  }
  const permission = await Notification.requestPermission();
  if (permission !== "granted") {
    return { support: permission === "denied" ? "denied" : "ready", subscribed: false };
  }
  const worker = (await registration()) ?? (await navigator.serviceWorker.ready);
  const { public_key } = await request<{ public_key: string }>("GET", "/push/vapid-public-key");
  const existing = await worker.pushManager.getSubscription();
  const subscription =
    existing ??
    (await worker.pushManager.subscribe({
      userVisibleOnly: true,
      applicationServerKey: keyBytes(public_key) as BufferSource,
    }));
  await request("POST", "/push/subscribe", subscription.toJSON());
  return { support: "ready", subscribed: true };
}

export async function disablePush(): Promise<PushStatus> {
  const worker = await registration();
  const current = await worker?.pushManager.getSubscription();
  if (current) {
    await request("DELETE", "/push/subscribe", { endpoint: current.endpoint }).catch(() => undefined);
    await current.unsubscribe();
  }
  return pushStatus();
}

export function testPush(): Promise<{ subscriptions: number }> {
  return request<{ subscriptions: number }>("POST", "/push/test", {});
}

export const PUSH_LABELS: Readonly<Record<PushSupport, string>> = {
  unsupported: "Indisponible ici : l'application de bureau notifie par Windows, et ce navigateur ne prend pas en charge le push.",
  insecure: "Les notifications push exigent une connexion https.",
  denied: "Les notifications sont bloquées pour ce site dans le navigateur.",
  ready: "Recevez les messages privés et les mentions même quand rcord est fermé.",
};
