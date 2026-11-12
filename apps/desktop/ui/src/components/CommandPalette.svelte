<script lang="ts">
  import { tick } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { app, dmTitle, goToChannel, selectDm, selectGuild } from "../lib/store";

  type Props = { onclose: () => void };

  type Entry = {
    key: string;
    kind: "channel" | "dm" | "guild";
    label: string;
    detail: string;
    haystack: string;
    go: () => void;
  };

  const LIMIT = 40;
  const KIND_ORDER: Readonly<Record<Entry["kind"], number>> = { channel: 0, dm: 1, guild: 2 };
  const KIND_LABELS: Readonly<Record<Entry["kind"], string>> = {
    channel: "Salon",
    dm: "Message privé",
    guild: "Serveur",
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
    return listed;
  });

  const results = $derived.by((): Entry[] => {
    const needle = fold(query.trim().replace(/^[#@]\s{0,8}/, ""));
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

<div class="overlay">
  <button type="button" class="backdrop" aria-label="Fermer la palette de navigation" onclick={onclose}
  ></button>
  <div
    class="panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="palette-title"
    data-testid="command-palette"
    use:focusTrap
  >
    <h2 id="palette-title" class="title">Aller à un salon, un serveur ou un message privé</h2>
    <input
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
    <p class="hint">
      Flèches haut et bas pour choisir, Entrée pour y aller, Échap pour fermer.
    </p>
  </div>
</div>

<style>
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 40;
    display: flex;
    align-items: flex-start;
    justify-content: center;
    padding-top: 12vh;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: var(--overlay);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 10px;
    width: min(560px, calc(100vw - 32px));
    max-height: 70vh;
    padding: 16px;
    border-radius: 10px;
    background: var(--bg-primary);
    box-shadow: 0 16px 48px var(--shadow-high);
  }
  .title {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  input {
    padding: 10px 12px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
    font-size: 1rem;
  }
  .results {
    flex: 1;
    min-height: 0;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  li[role="option"] {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    border-radius: 6px;
    color: var(--text-normal);
    cursor: pointer;
  }
  li[role="option"].active {
    background: var(--bg-selected);
    color: var(--text-selected);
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
  li[role="option"].active .detail {
    color: var(--text-normal);
  }
  .empty {
    padding: 8px 10px;
    color: var(--text-faint);
  }
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  @media (max-width: 767px) {
    .overlay {
      padding-top: 16px;
    }
    li[role="option"] {
      min-height: 44px;
      justify-content: center;
    }
  }
</style>
