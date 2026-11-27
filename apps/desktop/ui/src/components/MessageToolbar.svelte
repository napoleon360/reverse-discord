<script lang="ts">
  import { onMount } from "svelte";
  import { emojiUrl } from "../lib/api";
  import type { Id } from "../lib/api";
  import type { ReactionSummary } from "../lib/api";
  import { customToken } from "../lib/emoji";
  import type { GuildEmojis } from "../lib/emoji";
  import { loadQuickReactions, noteReaction, quickReactions } from "../lib/chatActions";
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
    onreact?: (emoji: string) => void;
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

  onMount(() => {
    void loadQuickReactions();
  });

  const CUSTOM = /^<(a?):([A-Za-z0-9_]{2,32}):(\d{1,20})>$/;

  function custom(emoji: string): { id: Id; name: string; animated: boolean } | null {
    const found = CUSTOM.exec(emoji);
    return found === null ? null : { id: found[3], name: found[2], animated: found[1] === "a" };
  }

  function mine(emoji: string): boolean {
    return reactions.some((reaction) => reaction.emoji === emoji && reaction.me);
  }

  function react(emoji: string): void {
    pickerOpen = false;
    if (!mine(emoji)) {
      noteReaction(emoji);
    }
    onreact?.(emoji);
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
      onclick={() => (pickerOpen = !pickerOpen)}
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
    <div class="picker" role="menu" aria-label="Choisir un emoji">
      {#each MORE_EMOJIS as emoji (emoji)}
        <button type="button" role="menuitem" aria-label={`Réagir avec ${emoji}`} onclick={() => react(emoji)}>
          {emoji}
        </button>
      {/each}
      {#each reactionEmojis as group (group.guild.id)}
        {#each group.emojis as emoji (emoji.id)}
          <button
            type="button"
            role="menuitem"
            title={`:${emoji.name}: — ${group.guild.name}`}
            aria-label={`Réagir avec :${emoji.name}:`}
            data-testid={`react-${emoji.name}`}
            onclick={() => react(customToken(emoji))}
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
