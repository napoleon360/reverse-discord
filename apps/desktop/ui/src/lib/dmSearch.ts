import { get } from "svelte/store";
import * as api from "./apiAll";
import type { Id, SearchFilters, SearchSort } from "./apiAll";
import { displayName } from "./format";
import { filtersOf, parseTyped } from "./searchTokens";
import { app, closedDmSearch, run } from "./store";

const PAGE = 25;

let epoch = 0;

function criteria(query: string, dmId: Id | null): { text: string; filters: SearchFilters } {
  const state = get(app);
  const people = state.dms
    .filter((dm) => dmId === null || dm.id === dmId)
    .flatMap((dm) => dm.recipients);
  const members = new Map(
    people.map((user) => [user.id, { id: user.id, username: user.username, name: displayName(user) }]),
  );
  const parsed = parseTyped(query, { members: [...members.values()], channels: [], now: Date.now() });
  const filters: SearchFilters = filtersOf(parsed.tokens);
  delete filters.channel_id;
  return { text: parsed.text, filters };
}

export async function runDmSearch(query: string, sort: SearchSort, dmId: Id | null): Promise<void> {
  const trimmed = query.trim();
  if (trimmed === "") {
    return;
  }
  epoch += 1;
  const current = epoch;
  app.update((state) => ({
    ...state,
    dmPinsOpen: false,
    dmPins: [],
    dmSearch: { open: true, query: trimmed, sort, loading: true, total: 0, hits: [], dmId },
  }));
  const { text, filters } = criteria(trimmed, dmId);
  const results = await run(() =>
    api.searchDmMessages({ query: text, sort, dmId, limit: PAGE, offset: 0, filters }),
  );
  if (current !== epoch || !get(app).dmSearch.open) {
    return;
  }
  app.update((state) => ({
    ...state,
    dmSearch: {
      ...state.dmSearch,
      loading: false,
      total: results?.total ?? 0,
      hits: results?.hits ?? [],
    },
  }));
}

export async function resortDmSearch(sort: SearchSort): Promise<void> {
  const { dmSearch } = get(app);
  if (dmSearch.open) {
    await runDmSearch(dmSearch.query, sort, dmSearch.dmId);
  }
}

export async function dmSearchMore(): Promise<void> {
  const { dmSearch } = get(app);
  if (!dmSearch.open || dmSearch.loading || dmSearch.hits.length >= dmSearch.total) {
    return;
  }
  const current = epoch;
  app.update((state) => ({ ...state, dmSearch: { ...state.dmSearch, loading: true } }));
  const { text, filters } = criteria(dmSearch.query, dmSearch.dmId);
  const results = await run(() =>
    api.searchDmMessages({
      query: text,
      sort: dmSearch.sort,
      dmId: dmSearch.dmId,
      limit: PAGE,
      offset: dmSearch.hits.length,
      filters,
    }),
  );
  if (current !== epoch || !get(app).dmSearch.open) {
    return;
  }
  app.update((state) => {
    const known = new Set(state.dmSearch.hits.map((hit) => hit.message.id));
    const fresh = (results?.hits ?? []).filter((hit) => !known.has(hit.message.id));
    return {
      ...state,
      dmSearch: {
        ...state.dmSearch,
        loading: false,
        total: results?.total ?? state.dmSearch.total,
        hits: [...state.dmSearch.hits, ...fresh],
      },
    };
  });
}

export function closeDmSearch(): void {
  epoch += 1;
  app.update((state) => ({ ...state, dmSearch: closedDmSearch() }));
}
