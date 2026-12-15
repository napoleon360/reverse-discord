<script lang="ts">
  import { onMount, tick, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { emojiUrl } from "../lib/api";
  import type { Id, ReactionUsers } from "../lib/api";
  import { clearReactions, reactionDetails, removeOwnReaction } from "../lib/chatActions";
  import type { ChatPlace } from "../lib/chatOverlay";
  import { avatarPicture, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app } from "../lib/store";
  import { withoutReactor } from "../lib/superReactions";
  import { tabTarget } from "../lib/tabKeys";
  import Icon from "./Icon.svelte";

  type Props = {
    place: ChatPlace;
    messageId: Id;
    emoji: string | null;
    burst?: boolean;
    moderate: boolean;
    onclose: () => void;
  };

  const CUSTOM = /^<(a?):([A-Za-z0-9_]{2,32}):(\d{1,20})>$/;

  let props: Props = $props();
  const place = untrack(() => props.place);
  const messageId = untrack(() => props.messageId);
  const moderate = untrack(() => props.moderate) && "channelId" in place;

  let listed = $state<ReactionUsers[] | null>(null);
  let chosen = $state<string | null>(untrack(() => props.emoji));
  let superKind = $state(untrack(() => props.burst === true));
  let failure = $state<string | null>(null);
  let confirming = $state(false);
  let busy = $state(false);
  let removing = $state(false);
  let dialog = $state<HTMLDivElement | undefined>(undefined);

  const selfId = $derived($app.user?.id ?? null);
  const shown = $derived((listed ?? []).filter((entry) => (entry.burst === true) === superKind));
  const current = $derived(shown.find((entry) => entry.emoji === chosen) ?? shown[0] ?? null);
  const total = $derived((listed ?? []).reduce((sum, entry) => sum + entry.count, 0));
  const superTotal = $derived((listed ?? []).filter((entry) => entry.burst === true).reduce((sum, entry) => sum + entry.count, 0));
  const normalTotal = $derived(total - superTotal);

  async function removeMine(): Promise<void> {
    if (current === null || selfId === null || removing) {
      return;
    }
    const emoji = current.emoji;
    const burst = superKind;
    removing = true;
    failure = null;
    const issue = await removeOwnReaction(place, messageId, emoji, burst);
    removing = false;
    if (issue !== null) {
      failure = issue;
      return;
    }
    listed = withoutReactor(listed ?? [], emoji, burst, selfId);
    if (!shown.some((entry) => entry.emoji === chosen)) {
      chosen = shown[0]?.emoji ?? null;
    }
    await tick();
    dialog?.querySelector<HTMLElement>('[role="tab"][aria-selected="true"], .ui-dialog-foot button:last-child')?.focus();
  }

  function chooseKind(burst: boolean): void {
    superKind = burst;
    if (!shown.some((entry) => entry.emoji === chosen)) {
      chosen = shown[0]?.emoji ?? null;
    }
  }

  onMount(() => {
    reactionDetails(place, messageId)
      .then((found) => {
        listed = found;
        const wanted = found.filter((entry) => (entry.burst === true) === superKind);
        if (wanted.length === 0 && superKind && props.emoji === null) {
          superKind = false;
        }
        const visible = found.filter((entry) => (entry.burst === true) === superKind);
        if (chosen === null || !visible.some((entry) => entry.emoji === chosen)) {
          chosen = visible[0]?.emoji ?? null;
        }
      })
      .catch(() => {
        listed = [];
        failure = "Les réactions n'ont pas pu être chargées.";
      });
  });

  function custom(emoji: string): { id: Id; name: string; animated: boolean } | null {
    const found = CUSTOM.exec(emoji);
    return found === null ? null : { id: found[3], name: found[2], animated: found[1] === "a" };
  }

  function emojiName(emoji: string): string {
    const found = custom(emoji);
    return found === null ? emoji : `:${found.name}:`;
  }

  async function clearAll(): Promise<void> {
    if (!confirming) {
      confirming = true;
      return;
    }
    if (!("channelId" in place) || busy) {
      return;
    }
    busy = true;
    const issue = await clearReactions(place.channelId, messageId);
    busy = false;
    if (issue === null) {
      props.onclose();
    } else {
      failure = issue;
      confirming = false;
    }
  }

  async function moveTab(event: KeyboardEvent, count: number, index: number, pick: (next: number) => void): Promise<void> {
    const next = tabTarget(count, index, event.key);
    if (next === null) {
      return;
    }
    event.preventDefault();
    const list = (event.currentTarget as HTMLElement).closest('[role="tablist"]');
    pick(next);
    await tick();
    list?.querySelectorAll<HTMLElement>('[role="tab"]')[next]?.focus();
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      props.onclose();
    }
  }
  let hoveredPerson = $state<string | null>(null);
</script>

<svelte:window onkeydown={onKey} />

{#snippet glyph(emoji: string)}
  {@const found = custom(emoji)}
  {#if found !== null}
    <img class="glyph" src={emojiUrl(found.id, found.animated)} alt={`:${found.name}:`} />
  {:else}
    <span class="glyph" aria-hidden="true">{emoji}</span>
  {/if}
{/snippet}

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={() => props.onclose()}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="reactions-title"
    data-testid="reaction-details-modal"
    bind:this={dialog}
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="smile" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="reactions-title">Réactions</h2>
        <p class="ui-dialog-subtitle">
          {total} réaction{total > 1 ? "s" : ""}{superTotal > 0 ? `, dont ${superTotal} Super Réaction${superTotal > 1 ? "s" : ""}` : ""}
        </p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={() => props.onclose()}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body layout">
      {#if listed === null}
        <p class="ui-hint">Chargement…</p>
      {:else if listed.length === 0}
        <p class="ui-empty">Aucune réaction sur ce message.</p>
      {:else}
        {#if superTotal > 0 || superKind}
          <div class="kinds" role="tablist" aria-label="Type de réaction">
            <button
              type="button"
              role="tab"
              class="kind"
              id="reaction-kind-normal"
              aria-selected={!superKind}
              aria-controls="reaction-panel"
              tabindex={superKind ? -1 : 0}
              data-testid="reaction-kind-normal"
              onclick={() => chooseKind(false)}
              onkeydown={(event) => void moveTab(event, 2, 0, (next) => chooseKind(next === 1))}
            >
              Réactions
              <span class="count">{normalTotal}</span>
            </button>
            <button
              type="button"
              role="tab"
              class="kind"
              id="reaction-kind-super"
              aria-selected={superKind}
              aria-controls="reaction-panel"
              tabindex={superKind ? 0 : -1}
              data-testid="reaction-kind-super"
              onclick={() => chooseKind(true)}
              onkeydown={(event) => void moveTab(event, 2, 1, (next) => chooseKind(next === 1))}
            >
              <Icon name="sparkle" size={14} />
              Super Réactions
              <span class="count">{superTotal}</span>
            </button>
          </div>
        {/if}
        {#if shown.length === 0}
          <div
            class="ui-empty"
            id="reaction-panel"
            role="tabpanel"
            aria-labelledby={superKind ? "reaction-kind-super" : "reaction-kind-normal"}
            data-testid="reaction-kind-empty"
          >
            {superKind ? "Aucune Super Réaction sur ce message." : "Seules des Super Réactions ont été ajoutées à ce message."}
          </div>
        {:else}
        <div class="tabs" role="tablist" aria-label={superKind ? "Emojis des Super Réactions" : "Emojis"}>
          {#each shown as entry, index (entry.emoji)}
            <button
              type="button"
              role="tab"
              class="tab"
              id={`reaction-tab-${index}`}
              class:active={current?.emoji === entry.emoji}
              aria-selected={current?.emoji === entry.emoji}
              aria-controls="reaction-panel"
              aria-label={`${emojiName(entry.emoji)}, ${entry.count} réaction${entry.count > 1 ? "s" : ""}`}
              tabindex={current?.emoji === entry.emoji ? 0 : -1}
              data-testid="reaction-tab"
              onclick={() => (chosen = entry.emoji)}
              onkeydown={(event) => void moveTab(event, shown.length, index, (next) => (chosen = shown[next]?.emoji ?? chosen))}
            >
              {@render glyph(entry.emoji)}
              <span class="count">{entry.count}</span>
            </button>
          {/each}
        </div>
        <div
          class="people-panel"
          id="reaction-panel"
          role="tabpanel"
          aria-labelledby={`reaction-tab-${Math.max(0, shown.findIndex((entry) => entry.emoji === current?.emoji))}`}
        >
        <ul class="people" aria-label="Personnes ayant réagi" data-testid="reaction-people">
          {#each current?.users ?? [] as user (user.id)}
            {@const avatar = avatarPicture(user.avatar_url, { motion: $motion, hovering: hoveredPerson === user.id })}
            <li
              class="person"
              data-testid="reaction-person"
              onpointerenter={() => (hoveredPerson = user.id)}
              onpointerleave={() => (hoveredPerson = null)}
            >
              <span class="avatar">
                {#if avatar}
                  <img src={avatar} alt="" loading="lazy" />
                {:else}
                  {initials(displayName(user, user.id))}
                {/if}
              </span>
              <span class="who">
                <strong>{displayName(user, user.id)}</strong>
                <span class="handle">{user.username}</span>
              </span>
              {#if user.id === selfId && current !== null}
                {@const removal = `${superKind ? "Retirer votre Super Réaction" : "Retirer votre réaction"} ${emojiName(current.emoji)}`}
                <button
                  type="button"
                  class="icon-button remove"
                  title={removal}
                  aria-label={removal}
                  disabled={removing}
                  data-testid="reaction-remove-mine"
                  onclick={() => void removeMine()}
                >
                  <Icon name="close" size={16} />
                </button>
              {/if}
            </li>
          {/each}
          {#if current !== null && current.count > current.users.length}
            <li class="more">et {current.count - current.users.length} autre(s)</li>
          {/if}
        </ul>
        </div>
        {/if}
      {/if}
      {#if failure !== null}
        <p class="ui-alert danger" role="alert">{failure}</p>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      {#if moderate && listed !== null && listed.length > 0}
        <button
          type="button"
          class="button-danger"
          disabled={busy}
          data-testid="reaction-clear-all"
          onclick={() => void clearAll()}
        >
          {confirming ? "Confirmer la suppression" : "Supprimer toutes les réactions"}
        </button>
      {/if}
      <button type="button" class="button-quiet" onclick={() => props.onclose()}>Fermer</button>
    </footer>
  </div>
</div>

<style>
  .panel {
    width: min(520px, 100%);
  }
  .layout {
    display: grid;
    grid-template-columns: 110px 1fr;
    align-content: start;
    gap: 12px;
    min-height: 220px;
  }
  .layout > :global(p),
  .layout > .ui-empty {
    grid-column: 1 / -1;
  }
  .kinds {
    grid-column: 1 / -1;
    display: flex;
    gap: 4px;
    padding-bottom: 8px;
    border-bottom: 1px solid var(--border-subtle);
  }
  .kind {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 4px 12px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-muted);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
  }
  .kind:hover {
    background-color: var(--bg-selected);
  }
  .kind[aria-selected="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .tabs {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-height: 360px;
    overflow-y: auto;
  }
  .tab {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 6px 10px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-muted);
    font: inherit;
    cursor: pointer;
  }
  .tab:hover {
    background-color: var(--bg-selected);
  }
  .tab.active {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .glyph {
    width: 1.375rem;
    height: 1.375rem;
    font-size: 1.125rem;
    line-height: 1.375rem;
    object-fit: contain;
  }
  .count {
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .people-panel {
    min-width: 0;
  }
  .people {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 360px;
    margin: 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .person {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .avatar {
    display: grid;
    flex: none;
    place-items: center;
    width: 32px;
    height: 32px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--brand);
    color: var(--text-on-accent);
    font-size: 0.75rem;
    font-weight: 700;
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .who {
    display: flex;
    flex: 1 1 auto;
    flex-direction: column;
    min-width: 0;
  }
  .remove:focus-visible {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  @media (max-width: 767px) {
    .remove {
      width: 44px;
      height: 44px;
    }
    .kind {
      min-height: 44px;
    }
  }
  .handle,
  .more {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
</style>
