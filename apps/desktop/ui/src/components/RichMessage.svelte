<script lang="ts">
  import type { ReactionSummary } from "../lib/api";
  import { formatTime, initials } from "../lib/format";
  import { parseMessage, plainExcerpt, safeHttpUrl } from "../lib/markdown";
  import type { InlineNode } from "../lib/markdown";

  type ReplyPreview = { author: string; content: string };

  type Props = {
    id: string;
    content: string;
    edited?: boolean;
    pinned?: boolean;
    reactions?: ReactionSummary[];
    authorName: string;
    authorColor?: string | null;
    avatarUrl?: string | null;
    accent?: string;
    mentionable?: ReadonlySet<string>;
    selfName?: string | null;
    reply?: ReplyPreview | null;
    replyMissing?: boolean;
    highlighted?: boolean;
    canReact?: boolean;
    canReply?: boolean;
    canPin?: boolean;
    canEdit?: boolean;
    canDelete?: boolean;
    onreact?: (emoji: string) => void;
    onreply?: () => void;
    onpin?: () => void;
    onedit?: (content: string) => Promise<boolean>;
    ondelete?: () => void;
    onauthor?: (event: MouseEvent) => void;
    onjumpreply?: () => void;
  };

  const QUICK_EMOJIS: readonly string[] = [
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
  const NO_MENTIONS: ReadonlySet<string> = new Set();

  let {
    id,
    content,
    edited = false,
    pinned = false,
    reactions = [],
    authorName,
    authorColor = null,
    avatarUrl = null,
    accent = "#5865f2",
    mentionable = NO_MENTIONS,
    selfName = null,
    reply = null,
    replyMissing = false,
    highlighted = false,
    canReact = false,
    canReply = false,
    canPin = false,
    canEdit = false,
    canDelete = false,
    onreact,
    onreply,
    onpin,
    onedit,
    ondelete,
    onauthor,
    onjumpreply,
  }: Props = $props();

  let pickerOpen = $state(false);
  let editing = $state(false);
  let saving = $state(false);
  let draft = $state("");
  let confirmingDelete = $state(false);
  let reveal = $state<{ source: string; ids: Record<number, boolean> }>({ source: "", ids: {} });
  let brokenImages = $state<Record<string, boolean>>({});

  const parsed = $derived(
    parseMessage(content, { mentionable, self: selfName === null ? null : selfName.toLowerCase() }),
  );
  const avatar = $derived(safeHttpUrl(avatarUrl));
  const hasToolbar = $derived(canReact || canReply || canPin || canEdit || canDelete);
  const showPreviews = $derived(parsed.links.length > 0 && parsed.spoilers === 0);

  function isRevealed(spoilerId: number): boolean {
    return reveal.source === content && reveal.ids[spoilerId] === true;
  }

  function revealSpoiler(spoilerId: number): void {
    const known = reveal.source === content ? reveal.ids : {};
    reveal = { source: content, ids: { ...known, [spoilerId]: true } };
  }

  function revealOnKey(event: KeyboardEvent, spoilerId: number): void {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      revealSpoiler(spoilerId);
    }
  }

  function react(emoji: string): void {
    pickerOpen = false;
    onreact?.(emoji);
  }

  function startEdit(): void {
    draft = content;
    editing = true;
    pickerOpen = false;
  }

  function cancelEdit(): void {
    editing = false;
    draft = "";
  }

  async function submitEdit(): Promise<void> {
    const next = draft.trim();
    if (saving || next === "" || onedit === undefined) {
      return;
    }
    if (next === content) {
      cancelEdit();
      return;
    }
    saving = true;
    const saved = await onedit(next);
    saving = false;
    if (saved) {
      cancelEdit();
    }
  }

  function onEditSubmit(event: SubmitEvent): void {
    event.preventDefault();
    void submitEdit();
  }

  function onEditKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      cancelEdit();
    } else if (event.key === "Enter" && !event.shiftKey) {
      event.preventDefault();
      void submitEdit();
    }
  }

  function requestDelete(): void {
    if (confirmingDelete) {
      confirmingDelete = false;
      ondelete?.();
    } else {
      confirmingDelete = true;
    }
  }

  function leave(): void {
    confirmingDelete = false;
    pickerOpen = false;
  }

  function markBroken(url: string): void {
    brokenImages = { ...brokenImages, [url]: true };
  }
</script>

{#snippet inline(nodes: InlineNode[])}
  {#each nodes as node}
    {#if node.kind === "text"}{node.text}{:else if node.kind === "bold"}<strong
        >{@render inline(node.children)}</strong
      >{:else if node.kind === "italic"}<em>{@render inline(node.children)}</em
      >{:else if node.kind === "underline"}<u>{@render inline(node.children)}</u
      >{:else if node.kind === "strike"}<s>{@render inline(node.children)}</s
      >{:else if node.kind === "code"}<code class="inline-code">{node.text}</code
      >{:else if node.kind === "link"}<a
        href={node.url}
        target="_blank"
        rel="noopener noreferrer nofollow">{node.text}</a
      >{:else if node.kind === "mention"}<span class="mention" class:self={node.self}
        >@{node.name}</span
      >{:else if node.kind === "spoiler"}{#if isRevealed(node.id)}<span class="spoiler revealed"
          >{@render inline(node.children)}</span
        >{:else}<span
          class="spoiler"
          role="button"
          tabindex="0"
          aria-label="Afficher le contenu masqué"
          onclick={() => revealSpoiler(node.id)}
          onkeydown={(event) => revealOnKey(event, node.id)}
          ><span class="veil" aria-hidden="true">{@render inline(node.children)}</span></span
        >{/if}{/if}
  {/each}
{/snippet}

<article
  class="message"
  class:mentioned={parsed.mentionsSelf}
  class:highlighted
  id={`message-${id}`}
  onmouseleave={leave}
>
  {#if reply}
    <button type="button" class="reply-context" onclick={() => onjumpreply?.()}>
      <span class="reply-arrow" aria-hidden="true">↱</span>
      <strong>{reply.author}</strong>
      <span class="reply-excerpt">{plainExcerpt(reply.content)}</span>
    </button>
  {:else if replyMissing}
    <p class="reply-context missing">
      <span class="reply-arrow" aria-hidden="true">↱</span>
      Message d'origine indisponible
    </p>
  {/if}

  <div class="row">
    <button
      type="button"
      class="avatar"
      style:background={avatar === null ? accent : undefined}
      aria-label={`Profil de ${authorName}`}
      onclick={(event) => onauthor?.(event)}
    >
      {#if avatar}
        <img src={avatar} alt="" loading="lazy" referrerpolicy="no-referrer" />
      {:else}
        {initials(authorName)}
      {/if}
    </button>

    <div class="body">
      <header>
        <button
          type="button"
          class="author"
          style:color={authorColor ?? undefined}
          onclick={(event) => onauthor?.(event)}
        >
          {authorName}
        </button>
        <time>{formatTime(id)}</time>
        {#if pinned}
          <span class="tag" title="Message épinglé">📌 épinglé</span>
        {/if}
        {#if edited}
          <span class="edited">(modifié)</span>
        {/if}
      </header>

      {#if editing}
        <form class="editor" onsubmit={onEditSubmit}>
          <textarea
            bind:value={draft}
            maxlength="4000"
            rows="3"
            aria-label="Modifier le message"
            onkeydown={onEditKey}
          ></textarea>
          <div class="editor-actions">
            <button type="submit" disabled={saving || draft.trim() === ""}>Enregistrer</button>
            <button type="button" class="secondary" onclick={cancelEdit}>Annuler</button>
            <span class="hint">Entrée pour enregistrer, Échap pour annuler</span>
          </div>
        </form>
      {:else}
        <div class="content">
          {#each parsed.blocks as block}
            {#if block.kind === "codeblock"}
              <div class="codeblock">
                {#if block.language}
                  <span class="language">{block.language}</span>
                {/if}
                <pre><code>{block.text}</code></pre>
              </div>
            {:else if block.kind === "quote"}
              <blockquote>{@render inline(block.children)}</blockquote>
            {:else}
              <p>{@render inline(block.children)}</p>
            {/if}
          {/each}
        </div>

        {#if showPreviews}
          <div class="previews">
            {#each parsed.links as link (link.url)}
              {#if link.image && !brokenImages[link.url]}
                <a
                  class="image-preview"
                  href={link.url}
                  target="_blank"
                  rel="noopener noreferrer nofollow"
                >
                  <img
                    src={link.url}
                    alt={`Image partagée depuis ${link.host}`}
                    loading="lazy"
                    referrerpolicy="no-referrer"
                    onerror={() => markBroken(link.url)}
                  />
                </a>
              {:else}
                <a
                  class="link-preview"
                  href={link.url}
                  target="_blank"
                  rel="noopener noreferrer nofollow"
                >
                  <span class="host">{link.host}</span>
                  <span class="path">{link.path === "" ? link.url : link.path}</span>
                </a>
              {/if}
            {/each}
          </div>
        {/if}

        {#if reactions.length > 0}
          <div class="reactions">
            {#each reactions as reaction (reaction.emoji)}
              <button
                type="button"
                class="reaction"
                class:mine={reaction.me}
                aria-pressed={reaction.me}
                aria-label={`${reaction.emoji} ${reaction.count} réaction${reaction.count > 1 ? "s" : ""}`}
                disabled={!canReact && !reaction.me}
                onclick={() => react(reaction.emoji)}
              >
                <span aria-hidden="true">{reaction.emoji}</span>
                <span class="count">{reaction.count}</span>
              </button>
            {/each}
          </div>
        {/if}
      {/if}
    </div>
  </div>

  {#if hasToolbar && !editing}
    <div class="toolbar" class:open={pickerOpen || confirmingDelete} role="toolbar" aria-label="Actions du message">
      {#if canReact}
        <button
          type="button"
          title="Réagir"
          aria-label="Réagir avec un emoji"
          aria-expanded={pickerOpen}
          onclick={() => (pickerOpen = !pickerOpen)}
        >
          😊
        </button>
      {/if}
      {#if canReply}
        <button type="button" title="Répondre" aria-label="Répondre" onclick={() => onreply?.()}>
          ↩
        </button>
      {/if}
      {#if canPin}
        <button
          type="button"
          title={pinned ? "Désépingler" : "Épingler"}
          aria-label={pinned ? "Désépingler le message" : "Épingler le message"}
          aria-pressed={pinned}
          onclick={() => onpin?.()}
        >
          📌
        </button>
      {/if}
      {#if canEdit}
        <button type="button" title="Modifier" aria-label="Modifier le message" onclick={startEdit}>
          ✏️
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
          {confirmingDelete ? "Confirmer ?" : "🗑️"}
        </button>
      {/if}
      {#if pickerOpen}
        <div class="picker" role="menu" aria-label="Choisir un emoji">
          {#each QUICK_EMOJIS as emoji (emoji)}
            <button type="button" role="menuitem" aria-label={`Réagir avec ${emoji}`} onclick={() => react(emoji)}>
              {emoji}
            </button>
          {/each}
        </div>
      {/if}
    </div>
  {/if}
</article>

<style>
  .message {
    position: relative;
    padding: 6px 16px;
    border-left: 2px solid transparent;
  }
  .message:hover {
    background: #2e3035;
  }
  .message.mentioned {
    border-left-color: #f0b232;
    background: rgba(240, 178, 50, 0.08);
  }
  .message.highlighted {
    border-left-color: #5865f2;
    background: rgba(88, 101, 242, 0.14);
  }
  .reply-context {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    margin: 0 0 2px 44px;
    padding: 0;
    border: 0;
    background: transparent;
    color: #b5bac1;
    font-size: 12px;
    text-align: left;
    cursor: pointer;
  }
  .reply-context.missing {
    cursor: default;
    font-style: italic;
  }
  .reply-arrow {
    color: #80848e;
  }
  .reply-excerpt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row {
    display: flex;
    gap: 12px;
  }
  .avatar {
    flex: none;
    width: 36px;
    height: 36px;
    padding: 0;
    overflow: hidden;
    border: 0;
    border-radius: 50%;
    color: #fff;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
  }
  .avatar img {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  header {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 8px;
  }
  .author {
    padding: 0;
    border: 0;
    background: transparent;
    color: #f2f3f5;
    font-size: 15px;
    font-weight: 600;
    cursor: pointer;
  }
  .author:hover {
    text-decoration: underline;
  }
  time,
  .edited,
  .tag {
    color: #949ba4;
    font-size: 11px;
  }
  .content {
    overflow-wrap: anywhere;
    line-height: 1.4;
  }
  .content p,
  .content blockquote {
    margin: 2px 0;
    white-space: pre-wrap;
  }
  .content blockquote {
    padding-left: 10px;
    border-left: 4px solid #4e5058;
    color: #dbdee1;
  }
  .content a {
    color: #00a8fc;
    text-decoration: none;
  }
  .content a:hover {
    text-decoration: underline;
  }
  .inline-code {
    padding: 1px 4px;
    border-radius: 4px;
    background: #1e1f22;
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
    font-size: 0.9em;
  }
  .codeblock {
    position: relative;
    margin: 4px 0;
    border: 1px solid #1e1f22;
    border-radius: 6px;
    background: #2b2d31;
  }
  .codeblock .language {
    position: absolute;
    top: 4px;
    right: 8px;
    color: #949ba4;
    font-size: 11px;
  }
  .codeblock pre {
    margin: 0;
    padding: 10px;
    overflow-x: auto;
    font-family: ui-monospace, "Cascadia Code", Consolas, monospace;
    font-size: 13px;
    line-height: 1.35;
    white-space: pre;
  }
  .mention {
    padding: 0 3px;
    border-radius: 4px;
    background: rgba(88, 101, 242, 0.3);
    color: #c9cdfb;
    font-weight: 500;
  }
  .mention.self {
    background: rgba(240, 178, 50, 0.3);
    color: #fbe2a4;
  }
  .spoiler {
    border-radius: 4px;
    background: #111214;
    cursor: pointer;
  }
  .spoiler .veil {
    visibility: hidden;
    pointer-events: none;
  }
  .spoiler.revealed {
    background: rgba(255, 255, 255, 0.08);
    cursor: text;
  }
  .previews {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-top: 6px;
  }
  .image-preview img {
    display: block;
    max-width: min(400px, 100%);
    max-height: 300px;
    border-radius: 8px;
  }
  .link-preview {
    display: flex;
    flex-direction: column;
    gap: 2px;
    max-width: min(420px, 100%);
    padding: 8px 12px;
    border-left: 4px solid #4e5058;
    border-radius: 4px;
    background: #2b2d31;
    color: inherit;
    text-decoration: none;
  }
  .link-preview .host {
    color: #00a8fc;
    font-size: 13px;
    font-weight: 600;
  }
  .link-preview .path {
    overflow: hidden;
    color: #b5bac1;
    font-size: 12px;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .reactions {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 6px;
  }
  .reaction {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 2px 8px;
    border: 1px solid transparent;
    border-radius: 10px;
    background: #2b2d31;
    color: #dbdee1;
    font-size: 14px;
    cursor: pointer;
  }
  .reaction.mine {
    border-color: #5865f2;
    background: rgba(88, 101, 242, 0.2);
  }
  .reaction:disabled {
    cursor: default;
  }
  .reaction .count {
    font-size: 12px;
    font-weight: 600;
  }
  .toolbar {
    position: absolute;
    top: -14px;
    right: 16px;
    z-index: 2;
    display: none;
    gap: 2px;
    padding: 2px;
    border: 1px solid #1e1f22;
    border-radius: 6px;
    background: #313338;
    box-shadow: 0 2px 6px rgba(0, 0, 0, 0.3);
  }
  .message:hover .toolbar,
  .message:focus-within .toolbar,
  .toolbar.open {
    display: flex;
  }
  .toolbar > button {
    min-width: 30px;
    height: 28px;
    padding: 0 6px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: #dbdee1;
    font-size: 14px;
    cursor: pointer;
  }
  .toolbar > button:hover {
    background: #404249;
  }
  .toolbar > button.danger {
    background: #da373c;
    color: #fff;
    font-size: 12px;
  }
  .picker {
    position: absolute;
    top: 34px;
    right: 0;
    display: grid;
    grid-template-columns: repeat(6, 32px);
    gap: 2px;
    padding: 6px;
    border: 1px solid #1e1f22;
    border-radius: 8px;
    background: #2b2d31;
    box-shadow: 0 8px 24px rgba(0, 0, 0, 0.4);
  }
  .picker button {
    width: 32px;
    height: 32px;
    padding: 0;
    border: 0;
    border-radius: 4px;
    background: transparent;
    font-size: 18px;
    cursor: pointer;
  }
  .picker button:hover {
    background: #404249;
  }
  .editor {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 4px;
  }
  .editor textarea {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: #383a40;
    color: inherit;
    font: inherit;
    resize: vertical;
  }
  .editor-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .editor-actions button {
    padding: 6px 10px;
    border: 0;
    border-radius: 6px;
    background: #5865f2;
    color: #fff;
    cursor: pointer;
  }
  .editor-actions button.secondary {
    background: #4e5058;
  }
  .editor-actions button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .hint {
    color: #949ba4;
    font-size: 11px;
  }
</style>
