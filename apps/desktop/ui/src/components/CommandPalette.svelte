<script lang="ts">
  import { tick } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { getBaseUrl } from "../lib/api";
  import { messageLinkTarget, messagePathTarget } from "../lib/messageLinks";
  import { app, dmTitle, selectDm, selectGuild } from "../lib/store";
  import { goToChannel } from "../lib/accountActions";
  import { showSaved } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";

  type Props = { onclose: () => void };

  type Entry = {
    key: string;
    kind: "channel" | "dm" | "guild" | "view";
    label: string;
    detail: string;
    haystack: string;
    go: () => void;
  };

  const LIMIT = 40;
  const KIND_ORDER: Readonly<Record<Entry["kind"], number>> = { channel: 0, dm: 1, guild: 2, view: 3 };
  const KIND_LABELS: Readonly<Record<Entry["kind"], string>> = {
    channel: "Salon",
    dm: "Message privé",
    guild: "Serveur",
    view: "Vue",
  };

  let { onclose }: Props = $props();

  let query = $state("");
  let selected = $state(0);
  let list = $state<HTMLUListElement | undefined>(undefined);

  function fold(value: string): string {
    return value.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
  }

  const entries = $derived.by((): Entry[] => {
    const guildNames = new Map($app.guilds.map((guild) => [guild.id, guild.name]));
    const channels = new Map<string, { id: string; guild_id: string; name: string }>();
    for (const channel of $app.channelIndex) {
      channels.set(channel.id, channel);
    }
    for (const channel of $app.channels) {
      if (channel.kind === "text") {
        channels.set(channel.id, channel);
      }
    }
    const listed: Entry[] = [];
    for (const channel of channels.values()) {
      const guildName = guildNames.get(channel.guild_id);
      if (guildName === undefined) {
        continue;
      }
      listed.push({
        key: `channel:${channel.id}`,
        kind: "channel",
        label: `# ${channel.name}`,
        detail: guildName,
        haystack: fold(`${channel.name} ${guildName}`),
        go: () => void goToChannel(channel.guild_id, channel.id),
      });
    }
    for (const dm of $app.dms) {
      const title = dmTitle($app, dm);
      listed.push({
        key: `dm:${dm.id}`,
        kind: "dm",
        label: `@ ${title}`,
        detail: dm.is_group ? "Groupe privé" : "Message privé",
        haystack: fold(title),
        go: () => void selectDm(dm.id),
      });
    }
    for (const guild of $app.guilds) {
      listed.push({
        key: `guild:${guild.id}`,
        kind: "guild",
        label: guild.name,
        detail: "Serveur",
        haystack: fold(guild.name),
        go: () => void selectGuild(guild.id),
      });
    }
    listed.push({
      key: "view:saved",
      kind: "view",
      label: "Signets",
      detail: "Messages et fichiers marqués",
      haystack: fold("signets favoris marques"),
      go: showSaved,
    });
    listed.push({
      key: "view:notes",
      kind: "view",
      label: "Messages enregistrés",
      detail: "Bloc-notes privé",
      haystack: fold("messages enregistres bloc-notes notes privees"),
      go: () => void import("../lib/savedNotes").then((loaded) => loaded.openSavedNotes()),
    });
    return listed;
  });

  const results = $derived.by((): Entry[] => {
    const pasted = query.trim();
    const linked = messageLinkTarget(pasted, getBaseUrl()) ?? messagePathTarget(pasted);
    if (linked !== null) {
      return [
        {
          key: "link:message",
          kind: "view",
          label: "Aller au message lié",
          detail: linked.guildId === null ? "Lien vers un message privé" : "Lien vers un message de salon",
          haystack: "",
          go: () => void import("../lib/linkNav").then((loaded) => loaded.followMessageLink(linked)),
        },
      ];
    }
    const needle = fold(pasted.replace(/^[#@]\s{0,8}/, ""));
    const activeGuild = $app.activeGuildId;
    const scored: Array<{ entry: Entry; rank: number }> = [];
    for (const entry of entries) {
      let rank: number;
      if (needle === "") {
        rank = entry.kind === "channel" && channelInGuild(entry, activeGuild) ? 0 : 1;
      } else {
        const name = fold(entry.label.replace(/^[#@]\s{0,8}/, ""));
        if (name.startsWith(needle)) {
          rank = 0;
        } else if (name.split(/[\s_.-]+/).some((word) => word.startsWith(needle))) {
          rank = 1;
        } else if (entry.haystack.includes(needle)) {
          rank = 2;
        } else {
          continue;
        }
      }
      scored.push({ entry, rank });
    }
    return scored
      .sort(
        (left, right) =>
          left.rank - right.rank ||
          KIND_ORDER[left.entry.kind] - KIND_ORDER[right.entry.kind] ||
          left.entry.label.localeCompare(right.entry.label, "fr"),
      )
      .slice(0, LIMIT)
      .map((item) => item.entry);
  });

  const active = $derived(Math.min(selected, Math.max(results.length - 1, 0)));
  const activeId = $derived(results.length === 0 ? undefined : `palette-option-${active}`);

  function channelInGuild(entry: Entry, guildId: string | null): boolean {
    if (guildId === null) {
      return false;
    }
    const id = entry.key.slice("channel:".length);
    return $app.channels.some((channel) => channel.id === id && channel.guild_id === guildId);
  }

  function choose(entry: Entry | undefined): void {
    if (entry === undefined) {
      return;
    }
    onclose();
    entry.go();
  }

  function move(step: number): void {
    if (results.length === 0) {
      return;
    }
    selected = (active + step + results.length) % results.length;
    void tick().then(() => {
      list?.querySelector(`#palette-option-${selected}`)?.scrollIntoView({ block: "nearest" });
    });
  }

  function onInput(): void {
    selected = 0;
  }

  function onInputKey(event: KeyboardEvent): void {
    if (event.key === "ArrowDown") {
      event.preventDefault();
      move(1);
    } else if (event.key === "ArrowUp") {
      event.preventDefault();
      move(-1);
    } else if (event.key === "Home" && event.ctrlKey) {
      event.preventDefault();
      selected = 0;
    } else if (event.key === "Enter" && !event.isComposing) {
      event.preventDefault();
      choose(results[active]);
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay top">
  <button type="button" class="ui-backdrop" aria-label="Fermer la palette de navigation" onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="palette-title"
    data-testid="command-palette"
    use:focusTrap
  >
    <h2 id="palette-title" class="title"><Icon name="search" size={14} />Aller à un salon, un serveur ou un message privé</h2>
    <input
      class="ui-field"
      type="text"
      role="combobox"
      aria-expanded="true"
      aria-controls="palette-list"
      aria-autocomplete="list"
      aria-activedescendant={activeId}
      aria-label="Rechercher un salon, un serveur ou un message privé"
      placeholder="Où voulez-vous aller ?"
      autocomplete="off"
      spellcheck="false"
      data-testid="palette-input"
      bind:value={query}
      oninput={onInput}
      onkeydown={onInputKey}
    />
    <ul class="results" id="palette-list" role="listbox" aria-label="Destinations" bind:this={list}>
      {#each results as entry, index (entry.key)}
        <li
          id={`palette-option-${index}`}
          role="option"
          tabindex="-1"
          class:active={index === active}
          aria-selected={index === active}
          data-testid="palette-option"
          data-kind={entry.kind}
          data-key={entry.key}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => choose(entry)}
          onkeydown={onInputKey}
        >
          <span class="label">{entry.label}</span>
          <span class="detail">{KIND_LABELS[entry.kind]} · {entry.detail}</span>
        </li>
      {:else}
        <li class="empty" role="presentation">Aucune destination ne correspond.</li>
      {/each}
    </ul>
    <p class="ui-hint">
      Flèches haut et bas pour choisir, Entrée pour y aller, Échap pour fermer.
    </p>
  </div>
</div>

<style>
  .top {
    z-index: calc(var(--z-modal) + 10);
    align-items: flex-start;
    padding-top: 12vh;
  }
  .title {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .results {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .label {
    overflow: hidden;
    font-size: 0.9375rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .detail {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .panel {
    gap: 10px;
    width: min(580px, 100%);
    max-height: min(520px, 100%);
    padding: 14px;
  }
  .title {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-muted);
  }
  .panel input {
    min-height: 2.75rem;
    font-size: 1rem;
  }
  li[role="option"] {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 12px;
    border-radius: var(--radius-md);
    color: var(--text-normal);
    cursor: pointer;
    transition: background-color var(--transition);
  }
  li[role="option"]:hover {
    background-color: var(--bg-hover);
  }
  li[role="option"].active {
    background-color: var(--bg-selected);
    color: var(--text-selected);
    box-shadow: inset 2px 0 0 var(--brand);
  }
  li[role="option"].active .detail {
    color: var(--text-normal);
  }
  .empty {
    padding: 16px 12px;
    color: var(--text-faint);
    text-align: center;
  }
  @media (max-width: 767px) {
    .top {
      padding-top: 16px;
    }
    .panel input {
      min-height: 44px;
    }
    li[role="option"] {
      min-height: 44px;
      justify-content: center;
    }
  }
</style>
