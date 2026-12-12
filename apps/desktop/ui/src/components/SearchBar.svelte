<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import type { SearchSort } from "../lib/api";
  import { displayName } from "../lib/format";
  import { threadPanel } from "../lib/panels";
  import {
    addToken,
    describe,
    distinctHint,
    draftAt,
    filtersOf,
    parseTyped,
    resolveToken,
    suggest,
    tokenOf,
  } from "../lib/searchTokens";
  import type { SearchToken, Suggestion, TokenContext } from "../lib/searchTokens";
  import { app } from "../lib/store";
  import { runSearch } from "../lib/messageActions";
  import Icon from "./Icon.svelte";

  type Props = { initial: string; sort: SearchSort; disabled: boolean };

  let { initial, sort, disabled }: Props = $props();

  const LIST_ID = "search-suggestions";

  let value = $state(untrack(() => initial));
  let tokens = $state<SearchToken[]>([]);
  let focused = $state(false);
  let dismissed = $state(false);
  let highlighted = $state(0);
  let navigated = $state(false);
  let input = $state<HTMLInputElement | null>(null);
  let wasOpen = $app.search.open;

  const context = $derived<TokenContext>({
    members: $app.members.map((member) => ({
      id: member.id,
      username: member.username,
      name: displayName(member),
    })),
    channels: $app.channels
      .filter((channel) => channel.kind === "text")
      .map((channel) => ({ id: channel.id, name: channel.name })),
    now: Date.now(),
  });
  const draft = $derived(value === "" ? { kind: null, partial: "", start: 0 } : draftAt(value));
  const suggestions = $derived<Suggestion[]>(draft === null ? [] : suggest(draft, context));
  const listOpen = $derived(focused && !dismissed && !disabled && suggestions.length > 0);
  const empty = $derived(value.trim() === "" && tokens.length === 0);

  $effect(() => {
    void suggestions;
    highlighted = 0;
    navigated = false;
  });

  $effect(() => {
    const open = $app.search.open;
    if (wasOpen && !open) {
      value = "";
      tokens = [];
    }
    wasOpen = open;
  });

  onMount(() => {
    input?.focus();
  });

  function accept(suggestion: Suggestion): void {
    if (draft === null) {
      return;
    }
    const head = value.slice(0, draft.start);
    const token = tokenOf(suggestion);
    if (token === null) {
      value = `${head}${suggestion.value}:`;
    } else {
      tokens = addToken(tokens, token);
      value = head.trimEnd() === "" ? "" : `${head.trimEnd()} `;
    }
    dismissed = false;
    void tick().then(() => input?.focus());
  }

  function settle(): void {
    if (draft === null || draft.kind === null || draft.partial === "") {
      return;
    }
    const token = resolveToken(draft.kind, draft.partial, context);
    if (token !== null) {
      tokens = addToken(tokens, token);
      value = value.slice(0, draft.start);
    }
  }

  function remove(kind: SearchToken["kind"]): void {
    tokens = tokens.filter((token) => token.kind !== kind);
    input?.focus();
  }

  function submit(event: SubmitEvent): void {
    event.preventDefault();
    const typed = parseTyped(value, context);
    let merged = tokens;
    for (const token of typed.tokens) {
      merged = addToken(merged, token);
    }
    tokens = merged;
    value = typed.text;
    dismissed = true;
    if (typed.text.trim() === "" && merged.length === 0) {
      return;
    }
    threadPanel.set(null);
    void runSearch(typed.text, sort, filtersOf(merged), describe(merged, typed.text));
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Backspace" && value === "" && tokens.length > 0) {
      tokens = tokens.slice(0, -1);
      return;
    }
    if (event.key === " ") {
      settle();
      return;
    }
    if (!listOpen) {
      if (event.key === "ArrowDown") {
        dismissed = false;
      }
      return;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      highlighted = (highlighted + step + suggestions.length) % suggestions.length;
      navigated = true;
    } else if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      dismissed = true;
    } else if (event.key === "Tab" || event.key === "Enter") {
      const typing = event.key === "Tab" ? value !== "" : draft?.kind != null;
      const picked = navigated || typing ? suggestions[highlighted] : undefined;
      if (picked !== undefined) {
        event.preventDefault();
        accept(picked);
      }
    }
  }
</script>

<form
  class="search"
  class:filled={tokens.length > 0}
  role="search"
  data-testid="search-bar"
  onsubmit={submit}
>
  {#each tokens as token (token.kind)}
    <span class="pill" data-testid="search-token" data-kind={token.kind}>
      <span class="kind">{token.kind}:</span>
      <span class="label">{token.label}</span>
      <button
        type="button"
        class="drop"
        title="Retirer ce filtre"
        aria-label={`Retirer le filtre ${token.kind}: ${token.label}`}
        onclick={() => remove(token.kind)}
      >
        <Icon name="close" size={12} />
      </button>
    </span>
  {/each}
  <input
    type="search"
    role="combobox"
    bind:this={input}
    bind:value
    maxlength="256"
    placeholder={tokens.length > 0 ? "Ajouter un mot" : "Rechercher dans le serveur"}
    aria-label="Rechercher dans les messages du serveur"
    aria-keyshortcuts="Control+F"
    aria-autocomplete="list"
    aria-expanded={listOpen}
    aria-controls={LIST_ID}
    aria-activedescendant={listOpen ? `${LIST_ID}-${highlighted}` : undefined}
    autocomplete="off"
    data-testid="search-input"
    {disabled}
    onfocus={() => {
      focused = true;
      dismissed = false;
    }}
    onblur={() => (focused = false)}
    oninput={() => (dismissed = false)}
    onkeydown={onKey}
  />
  <button type="submit" title="Rechercher" disabled={empty || disabled}>
    <Icon name="search" size={16} />
    <span class="sr-only">Rechercher</span>
  </button>
  {#if listOpen}
    <ul class="options ui-glass" id={LIST_ID} role="listbox" aria-label="Filtres de recherche">
      {#if draft?.kind === null}
        <li class="heading" role="presentation">Options de recherche</li>
      {/if}
      {#each suggestions as suggestion, index (`${suggestion.kind}:${suggestion.value}`)}
        <li
          id={`${LIST_ID}-${index}`}
          role="option"
          class:active={index === highlighted}
          aria-selected={index === highlighted}
          data-testid="search-suggestion"
          onpointerdown={(event) => {
            event.preventDefault();
            accept(suggestion);
          }}
          onpointerenter={() => (highlighted = index)}
        >
          <span class="name">{suggestion.label}</span>
          {#if distinctHint(suggestion.label, suggestion.hint)}
            <span class="hint">{suggestion.hint}</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</form>

<style>
  .search {
    position: relative;
    display: flex;
    flex: none;
    align-items: center;
    gap: 4px;
    box-sizing: border-box;
    width: 288px;
    max-width: min(560px, 46vw);
    height: 2.125rem;
    padding: 0 3px 0 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    transition:
      border-color var(--transition),
      box-shadow var(--transition);
  }
  .search.filled {
    width: auto;
    min-width: 288px;
    padding-left: 4px;
  }
  .search:hover {
    border-color: var(--border-strong);
  }
  .search:focus-within {
    border-color: var(--brand);
    box-shadow: 0 0 0 3px var(--glow-brand);
  }
  input {
    flex: 1;
    min-width: 72px;
    height: 100%;
    min-height: 0;
    padding: 0;
    border: 0;
    outline: none;
    box-shadow: none;
    background-color: transparent;
    color: var(--text-strong);
  }
  .pill {
    display: inline-flex;
    flex: none;
    align-items: center;
    gap: 4px;
    max-width: 180px;
    height: 1.5rem;
    padding: 0 2px 0 8px;
    border-radius: var(--radius-sm);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
    font-size: 0.75rem;
    line-height: 1;
    white-space: nowrap;
  }
  .kind {
    color: var(--text-accent);
    font-weight: 700;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .drop {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 1.125rem;
    height: 1.125rem;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background-color: transparent;
    color: var(--text-muted);
    cursor: pointer;
  }
  .drop:hover {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  button[type="submit"] {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    position: relative;
    width: 1.75rem;
    height: 1.75rem;
    padding: 0;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: transparent;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition);
  }
  button[type="submit"]:hover:not(:disabled) {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  button[type="submit"]:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .options {
    position: absolute;
    top: calc(100% + 6px);
    right: 0;
    z-index: var(--z-popover);
    display: flex;
    flex-direction: column;
    gap: 2px;
    box-sizing: border-box;
    width: max(100%, 300px);
    max-height: 320px;
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
    list-style: none;
  }
  .heading {
    padding: 4px 8px 2px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.06em;
    text-transform: uppercase;
  }
  .options li[role="option"] {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    padding: 6px 8px;
    border-radius: var(--radius-sm);
    color: var(--text-normal);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .options li.active {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .name {
    overflow: hidden;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .hint {
    flex: none;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  @media (max-width: 1180px) {
    .search {
      width: 200px;
    }
    .search.filled {
      min-width: 200px;
    }
  }
  @media (max-width: 767px) {
    .search,
    .search.filled {
      flex: 1;
      width: auto;
      min-width: 0;
      max-width: none;
      height: 44px;
    }
  }
</style>
