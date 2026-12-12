import * as api from "./apiAll";
import type { DmMessage, Id, SearchFilters, SearchSort } from "./api";
import { get } from "svelte/store";
import { displayName } from "./format";
import { customToken, findCustom, usableEmojis } from "./emoji";
import { tokenizeEmojis, tokenizeMentions } from "./markdown";
import { app, count, dropMessage, embedsOf, findMessage, findUser, loadPins, mentionDirectory, nextSearchEpoch, patchDmMessage, patchMessage, readAttachments, readUsers, run, searchEpoch, text } from "./store";
import type { AppState, Reactors } from "./store";

const SEARCH_PAGE = 25;

export function findDmMessage(state: AppState, messageId: Id): DmMessage | null {
  return (
    state.dmMessages.find((message) => message.id === messageId) ??
    state.dmPins.find((message) => message.id === messageId) ??
    null
  );
}

export async function refreshAttachments(messageId: Id): Promise<boolean> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  try {
    const listed = readAttachments(await api.listAttachments(target.channel_id, messageId));
    app.update((state) =>
      patchMessage(state, messageId, (message) => ({ ...message, attachments: listed })),
    );
    return true;
  } catch {
    return false;
  }
}

export async function fetchReactors(messageId: Id, emoji: string, burst = false): Promise<Reactors | null> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return null;
  }
  try {
    const listed = await api.listReactionUsers(target.channel_id, messageId, emoji, burst);
    return describeReactors(listed);
  } catch {
    return null;
  }
}

export function describeReactors(listed: api.ReactionUsers): Reactors {
  const state = get(app);
  const users = readUsers(listed.users);
  return {
    count: Math.max(count(listed.count), users.length),
    names: users.map((user) => displayName(findUser(state, user.id) ?? user)),
  };
}

export function withEmojiTokens(state: AppState, text: string): string {
  const groups = usableEmojis(state.emojis, state.guilds, state.activeGuildId);
  return tokenizeEmojis(text, (name) => {
    const found = findCustom(groups, name);
    return found === null ? null : customToken(found);
  });
}

export async function reviseMessage(messageId: Id, content: string): Promise<boolean> {
  const target = findMessage(get(app), messageId);
  const body = tokenizeMentions(
    withEmojiTokens(get(app), content.trim()),
    mentionDirectory(get(app)),
  );
  if (target === null || (body === "" && (target.attachments ?? []).length === 0)) {
    return false;
  }
  const outcome = await run(async () => {
    const updated = await api.editMessage(target.channel_id, messageId, body);
    app.update((state) =>
      patchMessage(state, messageId, (message) => ({
        ...message,
        content: updated?.content ?? body,
        edited: true,
        mentions: updated?.mentions ?? message.mentions,
        mention_roles: updated?.mention_roles ?? message.mention_roles,
        mention_everyone: updated?.mention_everyone ?? message.mention_everyone,
        embeds: embedsOf(updated?.embeds),
      })),
    );
    return true;
  });
  return outcome === true;
}

export async function hideEmbeds(messageId: Id): Promise<boolean> {
  const state = get(app);
  const target = findMessage(state, messageId);
  const direct = target === null ? findDmMessage(state, messageId) : null;
  if (target === null && direct === null) {
    return false;
  }
  const hidden = { embeds: [], embeds_suppressed: true };
  const outcome = await run(async () => {
    if (target !== null) {
      await api.suppressEmbeds(target.channel_id, messageId);
      app.update((next) => patchMessage(next, messageId, (message) => ({ ...message, ...hidden })));
    } else if (direct !== null) {
      await api.suppressDmEmbeds(direct.dm_id, messageId);
      app.update((next) => patchDmMessage(next, messageId, (message) => ({ ...message, ...hidden })));
    }
    return true;
  });
  return outcome === true;
}

export async function removeMessage(messageId: Id): Promise<boolean> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return false;
  }
  const outcome = await run(async () => {
    await api.deleteMessage(target.channel_id, messageId);
    app.update((state) => dropMessage(state, messageId));
    return true;
  });
  return outcome === true;
}

export async function togglePin(messageId: Id): Promise<void> {
  const target = findMessage(get(app), messageId);
  if (target === null) {
    return;
  }
  const pinned = target.pinned !== true;
  await run(async () => {
    await api.setPinned(target.channel_id, messageId, pinned);
    app.update((state) => patchMessage(state, messageId, (message) => ({ ...message, pinned })));
    const { pinsOpen, activeChannelId } = get(app);
    if (pinsOpen && activeChannelId === target.channel_id) {
      await loadPins(target.channel_id);
    }
  });
}

export async function runSearch(
  query: string,
  sort: SearchSort,
  filters: SearchFilters = get(app).search.filters ?? {},
  label = get(app).search.label,
): Promise<void> {
  const guildId = get(app).activeGuildId;
  const trimmed = query.trim();
  if (guildId === null || (trimmed === "" && Object.keys(filters).length === 0)) {
    return;
  }
  const epoch = nextSearchEpoch();
  app.update((state) => ({
    ...state,
    search: { open: true, query: trimmed, sort, loading: true, total: 0, hits: [], filters, label },
  }));
  const results = await run(() =>
    api.searchMessages(guildId, { query: trimmed, sort, limit: SEARCH_PAGE, offset: 0, filters }),
  );
  if (epoch !== searchEpoch) {
    return;
  }
  app.update((state) => ({
    ...state,
    search: {
      ...state.search,
      loading: false,
      total: results?.total ?? 0,
      hits: results?.hits ?? [],
    },
  }));
}

export async function searchMore(): Promise<void> {
  const { activeGuildId: guildId, search } = get(app);
  if (guildId === null || !search.open || search.loading || search.hits.length >= search.total) {
    return;
  }
  const epoch = searchEpoch;
  app.update((state) => ({ ...state, search: { ...state.search, loading: true } }));
  const results = await run(() =>
    api.searchMessages(guildId, {
      query: search.query,
      sort: search.sort,
      limit: SEARCH_PAGE,
      offset: search.hits.length,
      filters: search.filters,
    }),
  );
  if (epoch !== searchEpoch) {
    return;
  }
  app.update((state) => {
    const known = new Set(state.search.hits.map((hit) => hit.message.id));
    const fresh = (results?.hits ?? []).filter((hit) => !known.has(hit.message.id));
    return {
      ...state,
      search: {
        ...state.search,
        loading: false,
        total: results?.total ?? state.search.total,
        hits: [...state.search.hits, ...fresh],
      },
    };
  });
}
