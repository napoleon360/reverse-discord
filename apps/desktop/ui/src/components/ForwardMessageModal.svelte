<script lang="ts">
  import { onMount, untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { DmMessage, Id, Message } from "../lib/api";
  import { forwardMessage, forwardTargets } from "../lib/chatActions";
  import type { ForwardTarget } from "../lib/chatActions";
  import type { ChatPlace } from "../lib/chatOverlay";
  import { displayName } from "../lib/format";
  import { forwardPreview } from "../lib/markdown";
  import { app, authorBadge, findUser, messageExcerpt } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { place: ChatPlace; messageId: Id; onclose: () => void };

  let props: Props = $props();
  const place = untrack(() => props.place);
  const messageId = untrack(() => props.messageId);
  const message: Message | DmMessage | null = untrack(() =>
    "channelId" in place
      ? ($app.messages.find((entry) => entry.id === messageId) ?? null)
      : ($app.dmMessages.find((entry) => entry.id === messageId) ?? null),
  );

  const badge = $derived(message === null ? null : authorBadge($app, message));
  const names = $derived(new Map($app.channels.map((channel) => [channel.id, channel.name])));

  let targets = $state<ForwardTarget[] | null>(null);
  let query = $state("");
  let chosen = $state<string | null>(null);
  let busy = $state(false);
  let failure = $state<string | null>(null);

  const keyOf = (target: ForwardTarget): string => `${target.kind}:${target.channel_id}`;
  const label = (target: ForwardTarget): string =>
    target.kind === "channel" ? `#${target.name}` : target.name;
  const shown = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    const source = "channelId" in place ? place.channelId : place.dmId;
    return (targets ?? []).filter(
      (target) =>
        target.channel_id !== source &&
        (needle === "" ||
          target.name.toLowerCase().includes(needle) ||
          (target.guild_name ?? "").toLowerCase().includes(needle)),
    );
  });
  const picked = $derived(shown.find((target) => keyOf(target) === chosen) ?? null);

  onMount(() => {
    forwardTargets()
      .then((found) => {
        targets = found;
      })
      .catch(() => {
        targets = [];
        failure = "Les destinations n'ont pas pu être chargées.";
      });
  });

  async function send(): Promise<void> {
    if (picked === null || message === null || busy) {
      return;
    }
    busy = true;
    failure = null;
    const issue = await forwardMessage(place, message, picked);
    busy = false;
    if (issue === null) {
      props.onclose();
    } else {
      failure = issue;
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      props.onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={() => props.onclose()}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="forward-title"
    data-testid="forward-modal"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><span class="flip"><Icon name="reply" size={20} /></span></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="forward-title">Transférer le message</h2>
        <p class="ui-dialog-subtitle">Choisissez un salon ou une conversation où vous pouvez écrire.</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={() => props.onclose()}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      {#if message !== null}
        <blockquote class="quote">
          <strong>{displayName(findUser($app, message.author_id), message.author_id)}{#if badge !== null}&nbsp;<span class="ui-badge" data-testid="quote-badge">{badge}</span>{/if}</strong>
          <span>{forwardPreview(message.content, "spoiler" in message && message.spoiler === true, message.forwarded, 160, names) ?? messageExcerpt($app, message, 160)}</span>
        </blockquote>
      {/if}
      <input
        class="ui-field"
        type="search"
        placeholder="Rechercher un salon, un serveur ou une personne"
        aria-label="Rechercher une destination"
        data-testid="forward-search"
        bind:value={query}
      />
      {#if targets === null}
        <p class="ui-hint">Chargement…</p>
      {:else if shown.length === 0}
        <p class="ui-empty">Aucune destination.</p>
      {:else}
        <ul class="targets" role="listbox" aria-label="Destinations">
          {#each shown as target (keyOf(target))}
            <li role="presentation">
              <button
                type="button"
                role="option"
                class="target"
                class:active={chosen === keyOf(target)}
                aria-selected={chosen === keyOf(target)}
                data-testid="forward-target"
                data-kind={target.kind}
                onclick={() => (chosen = keyOf(target))}
              >
                <Icon name={target.saved_notes ? "notebook" : target.kind === "dm" ? "at" : "hash"} size={16} />
                <span class="name">{label(target)}</span>
                {#if target.guild_name}
                  <span class="guild">{target.guild_name}</span>
                {/if}
                {#if target.attach === false && (message?.attachments?.length ?? 0) > 0}
                  <span class="guild">sans fichiers</span>
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
      {#if failure !== null}
        <p class="ui-alert danger" role="alert" data-testid="forward-error">{failure}</p>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" onclick={() => props.onclose()}>Annuler</button>
      <button
        type="button"
        class="button-primary"
        disabled={picked === null || message === null || busy}
        data-testid="forward-send"
        onclick={() => void send()}
      >
        {busy ? "Transfert…" : "Transférer"}
      </button>
    </footer>
  </div>
</div>

<style>
  .panel {
    width: min(500px, 100%);
  }
  .flip {
    display: inline-flex;
    transform: scaleX(-1);
  }
  .quote {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0 0 12px;
    padding: 8px 10px;
    overflow-wrap: anywhere;
    border-left: 3px solid var(--brand);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .targets {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-height: 320px;
    margin: 10px 0 0;
    padding: 0;
    overflow-y: auto;
    list-style: none;
  }
  .target {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    padding: 8px 10px;
    border: 0;
    border-radius: var(--radius-md);
    background: none;
    color: var(--text-normal);
    font: inherit;
    text-align: left;
    cursor: pointer;
  }
  .target:hover {
    background-color: var(--bg-selected);
  }
  .target.active {
    background-color: var(--bg-accent-soft);
    color: var(--text-strong);
  }
  .name {
    flex: 1;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .guild {
    flex: none;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
</style>
