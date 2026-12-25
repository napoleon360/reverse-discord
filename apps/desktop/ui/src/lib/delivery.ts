import { get } from "svelte/store";
import * as api from "./api";
import type { DmChannel, Id } from "./api";
import { app } from "./store";

export type Place = { kind: "channel" | "dm" | "secret"; id: Id };

export type Running = { done: Promise<Id>; abort: () => void };

export class DeliveryRefused extends Error {}

function secretChannel(id: Id): DmChannel | undefined {
  return get(app).dms.find((dm) => dm.id === id && dm.is_encrypted === true);
}

export function dmPlace(id: Id): Place {
  return { kind: secretChannel(id) === undefined ? "dm" : "secret", id };
}

export function begin(place: Place, file: File, onProgress: (fraction: number) => void = () => undefined): Running {
  if (place.kind !== "secret") {
    const handle = api.uploadFile(place.kind === "dm" ? { dmId: place.id } : { channelId: place.id }, file, onProgress);
    return { done: handle.done.then((attachment) => attachment.id), abort: handle.abort };
  }
  let stopped = false;
  let halt: () => void = () => {
    stopped = true;
  };
  const done = import("./secretDm").then(async (secret) => {
    const channel = secretChannel(place.id);
    if (channel === undefined || stopped) {
      throw new DeliveryRefused("Cette conversation secrète n'est plus disponible.");
    }
    if ((await secret.provisionIdentity()) !== "ready") {
      throw new DeliveryRefused("Votre clé de chiffrement n'est pas prête : ouvrez cette conversation secrète, puis recommencez l'envoi.");
    }
    if (stopped) {
      throw new DeliveryRefused("Envoi annulé.");
    }
    const task = secret.startSecretUpload(channel, file, onProgress);
    halt = task.abort;
    const outcome = await task.done;
    if (outcome.attachment === null) {
      throw new DeliveryRefused(outcome.error ?? "Envoi impossible");
    }
    return outcome.attachment.id;
  });
  return { done, abort: () => halt() };
}

export async function post(place: Place, content: string, attachmentId: Id): Promise<void> {
  if (place.kind === "channel") {
    await api.sendMessage(place.id, content, null, [attachmentId]);
    return;
  }
  if (place.kind === "dm") {
    await api.sendDmMessage(place.id, content, null, [attachmentId]);
    return;
  }
  const channel = secretChannel(place.id);
  if (channel === undefined) {
    throw new DeliveryRefused("Cette conversation secrète n'est plus disponible.");
  }
  const { sendSecretMessage } = await import("./secretDm");
  const sent = await sendSecretMessage(channel, content, {}, [attachmentId]);
  if (sent !== true) {
    throw new DeliveryRefused(
      typeof sent === "string"
        ? sent.replace("(panneau ci-dessus)", "depuis cette conversation").replace("le panneau ci-dessus", "cette conversation secrète")
        : "Le message n'a pas pu être envoyé.",
    );
  }
}

export function discard(place: Place, attachmentId: Id): void {
  void api.deleteUpload(attachmentId).catch(() => undefined);
  if (place.kind === "secret") {
    void import("./secretDm").then((secret) => secret.forgetSecretUpload(attachmentId)).catch(() => undefined);
  }
}

export function refusalOf(failure: unknown): string | null {
  return failure instanceof DeliveryRefused || failure instanceof api.PlaintextRefused ? failure.message : null;
}

export async function deliver(place: Place, file: File, content: string): Promise<void> {
  const attachmentId = await begin(place, file).done;
  try {
    await post(place, content, attachmentId);
  } catch (failure) {
    if (refusalOf(failure) !== null) {
      discard(place, attachmentId);
    }
    throw failure;
  }
}
