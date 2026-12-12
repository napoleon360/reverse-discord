import { get } from "svelte/store";
import * as api from "./apiAll";
import type { Id, InvitePreview } from "./apiAll";
import { NO_LIMIT, reusableInvite } from "./inviteOptions";
import type { InviteSettings, InviteTarget } from "./inviteOptions";
import { app } from "./store";
import { attempt } from "./lateActions";
import type { Attempt } from "./store";

export type IssuedInvite = { code: string; settings: InviteSettings };

type CachedPreview = { at: number; preview: Promise<InvitePreview | null> };

const PREVIEW_TTL_MS = 60_000;
const PREVIEWS_MAX = 200;
const SEND_FAILURES: Partial<Record<number, string>> = {
  403: "Ce destinataire n'accepte pas vos messages",
  404: "Conversation introuvable",
};

const previews = new Map<string, CachedPreview>();

export function forgetInvitePreview(code: string): void {
  previews.delete(code);
}

export function loadInvitePreview(code: string): Promise<InvitePreview | null> {
  const known = previews.get(code);
  if (known !== undefined && Date.now() - known.at < PREVIEW_TTL_MS) {
    return known.preview;
  }
  const preview = api.previewInvite(code).catch((failure: unknown) => {
    if (failure instanceof api.ApiError && failure.status === 404) {
      return null;
    }
    previews.delete(code);
    throw failure;
  });
  previews.delete(code);
  if (previews.size >= PREVIEWS_MAX) {
    const oldest = previews.keys().next();
    if (oldest.done !== true) {
      previews.delete(oldest.value);
    }
  }
  previews.set(code, { at: Date.now(), preview });
  return preview;
}

export function issueInvite(
  guildId: Id,
  settings: InviteSettings,
  fresh: boolean,
): Promise<Attempt<IssuedInvite>> {
  return attempt(
    async () => {
      const selfId = get(app).user?.id ?? null;
      if (!fresh && selfId !== null) {
        const listed = await api.listInvites(guildId);
        const reusable = reusableInvite(listed, selfId, settings, Date.now() / 1000);
        if (reusable !== null) {
          return { code: reusable.code, settings };
        }
      }
      const created = await api.createInvite(guildId, {
        maxUses: settings.maxUses === NO_LIMIT ? undefined : settings.maxUses,
        ttlSecs: settings.ttlSecs === NO_LIMIT ? undefined : settings.ttlSecs,
      });
      return { code: created.code, settings };
    },
    { 429: "Trop d'invitations créées à la suite, réessayez dans quelques minutes" },
  );
}

export function sendInvite(target: InviteTarget, link: string): Promise<Attempt<Id>> {
  return attempt(async () => {
    let dmId = target.dmId;
    if (dmId === null) {
      if (target.userId === null) {
        throw new Error("Destinataire inconnu");
      }
      const channel = await api.openDm([target.userId]);
      app.update((state) =>
        state.dms.some((entry) => entry.id === channel.id)
          ? state
          : { ...state, dms: [channel, ...state.dms] },
      );
      dmId = channel.id;
    }
    await api.sendDmMessage(dmId, link);
    return dmId;
  }, SEND_FAILURES);
}
