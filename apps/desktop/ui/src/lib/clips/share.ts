import { get } from "svelte/store";
import * as api from "../api";
import type { Id } from "../api";
import { forwardTargets } from "../chatActions";
import { begin, discard, post } from "../delivery";
import type { Place, Running } from "../delivery";
import { saveBlob } from "../download";
import { app, dmTitle } from "../store";
import { ClipRefused, insist, insistAsked } from "./render";
import type { AskedPermit, Permit } from "./render";

export type ClipTarget = Place & { name: string; place: string | null };

export type ClipFile = { blob: Blob; name: string; title: string; comment: string };

type SavePicker = (options: {
  suggestedName: string;
  types: { description: string; accept: Record<string, string[]> }[];
}) => Promise<{ createWritable: () => Promise<{ write: (data: Blob) => Promise<void>; close: () => Promise<void>; abort: () => Promise<void> }> }>;

export type SaveSlot = { write: (blob: Blob) => Promise<void> };

export const TITLE_MAX = 100;
export const COMMENT_MAX = 500;
const WATCH_MS = 150;

export function clipFileName(title: string, takenAt: number, extension: "webm" | "gif"): string {
  const slug = title
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "")
    .slice(0, 48)
    .replace(/-$/, "");
  const at = new Date(takenAt);
  const pad = (value: number): string => String(value).padStart(2, "0");
  const stamp = `${at.getFullYear()}-${pad(at.getMonth() + 1)}-${pad(at.getDate())}-${pad(at.getHours())}${pad(at.getMinutes())}${pad(at.getSeconds())}`;
  return `${slug === "" ? "clip" : slug}-${stamp}.${extension}`;
}

export function clipMessage(title: string, comment: string): string {
  const heading = title.trim().slice(0, TITLE_MAX).replace(/([\\*_~`|[\]<>])/g, "\\$1");
  const text = comment.trim().slice(0, COMMENT_MAX);
  const shown = heading === "" || heading.endsWith("*") ? heading : `**${heading}**`;
  return [shown, text].filter((part) => part !== "").join("\n");
}

export async function clipTargets(): Promise<ClipTarget[]> {
  const listed = await forwardTargets();
  const open = listed
    .filter((target) => target.attach !== false)
    .map((target): ClipTarget => ({
      kind: target.kind,
      id: target.channel_id,
      name: target.kind === "channel" ? `#${target.name}` : target.name,
      place: target.guild_name ?? null,
    }));
  const state = get(app);
  const secret = state.dms
    .filter((dm) => dm.is_encrypted === true)
    .map((dm): ClipTarget => ({ kind: "secret", id: dm.id, name: dmTitle(state, dm), place: "Conversation secrète, clip chiffré" }));
  return [...open, ...secret];
}

function describe(failure: unknown): Error {
  if (failure instanceof ClipRefused) {
    return failure;
  }
  if (failure instanceof api.ApiError) {
    if (failure.status === 413) {
      return new Error("Ce clip dépasse la taille permise par cette instance : raccourcissez-le.");
    }
    if (failure.status === 403) {
      return new Error("Vous n'avez pas la permission de joindre des fichiers ici.");
    }
    if (failure.status === 429) {
      return new Error("Trop d'envois : réessayez dans un instant.");
    }
    if (failure.status === 0) {
      return new Error("Serveur injoignable : le clip reste dans vos clips récents.");
    }
  }
  return failure instanceof Error && failure.message !== "" ? failure : new Error("Le clip n'a pas pu être envoyé.");
}

export function shareClip(clip: ClipFile, target: ClipTarget, permit: Permit, ask: AskedPermit, onProgress: (fraction: number) => void): Running {
  const file = new File([clip.blob], clip.name, { type: clip.blob.type });
  let refusal: string | null = null;
  let running: Running | null = null;
  let cancelled = false;
  let unsent: Id | null = null;
  const done = (async (): Promise<string> => {
    await insistAsked(ask);
    if (cancelled) {
      throw new Error("Envoi annulé.");
    }
    running = begin(target, file, onProgress);
    const watch = setInterval(() => {
      refusal ??= permit();
      if (refusal !== null) {
        running?.abort();
      }
    }, WATCH_MS);
    try {
      const attachmentId = await running.done;
      unsent = attachmentId;
      refusal ??= await ask();
      if (refusal !== null) {
        throw new ClipRefused(refusal);
      }
      if (cancelled) {
        throw new Error("Envoi annulé.");
      }
      unsent = null;
      await post(target, clipMessage(clip.title, clip.comment), attachmentId);
      return attachmentId;
    } catch (failure) {
      if (unsent !== null) {
        discard(target, unsent);
      }
      throw refusal !== null ? new ClipRefused(refusal) : cancelled ? new Error("Envoi annulé.") : describe(failure);
    } finally {
      clearInterval(watch);
    }
  })();
  return {
    done,
    abort: () => {
      cancelled = true;
      running?.abort();
    },
  };
}

export async function chooseSaveSlot(name: string, native: boolean, permit: Permit, ask: AskedPermit): Promise<SaveSlot | null> {
  const picker = (window as { showSaveFilePicker?: SavePicker }).showSaveFilePicker;
  const direct: SaveSlot = {
    write: async (blob) => {
      await insistAsked(ask);
      saveBlob(blob, name);
    },
  };
  if (!native || typeof picker !== "function") {
    return direct;
  }
  const gif = name.endsWith(".gif");
  try {
    const handle = await picker.call(window, {
      suggestedName: name,
      types: [{ description: gif ? "Image animée" : "Vidéo WebM", accept: gif ? { "image/gif": [".gif"] } : { "video/webm": [".webm"] } }],
    });
    return {
      write: async (blob) => {
        await insistAsked(ask);
        const writable = await handle.createWritable();
        try {
          insist(permit);
          await writable.write(blob);
          await insistAsked(ask);
          await writable.close();
        } catch (failure) {
          await writable.abort().catch(() => undefined);
          throw failure;
        }
      },
    };
  } catch (failure) {
    if (failure instanceof Error && failure.name === "AbortError") {
      return null;
    }
    return direct;
  }
}
