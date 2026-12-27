<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import { absoluteUrl } from "../lib/api";
  import type { Id } from "../lib/api";
  import {
    countLibraryUse,
    favoriteKey,
    gifFavorites,
    gifFile,
    loadFavorites,
    loadLibrary,
    loadRecentGifs,
    loadStickers,
    myStickers,
    removeLibraryGif,
    searchGifs,
    toggleFavorite,
  } from "../lib/chatActions";
  import type { GifLibrary, GifResult, Sticker } from "../lib/chatActions";
  import { GIF_REFUSALS, gifChoice, gifTileTitle, tileKeyAction } from "../lib/gifAttach";
  import { providerCredit } from "../lib/gifTags";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Tab = "gifs" | "favorites" | "stickers";

  type Shelf = "library" | "recent";

  type Tile = {
    key: string;
    title: string;
    url: string;
    preview: string;
    width: number;
    height: number;
    attachment_id?: Id;
    media?: string;
    library_id?: Id;
    removable?: boolean;
  };

  type Props = {
    discreet?: boolean;
    canAttach: boolean;
    stickers: boolean;
    onfile: (file: File) => void;
    onattach?: (file: File) => void;
    canQueue?: boolean;
    onsticker: (stickerId: Id) => void;
    onclose: () => void;
  };

  const SEARCH_DELAY_MS = 300;

  let { discreet = false, canAttach, stickers, onfile, onattach, canQueue = true, onsticker, onclose }: Props = $props();

  const LONG_PRESS_MS = 500;
  const COARSE = typeof matchMedia === "function" && matchMedia("(pointer: coarse)").matches;
  let menuFor = $state<string | null>(null);
  let pressTimer: ReturnType<typeof setTimeout> | null = null;
  let pressedKey: string | null = null;
  let swallowClick = false;
  let releaseTimer: ReturnType<typeof setTimeout> | null = null;
  const RELEASE_CLICK_MS = 300;

  let tab = $state<Tab>(untrack(() => (canAttach ? "gifs" : "stickers")));
  let query = $state("");
  let results = $state<GifResult[] | null>(null);
  let provider = $state<string | null>(null);
  let searchError = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let root = $state<HTMLDivElement | undefined>(undefined);
  let input = $state<HTMLInputElement | undefined>(undefined);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let searchSerial = 0;
  let shelf = $state<Shelf>("library");
  let library = $state<GifLibrary | null>(null);
  let recent = $state<GifResult[] | null>(null);
  let tag = $state<string | null>(null);
  let importing = $state(false);
  let arming = $state<string | null>(null);

  const favorites = $derived($gifFavorites ?? []);
  const favoriteTiles = $derived(
    favorites
      .filter((entry) => entry.available && entry.url !== null)
      .map(
        (entry): Tile => ({
          key: entry.key,
          title: entry.title,
          url: entry.url ?? "",
          preview: entry.url ?? "",
          width: entry.width,
          height: entry.height,
          attachment_id: entry.attachment_id,
          media: entry.media,
          library_id: entry.library_id,
        }),
      ),
  );

  function tilesOf(listed: readonly GifResult[]): Tile[] {
    return listed.map(
      (entry): Tile => ({
        key: entry.key,
        title: entry.title,
        url: entry.url,
        preview: entry.preview_url,
        width: entry.width,
        height: entry.height,
        attachment_id: entry.attachment_id,
        media: entry.media,
        library_id: entry.library_id,
        removable: entry.removable === true,
      }),
    );
  }

  const gifTiles = $derived(tilesOf(results ?? []));
  const libraryTiles = $derived(tilesOf(library?.results ?? []));
  const recentTiles = $derived(tilesOf(recent ?? []));
  const browsing = $derived(query.trim() === "");
  const needle = $derived(query.trim().toLowerCase());
  const stickerGroups = $derived.by(() => {
    const groups = new Map<Id, Sticker[]>();
    for (const sticker of $myStickers ?? []) {
      const matches =
        needle === "" || sticker.name.toLowerCase().includes(needle) || sticker.tags.toLowerCase().includes(needle);
      if (matches) {
        groups.set(sticker.guild_id, [...(groups.get(sticker.guild_id) ?? []), sticker]);
      }
    }
    return [...groups.entries()].map(([guildId, listed]) => ({
      guildId,
      name: $app.guilds.find((guild) => guild.id === guildId)?.name ?? "Serveur",
      stickers: listed,
    }));
  });

  function runSearch(): void {
    const serial = ++searchSerial;
    searchError = null;
    searchGifs(query)
      .then((found) => {
        if (serial === searchSerial) {
          results = found.results;
          provider = found.provider;
        }
      })
      .catch(() => {
        if (serial === searchSerial) {
          results = [];
          searchError = "La recherche de GIF a échoué.";
        }
      });
  }

  function refreshLibrary(): void {
    loadLibrary("", tag)
      .then((loaded) => {
        library = loaded;
      })
      .catch(() => {
        notice = "La bibliothèque GIF n'a pas pu être chargée.";
      });
  }

  function openShelf(next: Shelf): void {
    shelf = next;
    notice = null;
    if (next === "recent" && recent === null) {
      loadRecentGifs()
        .then((loaded) => {
          recent = loaded;
        })
        .catch(() => {
          recent = [];
          notice = "Vos GIF récents n'ont pas pu être chargés.";
        });
    } else if (next === "library" && library === null) {
      refreshLibrary();
    }
  }

  function chooseTag(next: string | null): void {
    tag = tag === next ? null : next;
    refreshLibrary();
  }

  async function forget(tile: Tile): Promise<void> {
    if (tile.library_id === undefined) {
      return;
    }
    if (arming !== tile.key) {
      arming = tile.key;
      return;
    }
    arming = null;
    const issue = await removeLibraryGif(tile.library_id);
    notice = issue;
    if (issue === null) {
      refreshLibrary();
    }
  }

  function imported(): void {
    importing = false;
    tag = null;
    shelf = "library";
    refreshLibrary();
  }

  function onQuery(): void {
    if (tab !== "gifs" || discreet) {
      return;
    }
    if (timer !== null) {
      clearTimeout(timer);
    }
    timer = setTimeout(runSearch, SEARCH_DELAY_MS);
  }

  function choose(next: Tab): void {
    tab = next;
    if (discreet) {
      query = "";
    }
    notice = null;
    if (next === "favorites") {
      void loadFavorites().catch(() => (notice = "Les favoris n'ont pas pu être chargés."));
    } else if (next === "stickers") {
      void loadStickers().catch(() => (notice = "Les autocollants n'ont pas pu être chargés."));
    } else {
      openShelf(shelf);
    }
  }

  async function send(tile: Tile, attach = false): Promise<void> {
    menuFor = null;
    if (busy) {
      return;
    }
    const choice = gifChoice(attach, onattach !== undefined, canQueue);
    if (choice === "unsupported" || choice === "full") {
      notice = GIF_REFUSALS[choice];
      return;
    }
    busy = true;
    const file = await gifFile(tile.url, tile.title);
    busy = false;
    if (file === null) {
      notice = "Ce GIF n'a pas pu être récupéré.";
      return;
    }
    if (tile.library_id !== undefined && !discreet) {
      countLibraryUse(tile.library_id);
    }
    if (choice === "attach" && onattach !== undefined) {
      onattach(file);
    } else {
      onfile(file);
    }
    onclose();
  }

  function clickTile(event: MouseEvent, tile: Tile): void {
    void send(tile, event.shiftKey);
  }

  function swallowRelease(event: MouseEvent): void {
    if (!swallowClick) {
      return;
    }
    swallowClick = false;
    event.preventDefault();
    event.stopPropagation();
  }

  function endPress(): void {
    cancelPress();
    if (!swallowClick) {
      return;
    }
    if (releaseTimer !== null) {
      clearTimeout(releaseTimer);
    }
    releaseTimer = setTimeout(() => {
      releaseTimer = null;
      swallowClick = false;
    }, RELEASE_CLICK_MS);
  }

  function tileKey(event: KeyboardEvent, tile: Tile): void {
    const action = onattach === undefined ? null : tileKeyAction({ key: event.key, shift: event.shiftKey });
    if (action === "attach") {
      event.preventDefault();
      event.stopPropagation();
      void send(tile, true);
    } else if (action === "menu") {
      event.preventDefault();
      menuFor = tile.key;
    }
  }

  function tileMenu(event: MouseEvent, tile: Tile): void {
    event.preventDefault();
    menuFor = tile.key;
  }

  function cancelPress(): void {
    if (pressTimer !== null) {
      clearTimeout(pressTimer);
      pressTimer = null;
    }
    pressedKey = null;
  }

  function startPress(event: PointerEvent, tile: Tile): void {
    swallowClick = false;
    if (event.pointerType !== "touch") {
      return;
    }
    cancelPress();
    pressedKey = tile.key;
    pressTimer = setTimeout(() => {
      pressTimer = null;
      if (pressedKey === tile.key) {
        swallowClick = true;
        menuFor = tile.key;
      }
    }, LONG_PRESS_MS);
  }

  function menuKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      menuFor = null;
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") {
      return;
    }
    event.preventDefault();
    const items = Array.from((event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>("[role='menuitem']"));
    const index = items.findIndex((item) => item === document.activeElement);
    items[(index + (event.key === "ArrowDown" ? 1 : -1) + items.length) % items.length]?.focus();
  }

  function focusMenu(node: HTMLElement): void {
    node.querySelector<HTMLButtonElement>("[role='menuitem']")?.focus();
  }

  async function star(tile: Tile): Promise<void> {
    const issue = await toggleFavorite(tile);
    notice = issue;
  }

  function starred(tile: Tile): boolean {
    return favoriteKey(tile.attachment_id ?? null, tile.media ?? null, favorites, tile.library_id ?? null) !== null;
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopPropagation();
      onclose();
    }
  }

  function onOutside(event: PointerEvent): void {
    if (root !== undefined && event.target instanceof Node && !root.contains(event.target)) {
      const opener = (event.target as HTMLElement).closest?.("[data-testid='gif-button']");
      if (opener === null || opener === undefined) {
        onclose();
      }
    }
  }

  onMount(() => {
    (input ?? root)?.focus();
    void loadFavorites().catch(() => undefined);
    choose(tab);
  });

  onDestroy(() => {
    if (timer !== null) {
      clearTimeout(timer);
    }
    cancelPress();
    if (releaseTimer !== null) {
      clearTimeout(releaseTimer);
    }
  });
</script>

<svelte:window onpointerdown={onOutside} onclickcapture={swallowRelease} />

{#snippet grid(tiles: Tile[], empty: string)}
  {#if tiles.length === 0}
    <p class="empty">{empty}</p>
  {:else}
    <div class="tiles">
      {#each tiles as tile (tile.key)}
        <div class="tile">
          <button
            type="button"
            class="gif"
            title={gifTileTitle(tile.title, onattach !== undefined, COARSE)}
            aria-label={`Envoyer le GIF ${tile.title}`}
            aria-keyshortcuts={onattach === undefined ? undefined : "Shift+Enter"}
            aria-haspopup={onattach === undefined ? undefined : "menu"}
            disabled={busy || !canAttach}
            data-testid="gif-result"
            onclick={(event) => clickTile(event, tile)}
            onkeydown={(event) => tileKey(event, tile)}
            oncontextmenu={onattach === undefined ? undefined : (event) => tileMenu(event, tile)}
            onpointerdown={onattach === undefined ? undefined : (event) => startPress(event, tile)}
            onpointerup={endPress}
            onpointerleave={cancelPress}
            onpointercancel={endPress}
          >
            <img src={absoluteUrl(tile.preview) ?? ""} alt={tile.title} loading="lazy" draggable="false" />
          </button>
          {#if menuFor === tile.key && onattach !== undefined}
            <div class="tile-menu" role="menu" aria-label={`Actions pour ${tile.title}`} tabindex="-1" use:focusMenu onkeydown={menuKey} data-testid="gif-tile-menu">
              <button type="button" role="menuitem" data-testid="gif-send-now" onclick={() => void send(tile)}>Envoyer maintenant</button>
              <button type="button" role="menuitem" disabled={!canQueue} data-testid="gif-attach" onclick={() => void send(tile, true)}>Ajouter au message</button>
            </div>
          {/if}
          <button
            type="button"
            class="star"
            class:on={starred(tile)}
            aria-pressed={starred(tile)}
            aria-label={starred(tile) ? `Retirer ${tile.title} des favoris` : `Ajouter ${tile.title} aux favoris`}
            data-testid="gif-star"
            onclick={() => void star(tile)}
          >
            <Icon name="star" size={14} filled={starred(tile)} />
          </button>
          {#if tile.removable === true}
            <button
              type="button"
              class="forget"
              class:armed={arming === tile.key}
              title={arming === tile.key ? "Cliquer de nouveau pour retirer" : "Retirer de la bibliothèque"}
              aria-label={arming === tile.key ? `Confirmer le retrait de ${tile.title}` : `Retirer ${tile.title} de la bibliothèque`}
              data-testid="gif-library-remove"
              onclick={() => void forget(tile)}
            >
              <Icon name="trash" size={13} />
            </button>
          {/if}
        </div>
      {/each}
    </div>
  {/if}
{/snippet}

<div
  class="gif-picker ui-glass"
  role="dialog"
  aria-label="GIF et autocollants"
  tabindex="-1"
  bind:this={root}
  onkeydown={onKey}
  data-testid="gif-picker"
>
  <div class="tabs" role="tablist" aria-label="Catégories">
    <button type="button" role="tab" aria-selected={tab === "gifs"} class:active={tab === "gifs"} disabled={!canAttach} data-testid="gif-tab-gifs" onclick={() => choose("gifs")}>GIF</button>
    <button type="button" role="tab" aria-selected={tab === "favorites"} class:active={tab === "favorites"} disabled={!canAttach} data-testid="gif-tab-favorites" onclick={() => choose("favorites")}>Favoris</button>
    <button type="button" role="tab" aria-selected={tab === "stickers"} class:active={tab === "stickers"} disabled={!stickers} data-testid="gif-tab-stickers" onclick={() => choose("stickers")}>Autocollants</button>
  </div>
  {#if discreet && tab === "gifs"}
    <p class="ui-alert" data-testid="gif-discreet">
      Conversation secrète : la recherche est coupée, car vos mots partiraient en clair vers le serveur. Il peut encore voir quel GIF vous choisissez ici.
    </p>
  {:else}
    <div class="search">
      <Icon name="search" size={16} />
      <input
        bind:this={input}
        bind:value={query}
        type="search"
        placeholder={tab === "stickers" ? "Chercher un autocollant" : tab === "favorites" ? "Vos GIF favoris" : "Chercher un GIF"}
        aria-label="Rechercher"
        data-testid="gif-search"
        oninput={onQuery}
      />
    </div>
  {/if}
  <div class="scroll">
    {#if onattach !== undefined && tab !== "stickers" && canAttach}
      <p class="attach-hint" data-testid="gif-attach-hint">
        {COARSE
          ? "Touchez pour envoyer, appui long pour l'ajouter au message avec un commentaire."
          : "Cliquez pour envoyer, Maj+clic ou Maj+Entrée pour l'ajouter au message avec un commentaire."}
      </p>
    {/if}
    {#if tab === "gifs" && browsing}
      <div class="shelves" role="group" aria-label="Sources de GIF">
        <button type="button" class="chip" class:on={shelf === "library"} aria-pressed={shelf === "library"} data-testid="gif-shelf-library" onclick={() => openShelf("library")}>Bibliothèque</button>
        <button type="button" class="chip" class:on={shelf === "recent"} aria-pressed={shelf === "recent"} data-testid="gif-shelf-recent" onclick={() => openShelf("recent")}>Récents</button>
        {#if library?.can_import === true && canAttach}
          <button type="button" class="chip add" aria-expanded={importing} data-testid="gif-import-open" onclick={() => (importing = !importing)}>
            <Icon name="plus" size={12} />Importer
          </button>
        {/if}
      </div>
      {#if importing}
        {#await import("./GifLibraryImport.svelte") then loaded}
          <loaded.default onimported={imported} oncancel={() => (importing = false)} />
        {:catch}
          <p class="error" role="alert">Import indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      {/if}
      {#if shelf === "library"}
        {#if library !== null && library.tags.length > 0 && !discreet}
          <div class="tags" role="group" aria-label="Tags de la bibliothèque">
            {#each library.tags as entry (entry.tag)}
              <button type="button" class="chip tag" class:on={tag === entry.tag} aria-pressed={tag === entry.tag} data-testid="gif-tag" onclick={() => chooseTag(entry.tag)}>
                #{entry.tag}<span class="count">{entry.count}</span>
              </button>
            {/each}
          </div>
        {/if}
        {#if library === null}
          <p class="empty">Chargement…</p>
        {:else}
          {@render grid(libraryTiles, library.mode === "off" ? "La bibliothèque GIF de l'instance est désactivée." : "La bibliothèque de l'instance est vide : importez le premier GIF.")}
        {/if}
      {:else if recent === null}
        <p class="empty">Chargement…</p>
      {:else}
        {@render grid(recentTiles, "Les GIF que vous envoyez apparaîtront ici.")}
      {/if}
    {:else if tab === "gifs"}
      {#if results === null}
        <p class="empty">Recherche…</p>
      {:else}
        {@render grid(gifTiles, "Aucun GIF trouvé.")}
        <p class="credit">{providerCredit(provider)}</p>
      {/if}
      {#if searchError !== null}
        <p class="error" role="alert">{searchError}</p>
      {/if}
    {:else if tab === "favorites"}
      {@render grid(
        favoriteTiles.filter((tile) => needle === "" || tile.title.toLowerCase().includes(needle)),
        "Ajoutez des GIF à vos favoris avec l'étoile.",
      )}
    {:else}
      {#if $myStickers === null}
        <p class="empty">Chargement…</p>
      {:else if stickerGroups.length === 0}
        <p class="empty">Aucun autocollant : un serveur peut en ajouter dans Paramètres du serveur → Autocollants.</p>
      {:else}
        {#each stickerGroups as group (group.guildId)}
          <p class="group">{group.name}</p>
          <div class="stickers">
            {#each group.stickers as sticker (sticker.id)}
              <button
                type="button"
                class="sticker"
                title={sticker.tags === "" ? sticker.name : `${sticker.name} — ${sticker.tags}`}
                aria-label={`Envoyer l'autocollant ${sticker.name}`}
                data-testid="sticker-choice"
                onclick={() => onsticker(sticker.id)}
              >
                <img src={absoluteUrl(sticker.url) ?? ""} alt={sticker.name} loading="lazy" draggable="false" />
              </button>
            {/each}
          </div>
        {/each}
      {/if}
    {/if}
    {#if notice !== null}
      <p class="error" role="alert">{notice}</p>
    {/if}
  </div>
</div>

<style>
  .gif-picker {
    position: absolute;
    right: 16px;
    bottom: calc(100% - 8px);
    z-index: 6;
    display: flex;
    flex-direction: column;
    gap: 8px;
    box-sizing: border-box;
    width: min(420px, calc(100vw - 32px));
    height: min(440px, 64vh);
    padding: 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-xl);
    background-color: var(--surface-glass);
    box-shadow: var(--shadow-lg);
    backdrop-filter: blur(var(--blur));
  }
  .tabs {
    display: flex;
    gap: 4px;
  }
  .tabs button {
    flex: 1;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 700;
    cursor: pointer;
  }
  .tabs button.active {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .tabs button:disabled {
    opacity: 0.45;
    cursor: not-allowed;
  }
  .search {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-faint);
  }
  .search input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    color: var(--text-normal);
    font: inherit;
    outline: none;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
  }
  .tiles {
    columns: 2;
    column-gap: 6px;
  }
  .tile {
    position: relative;
    margin-bottom: 6px;
    break-inside: avoid;
  }
  .attach-hint {
    margin: 0 0 8px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .tile-menu {
    position: absolute;
    right: 4px;
    bottom: 4px;
    left: 4px;
    z-index: 2;
    display: flex;
    flex-direction: column;
    padding: 4px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-md);
  }
  .tile-menu button {
    min-height: 36px;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-sm);
    background: none;
    color: var(--text-normal);
    font: inherit;
    font-size: 0.8125rem;
    text-align: left;
    cursor: pointer;
  }
  .tile-menu button:hover,
  .tile-menu button:focus-visible {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .tile-menu button:disabled {
    color: var(--text-faint);
    cursor: not-allowed;
  }
  @media (max-width: 767px) {
    .tile-menu button {
      min-height: 44px;
    }
  }
  .gif {
    display: block;
    width: 100%;
    padding: 0;
    overflow: hidden;
    border: 0;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    cursor: pointer;
  }
  .gif img {
    display: block;
    width: 100%;
    min-height: 60px;
    object-fit: cover;
  }
  .star {
    position: absolute;
    top: 4px;
    right: 4px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background-color: rgba(10, 12, 18, 0.7);
    color: #f3f4f6;
    cursor: pointer;
  }
  .star.on {
    color: #fbbf24;
  }
  .forget {
    position: absolute;
    top: 4px;
    left: 4px;
    display: grid;
    place-items: center;
    width: 26px;
    height: 26px;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background-color: rgba(10, 12, 18, 0.7);
    color: #f3f4f6;
    cursor: pointer;
  }
  .forget.armed {
    background-color: var(--rcord-danger, #dc2626);
  }
  .shelves,
  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-bottom: 8px;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 3px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-pill, 999px);
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
  }
  .chip.on {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .chip.add {
    margin-left: auto;
  }
  .chip .count {
    color: var(--text-muted);
    font-variant-numeric: tabular-nums;
  }
  .chip:focus-visible {
    outline: 2px solid var(--focus-ring, var(--brand));
    outline-offset: 1px;
  }
  .stickers {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(84px, 1fr));
    gap: 6px;
  }
  .sticker {
    aspect-ratio: 1;
    padding: 4px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    cursor: pointer;
  }
  .sticker:hover {
    background-color: var(--bg-selected);
  }
  .sticker img {
    width: 100%;
    height: 100%;
    object-fit: contain;
  }
  .group {
    margin: 6px 0 4px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .empty,
  .credit {
    margin: 8px 2px;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .error {
    margin: 8px 2px;
    color: var(--text-danger);
    font-size: 0.75rem;
  }
</style>
