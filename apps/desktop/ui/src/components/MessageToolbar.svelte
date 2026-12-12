<script lang="ts">
  import { onMount } from "svelte";
  import { emojiUrl } from "../lib/api";
  import type { Id } from "../lib/api";
  import type { ReactionSummary } from "../lib/api";
  import { customToken } from "../lib/emoji";
  import type { GuildEmojis } from "../lib/emoji";
  import { loadQuickReactions, noteReaction, quickReactions } from "../lib/chatActions";
  import type { SuperReactionQuota } from "../lib/apiExtra";
  import { holdsReaction } from "../lib/superReactions";
  import Icon from "./Icon.svelte";

  type Props = {
    canReact: boolean;
    canReply: boolean;
    canPin: boolean;
    canEdit: boolean;
    canDelete: boolean;
    canReport: boolean;
    canSelect: boolean;
    pinned: boolean;
    saved: boolean;
    reactions: readonly ReactionSummary[];
    reactionEmojis: readonly GuildEmojis[];
    superGuildId?: Id | null;
    canSuper?: boolean;
    onreact?: (emoji: string, burst: boolean) => void;
    onreply?: () => void;
    onpin?: () => void;
    onsave?: (attachmentId: null) => void;
    onremind?: () => void;
    onselect?: () => void;
    onedit?: () => void;
    ondelete?: () => void;
    onreport?: () => void;
    onpublish?: () => void;
  };

  let {
    canReact,
    canReply,
    canPin,
    canEdit,
    canDelete,
    canReport,
    canSelect,
    pinned,
    saved,
    reactions,
    reactionEmojis,
    superGuildId = null,
    canSuper = false,
    onreact,
    onreply,
    onpin,
    onsave,
    onremind,
    onselect,
    onedit,
    ondelete,
    onreport,
    onpublish,
  }: Props = $props();

  const MORE_EMOJIS: readonly string[] = [
    "👍",
    "❤️",
    "😂",
    "🎉",
    "😮",
    "😢",
    "🙏",
    "🔥",
    "👀",
    "✅",
    "❌",
    "💯",
    "🤔",
    "😎",
    "🚀",
    "👏",
    "😡",
    "🥳",
    "🙌",
    "💀",
    "😴",
    "🤝",
    "⭐",
    "☕",
  ];
  const STILL_MOTION =
    typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  let pickerOpen = $state(false);
  let confirmingDelete = $state(false);
  let superMode = $state(false);
  let quota = $state<SuperReactionQuota | null>(null);
  let quotaText = $state("");
  let quotaFailed = $state(false);
  const superBlocked = $derived(quota !== null && (quota.limit === 0 || quota.remaining === 0));

  onMount(() => {
    void loadQuickReactions();
  });

  const CUSTOM = /^<(a?):([A-Za-z0-9_]{2,32}):(\d{1,20})>$/;

  function custom(emoji: string): { id: Id; name: string; animated: boolean } | null {
    const found = CUSTOM.exec(emoji);
    return found === null ? null : { id: found[3], name: found[2], animated: found[1] === "a" };
  }

  function mine(emoji: string): boolean {
    return holdsReaction(reactions, emoji, false);
  }

  function react(emoji: string, burst = false): void {
    pickerOpen = false;
    if (!holdsReaction(reactions, emoji, burst)) {
      noteReaction(emoji);
    }
    onreact?.(emoji, burst);
  }

  async function refreshQuota(): Promise<void> {
    quotaFailed = false;
    quotaText = "Vérification de votre quota…";
    try {
      const loaded = await import("../lib/superQuota");
      const fresh = await loaded.loadQuota(superGuildId);
      quota = fresh;
      quotaFailed = fresh === null;
      quotaText = fresh === null ? "Quota indisponible hors ligne" : loaded.quotaSummary(fresh);
    } catch {
      quotaFailed = true;
      quotaText = "Quota indisponible hors ligne";
    }
  }

  function togglePicker(): void {
    pickerOpen = !pickerOpen;
    if (pickerOpen && superMode) {
      void refreshQuota();
    }
  }

  function toggleSuper(): void {
    superMode = !superMode;
    if (superMode) {
      void refreshQuota();
    }
  }

  function pick(emoji: string): void {
    react(emoji, superMode && !superBlocked);
  }

  function emojiLabel(name: string): string {
    return superMode && !superBlocked ? `Super Réaction avec ${name}` : `Réagir avec ${name}`;
  }

  function requestDelete(): void {
    if (confirmingDelete) {
      confirmingDelete = false;
      ondelete?.();
    } else {
      confirmingDelete = true;
    }
  }
</script>

<div class="toolbar" class:open={pickerOpen || confirmingDelete} role="toolbar" aria-label="Actions du message">
  {#if canReact}
    {#each $quickReactions as emoji (emoji)}
      {@const image = custom(emoji)}
      <button
        type="button"
        class="quick"
        class:active={mine(emoji)}
        title={`Réagir avec ${image === null ? emoji : `:${image.name}:`}`}
        aria-label={`${mine(emoji) ? "Retirer" : "Ajouter"} la réaction ${image === null ? emoji : `:${image.name}:`}`}
        aria-pressed={mine(emoji)}
        data-testid="quick-reaction"
        onclick={() => react(emoji)}
      >
        {#if image === null}
          {emoji}
        {:else}
          <img class="picker-emoji" src={emojiUrl(image.id, image.animated && !STILL_MOTION)} alt="" />
        {/if}
      </button>
    {/each}
    <span class="divider" aria-hidden="true"></span>
    <button
      type="button"
      title="Réagir"
      aria-label="Réagir avec un emoji"
      aria-expanded={pickerOpen}
      onclick={togglePicker}
    >
      <Icon name="smile" size={18} />
    </button>
  {/if}
  {#if canReply}
    <button type="button" title="Répondre" aria-label="Répondre" onclick={() => onreply?.()}>
      <Icon name="reply" size={18} />
    </button>
  {/if}
  {#if onpublish !== undefined}
    <button
      type="button"
      title="Publier vers les serveurs qui suivent ce salon"
      aria-label="Publier le message"
      data-testid="message-publish"
      onclick={() => onpublish?.()}
    >
      <Icon name="megaphone" size={18} />
    </button>
  {/if}
  {#if canPin}
    <button
      type="button"
      title={pinned ? "Désépingler" : "Épingler"}
      aria-label={pinned ? "Désépingler le message" : "Épingler le message"}
      aria-pressed={pinned}
      class:active={pinned}
      onclick={() => onpin?.()}
    >
      <Icon name="pin" size={18} />
    </button>
  {/if}
  {#if onsave}
    <button
      type="button"
      title={saved ? "Retirer des signets" : "Ajouter aux signets"}
      aria-label={saved ? "Retirer des signets" : "Ajouter aux signets"}
      aria-pressed={saved}
      class:active={saved}
      data-testid="save-message"
      onclick={() => onsave?.(null)}
    >
      <Icon name="bookmark" size={18} filled={saved} />
    </button>
  {/if}
  {#if onremind}
    <button
      type="button"
      title="Me rappeler"
      aria-label="Me rappeler ce message"
      data-testid="remind-message"
      onclick={() => onremind?.()}
    >
      <Icon name="clock" size={18} />
    </button>
  {/if}
  {#if canSelect && onselect}
    <button
      type="button"
      title="Sélectionner des messages"
      aria-label="Sélectionner des messages"
      data-testid="select-messages"
      onclick={() => onselect?.()}
    >
      <Icon name="check-square" size={18} />
    </button>
  {/if}
  {#if canEdit}
    <button type="button" title="Modifier" aria-label="Modifier le message" onclick={() => onedit?.()}>
      <Icon name="pencil" size={18} />
    </button>
  {/if}
  {#if canDelete}
    <button
      type="button"
      class:danger={confirmingDelete}
      title={confirmingDelete ? "Cliquer à nouveau pour confirmer" : "Supprimer"}
      aria-label={confirmingDelete ? "Confirmer la suppression" : "Supprimer le message"}
      onclick={requestDelete}
    >
      {#if confirmingDelete}
        Confirmer ?
      {:else}
        <Icon name="trash" size={18} />
      {/if}
    </button>
  {/if}
  {#if canReport && onreport}
    <button
      type="button"
      title="Signaler"
      aria-label="Signaler le message"
      data-testid="report-message"
      onclick={() => onreport?.()}
    >
      <Icon name="flag" size={18} />
    </button>
  {/if}
  {#if pickerOpen}
    <div class="picker" class:super={superMode} role="menu" aria-label="Choisir un emoji">
      {#if canSuper}
        <button
          type="button"
          role="menuitemcheckbox"
          class="super-toggle"
          aria-checked={superMode}
          title="Une réaction mise en valeur, animée chez les autres"
          data-testid="super-toggle"
          onclick={toggleSuper}
        >
          <Icon name="sparkle" size={16} />
          <span class="super-name">Super Réaction</span>
          {#if superMode}
            <span class="super-quota" class:warn={superBlocked || quotaFailed} data-testid="super-quota">{quotaText}</span>
          {/if}
        </button>
      {/if}
      {#each MORE_EMOJIS as emoji (emoji)}
        <button type="button" role="menuitem" aria-label={emojiLabel(emoji)} onclick={() => pick(emoji)}>
          {emoji}
        </button>
      {/each}
      {#each reactionEmojis as group (group.guild.id)}
        {#each group.emojis as emoji (emoji.id)}
          <button
            type="button"
            role="menuitem"
            title={`:${emoji.name}: — ${group.guild.name}`}
            aria-label={emojiLabel(`:${emoji.name}:`)}
            data-testid={`react-${emoji.name}`}
            onclick={() => pick(customToken(emoji))}
          >
            <img class="picker-emoji" src={emojiUrl(emoji.id, emoji.animated && !STILL_MOTION)} alt="" loading="lazy" />
          </button>
        {/each}
      {/each}
    </div>
  {/if}
</div>

<style>
  .toolbar {
    position: absolute;
    top: -16px;
    right: 20px;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--border-muted);
    border-radius: 10px;
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-md);
  }
  .toolbar > button {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    min-width: 30px;
    height: 30px;
    padding: 0 6px;
    border: 0;
    border-radius: 7px;
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
    cursor: pointer;
    transition:
      background-color var(--transition),
      color var(--transition),
      transform var(--transition);
  }
  .toolbar > button.quick {
    font-size: 1.0625rem;
  }
  .toolbar > button.quick:hover {
    transform: scale(1.12);
  }
  .toolbar > button:hover {
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .toolbar > button.active,
  .toolbar > button[aria-expanded="true"] {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .toolbar > button.danger {
    padding: 0 10px;
    background-color: var(--danger);
    color: var(--text-on-accent);
  }
  .divider {
    width: 1px;
    height: 18px;
    margin: 0 3px;
    background-color: var(--border-muted);
  }
  .picker {
    position: absolute;
    top: 40px;
    right: 0;
    display: grid;
    grid-template-columns: repeat(6, 34px);
    gap: 2px;
    max-height: 260px;
    padding: 6px;
    overflow-y: auto;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-lg);
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-lg);
  }
  .picker button {
    width: 34px;
    height: 34px;
    padding: 0;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    font-size: 1.125rem;
    cursor: pointer;
    transition:
      background-color var(--transition),
      transform var(--transition);
  }
  .picker button:hover {
    background-color: var(--bg-selected);
    transform: scale(1.12);
  }
  .picker.super {
    border-color: var(--brand);
  }
  .picker .super-toggle {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    width: 100%;
    height: auto;
    min-height: 34px;
    padding: 6px 8px;
    border: 1px solid var(--border-muted);
    color: var(--text-normal);
    font-size: 0.8125rem;
    font-weight: 600;
    text-align: left;
  }
  .picker .super-toggle:hover {
    transform: none;
  }
  .picker .super-toggle[aria-checked="true"] {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .super-name {
    flex: 1 1 auto;
    min-width: 0;
  }
  .super-quota {
    flex-basis: 100%;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 500;
    font-variant-numeric: tabular-nums;
  }
  .super-quota.warn {
    color: var(--text-warning);
  }
  .picker-emoji {
    width: 1.375rem;
    height: 1.375rem;
    object-fit: contain;
  }
  @media (max-width: 767px) {
    .toolbar {
      right: 12px;
    }
  }
</style>
