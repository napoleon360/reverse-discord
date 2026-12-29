import { get, writable } from "svelte/store";
import * as api from "./apiAll";
import type { Attachment, DmMessage, Id, Message, ReactionUsers, StickerItem, UploadTarget } from "./apiAll";
import { QUICK_DEFAULTS, rankQuick } from "./chatV2";
import type { ChatPlace } from "./chatOverlay";
import { planForward } from "./notesForward";
import { perAccount } from "./perAccount";
import { app, markedPublic, selectDm, startUpload } from "./store";
import { receiveReadState } from "./sharedActions";
import { pushToast } from "./toasts";

export type Sticker = StickerItem & {
  tags: string;
  width: number;
  height: number;
  size_bytes: number;
  creator_id?: Id | null;
  created_at: number;
};

export type GifResult = {
  key: string;
  title: string;
  url: string;
  preview_url: string;
  width: number;
  height: number;
  source: "instance" | "provider" | "library";
  attachment_id?: Id;
  media?: string;
  library_id?: Id;
  tags?: string[];
  removable?: boolean;
};

export type GifSearch = { provider: string | null; results: GifResult[] };

export type GifFavorite = {
  key: string;
  title: string;
  url: string | null;
  width: number;
  height: number;
  source: "instance" | "provider" | "library";
  attachment_id?: Id;
  media?: string;
  library_id?: Id;
  added_at: number;
  available: boolean;
};

export type ForwardTarget = {
  kind: "channel" | "dm";
  guild_id?: Id;
  guild_name?: string;
  channel_id: Id;
  name: string;
  saved_notes?: boolean;
  attach?: boolean;
};

export const quickReactions = writable<string[]>([...QUICK_DEFAULTS]);
export const myStickers = writable<Sticker[] | null>(null);
export const gifFavorites = writable<GifFavorite[] | null>(null);

let used: Record<string, number> = {};
let ranked: string[] = [];
let quickLoaded: Promise<void> | null = null;
let favoritesLoading: Promise<GifFavorite[]> | null = null;

perAccount(() => {
  used = {};
  ranked = [];
  quickLoaded = null;
  favoritesLoading = null;
  quickReactions.set([...QUICK_DEFAULTS]);
  myStickers.set(null);
  gifFavorites.set(null);
});

function placePath(place: ChatPlace): string {
  return "channelId" in place ? `/channels/${api.idSegment(place.channelId)}` : `/dms/${api.idSegment(place.dmId)}`;
}

function failure(error: unknown, fallback: string): string {
  if (error instanceof api.ApiError) {
    if (error.code === 40077) {
      return "Les messages d'une conversation secrète ne peuvent être ni transférés ni recevoir de transfert.";
    }
    if (error.code === 40078) {
      return "Cet autocollant vient d'un serveur dont vous n'êtes pas membre.";
    }
    if (error.status === 403) {
      return "Vous n'avez pas la permission de faire cela ici.";
    }
    if (error.status === 429) {
      return "Trop de demandes, réessayez dans un instant.";
    }
  }
  return fallback;
}

export function loadQuickReactions(): Promise<void> {
  quickLoaded ??= api
    .request<{ emojis?: unknown }>("GET", "/users/@me/reactions/frequent")
    .then((answer) => {
      ranked = Array.isArray(answer?.emojis) ? answer.emojis.filter((entry): entry is string => typeof entry === "string") : [];
      quickReactions.set(rankQuick(ranked, used));
    })
    .catch(() => {
      quickLoaded = null;
    });
  return quickLoaded;
}

export function noteReaction(emoji: string): void {
  used[emoji] = (used[emoji] ?? 0) + 1;
  quickReactions.set(rankQuick(ranked, used));
}

export async function reactionDetails(place: ChatPlace, messageId: Id): Promise<ReactionUsers[]> {
  const listed = await api.request<ReactionUsers[]>(
    "GET",
    `${placePath(place)}/messages/${api.idSegment(messageId)}/reactions`,
  );
  return Array.isArray(listed) ? listed : [];
}

export async function removeOwnReaction(place: ChatPlace, messageId: Id, emoji: string, burst: boolean): Promise<string | null> {
  try {
    await api.request<unknown>(
      "DELETE",
      `${placePath(place)}/messages/${api.idSegment(messageId)}/reactions/${encodeURIComponent(emoji)}${burst ? "?burst=true" : ""}`,
    );
    return null;
  } catch (error) {
    if (error instanceof api.ApiError && error.status === 404) {
      return null;
    }
    return failure(error, burst ? "Impossible de retirer votre Super Réaction." : "Impossible de retirer votre réaction.");
  }
}

export async function clearReactions(channelId: Id, messageId: Id): Promise<string | null> {
  try {
    await api.request<unknown>(
      "DELETE",
      `/channels/${api.idSegment(channelId)}/messages/${api.idSegment(messageId)}/reactions`,
    );
    app.update((state) => ({
      ...state,
      messages: state.messages.map((message) => (message.id === messageId ? { ...message, reactions: [] } : message)),
    }));
    return null;
  } catch (error) {
    return failure(error, "Impossible de retirer les réactions.");
  }
}

export async function markUnread(place: ChatPlace, messageId: Id): Promise<boolean> {
  try {
    const answer = await api.request<unknown>(
      "POST",
      `${placePath(place)}/messages/${api.idSegment(messageId)}/unread`,
      {},
    );
    receiveReadState(answer);
    return true;
  } catch (error) {
    app.update((state) => ({ ...state, error: failure(error, "Impossible de marquer ce message comme non lu.") }));
    return false;
  }
}

export async function forwardTargets(): Promise<ForwardTarget[]> {
  const listed = await api.request<ForwardTarget[]>("GET", "/users/@me/forward-targets");
  return Array.isArray(listed) ? listed : [];
}

async function copyFile(attachment: Attachment, target: UploadTarget): Promise<Id | null> {
  const url = api.absoluteUrl(attachment.url);
  if (url === null) {
    return null;
  }
  try {
    const response = await fetch(url, { credentials: "omit" });
    if (!response.ok) {
      return null;
    }
    const blob = await response.blob();
    const file = new File([blob], attachment.filename, { type: attachment.content_type ?? blob.type });
    const voice =
      attachment.duration_ms !== undefined && attachment.duration_ms !== null && attachment.waveform
        ? { durationMs: attachment.duration_ms, waveform: attachment.waveform }
        : null;
    const outcome = await startUpload(target, file, () => undefined, voice, attachment.spoiler === true).done;
    return outcome.attachment?.id ?? null;
  } catch {
    return null;
  }
}

export async function forwardMessage(
  place: ChatPlace,
  message: Message | DmMessage,
  target: ForwardTarget,
): Promise<string | null> {
  const destination: UploadTarget = target.kind === "dm" ? { dmId: target.channel_id } : { channelId: target.channel_id };
  const plan = target.attach === false ? { copy: [], skipped: message.attachments ?? [] } : planForward(message.attachments ?? []);
  const attachmentIds: Id[] = [];
  for (const attachment of plan.copy) {
    const copied = await copyFile(attachment, destination);
    if (copied !== null) {
      attachmentIds.push(copied);
    }
  }
  try {
    await api.request<unknown>("POST", `${placePath(place)}/messages/${api.idSegment(message.id)}/forward`, {
      ...(target.kind === "dm" ? { dm_id: target.channel_id } : { channel_id: target.channel_id }),
      attachment_ids: attachmentIds,
    });
  } catch (error) {
    for (const id of attachmentIds) {
      void api.deleteUpload(id).catch(() => undefined);
    }
    return failure(error, "Le transfert a échoué.");
  }
  const skipped = (message.attachments?.length ?? 0) - attachmentIds.length;
  pushToast({
    title: target.saved_notes === true ? "Transféré vers Messages enregistrés" : `Transféré vers ${target.kind === "dm" ? target.name : `#${target.name}`}`,
    body: skipped > 0 ? `${skipped} fichier${skipped > 1 ? "s" : ""} non copié${skipped > 1 ? "s" : ""}.` : "Le message a été transféré.",
    tone: "info",
    action:
      target.kind === "dm"
        ? {
            label: "Ouvrir",
            testid: target.saved_notes === true ? "toast-open-notes" : "toast-open-forward",
            run: () => void selectDm(target.channel_id),
          }
        : null,
  });
  return null;
}

export async function loadStickers(force = false): Promise<Sticker[]> {
  const known = get(myStickers);
  if (known !== null && !force) {
    return known;
  }
  const listed = await api.request<Sticker[]>("GET", "/users/@me/stickers");
  const stickers = Array.isArray(listed) ? listed : [];
  myStickers.set(stickers);
  return stickers;
}

export async function sendSticker(place: ChatPlace, stickerId: Id): Promise<string | null> {
  try {
    const told = "channelId" in place && markedPublic(get(app), place.channelId);
    await api.request<unknown>("POST", `${placePath(place)}/messages`, {
      content: "",
      sticker_ids: [stickerId],
      ...(told ? { public_web: true } : {}),
    });
    return null;
  } catch (error) {
    return failure(error, "L'autocollant n'a pas pu être envoyé.");
  }
}

export async function guildStickers(guildId: Id): Promise<Sticker[]> {
  const listed = await api.request<Sticker[]>("GET", `/guilds/${api.idSegment(guildId)}/stickers`);
  return Array.isArray(listed) ? listed : [];
}

export async function uploadSticker(guildId: Id, name: string, tags: string, file: File): Promise<string | null> {
  try {
    await api.postForm<Sticker>(`/guilds/${api.idSegment(guildId)}/stickers`, { name, tags }, file);
    return null;
  } catch (error) {
    if (error instanceof api.ApiError && error.status === 413) {
      return "Image trop lourde : 512 Ko au maximum.";
    }
    if (error instanceof api.ApiError && error.status === 400) {
      return "Autocollant refusé : PNG, APNG, WebP ou GIF de 1024 × 1024 au plus, nom de 2 à 30 caractères libre sur ce serveur.";
    }
    return failure(error, "L'autocollant n'a pas pu être ajouté.");
  }
}

export async function editSticker(guildId: Id, stickerId: Id, name: string, tags: string): Promise<string | null> {
  try {
    await api.request<Sticker>("PATCH", `/guilds/${api.idSegment(guildId)}/stickers/${api.idSegment(stickerId)}`, {
      name,
      tags,
    });
    return null;
  } catch (error) {
    return failure(error, "Nom déjà pris ou invalide.");
  }
}

export async function deleteSticker(guildId: Id, stickerId: Id): Promise<string | null> {
  try {
    await api.request<void>("DELETE", `/guilds/${api.idSegment(guildId)}/stickers/${api.idSegment(stickerId)}`);
    return null;
  } catch (error) {
    return failure(error, "L'autocollant n'a pas pu être supprimé.");
  }
}

export async function searchGifs(query: string): Promise<GifSearch> {
  const answer = await api.request<GifSearch>("GET", `/gifs/search?q=${encodeURIComponent(query.trim())}`);
  return { provider: answer?.provider ?? null, results: Array.isArray(answer?.results) ? answer.results : [] };
}

export async function loadFavorites(): Promise<GifFavorite[]> {
  const known = get(gifFavorites);
  if (known !== null) {
    return known;
  }
  favoritesLoading ??= api
    .request<GifFavorite[]>("GET", "/users/@me/gif-favorites")
    .then((listed) => {
      const favorites = Array.isArray(listed) ? listed : [];
      gifFavorites.set(favorites);
      return favorites;
    })
    .finally(() => {
      favoritesLoading = null;
    });
  return favoritesLoading;
}

export function favoriteKey(
  attachmentId: Id | null,
  media: string | null,
  favorites: readonly GifFavorite[],
  libraryId: Id | null = null,
): string | null {
  const found = favorites.find(
    (entry) =>
      (attachmentId !== null && entry.attachment_id === attachmentId) ||
      (media !== null && entry.media === media) ||
      (libraryId !== null && entry.library_id === libraryId),
  );
  return found?.key ?? null;
}

export async function toggleFavorite(gif: {
  attachment_id?: Id;
  media?: string;
  library_id?: Id;
  title: string;
  width: number;
  height: number;
}): Promise<string | null> {
  const favorites = await loadFavorites().catch(() => [] as GifFavorite[]);
  const key = favoriteKey(gif.attachment_id ?? null, gif.media ?? null, favorites, gif.library_id ?? null);
  try {
    const listed =
      key === null
        ? await api.request<GifFavorite[]>(
            "PUT",
            "/users/@me/gif-favorites",
            gif.attachment_id !== undefined
              ? { attachment_id: gif.attachment_id, title: gif.title }
              : gif.library_id !== undefined
                ? { library_id: gif.library_id, title: gif.title }
                : { media: gif.media, title: gif.title, width: gif.width, height: gif.height },
          )
        : await api.request<GifFavorite[]>("DELETE", `/users/@me/gif-favorites/${encodeURIComponent(key)}`);
    gifFavorites.set(Array.isArray(listed) ? listed : []);
    return null;
  } catch (error) {
    if (error instanceof api.ApiError && error.status === 400) {
      return "Liste de favoris pleine (100 GIF au plus).";
    }
    return failure(error, "Ce GIF ne peut pas être ajouté aux favoris.");
  }
}

export async function gifFile(url: string, title: string): Promise<File | null> {
  const absolute = api.absoluteUrl(url);
  if (absolute === null) {
    return null;
  }
  try {
    const response = await fetch(absolute, { credentials: "omit" });
    if (!response.ok) {
      return null;
    }
    const blob = await response.blob();
    const webp = blob.type === "image/webp";
    const name = `${(title.trim() || "gif").replace(/[\\/:*?"<>|]+/g, "-").slice(0, 60)}.${webp ? "webp" : "gif"}`;
    return new File([blob], name, { type: webp ? "image/webp" : "image/gif" });
  } catch {
    return null;
  }
}

export function applyChatEvent(event: string, payload: Record<string, unknown>): void {
  if (event === "GIF_FAVORITES_UPDATE" && Array.isArray(payload.favorites)) {
    gifFavorites.set(payload.favorites as GifFavorite[]);
  } else if (event === "GUILD_STICKERS_UPDATE" && Array.isArray(payload.stickers)) {
    const guildId = typeof payload.guild_id === "string" ? payload.guild_id : null;
    const fresh = payload.stickers as Sticker[];
    myStickers.update((known) =>
      known === null || guildId === null ? known : [...known.filter((sticker) => sticker.guild_id !== guildId), ...fresh],
    );
  }
}

export type GifLibrary = {
  mode: "members" | "admins" | "off";
  can_import: boolean;
  results: GifResult[];
  tags: { tag: string; count: number }[];
};

export async function loadLibrary(query: string, tag: string | null): Promise<GifLibrary> {
  const params = new URLSearchParams();
  if (query.trim() !== "") {
    params.set("q", query.trim());
  }
  if (tag !== null) {
    params.set("tag", tag);
  }
  const suffix = params.toString();
  return api.request<GifLibrary>("GET", `/gifs/library${suffix === "" ? "" : `?${suffix}`}`);
}

export async function loadRecentGifs(): Promise<GifResult[]> {
  const listed = await api.request<{ results: GifResult[] }>("GET", "/gifs/recent");
  return Array.isArray(listed.results) ? listed.results : [];
}

export async function importLibraryGif(file: File, title: string, tags: string[]): Promise<GifResult> {
  return api.postForm<GifResult>("/gifs/library", { title, tags: tags.join(",") }, file);
}

export async function removeLibraryGif(libraryId: Id): Promise<string | null> {
  try {
    await api.request<void>("DELETE", `/gifs/library/${api.idSegment(libraryId)}`);
    return null;
  } catch (error) {
    return failure(error, "Ce GIF n'a pas pu être retiré de la bibliothèque.");
  }
}

export function countLibraryUse(libraryId: Id): void {
  void api.request<void>("POST", `/gifs/library/${api.idSegment(libraryId)}/use`, {}).catch(() => undefined);
}
