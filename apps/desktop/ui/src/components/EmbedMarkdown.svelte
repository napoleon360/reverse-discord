<script lang="ts">
  import { emojiUrl } from "../lib/api";
  import { guardMaskedLink } from "../lib/chatOverlay";
  import { minuteClock } from "../lib/clock";
  import { display } from "../lib/displayPrefs";
  import { localeTag } from "../lib/format";
  import { inviteCover } from "../lib/inviteCover";
  import { parseMessage } from "../lib/markdown";
  import type { BlockNode, InlineNode, MarkdownContext } from "../lib/markdown";
  import { nameInk } from "../lib/nameInk";
  import { openChannelLink, openProfile } from "../lib/store";
  import { streamer } from "../lib/streamerMode";
  import { formatTimestamp, fullTimestamp, isoTimestamp } from "../lib/timestamps";

  type Props = { text: string; context: MarkdownContext; inline?: boolean };

  let { text, context, inline = false }: Props = $props();

  const STILL_MOTION =
    typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  let revealed = $state<{ source: string; ids: Record<number, boolean> }>({ source: "", ids: {} });

  const parsed = $derived(parseMessage(text, context));
  const stampOptions = $derived({ locale: localeTag($display.locale), hour12: $display.chat.clock === "12h" });

  function shown(spoilerId: number): boolean {
    return $display.chat.spoilers === "always" || (revealed.source === text && revealed.ids[spoilerId] === true);
  }

  function reveal(spoilerId: number): void {
    if ($display.chat.spoilers === "never") {
      return;
    }
    const known = revealed.source === text ? revealed.ids : {};
    revealed = { source: text, ids: { ...known, [spoilerId]: true } };
  }

  function revealOnKey(event: KeyboardEvent, spoilerId: number): void {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      reveal(spoilerId);
    }
  }

  function profile(userId: string | null, event: MouseEvent): void {
    if (userId !== null) {
      openProfile(userId, event.clientX, event.clientY, undefined, event.target as Element | null);
    }
  }

  function follow(event: MouseEvent, url: string, label: string, masked: boolean): void {
    if (masked) {
      guardMaskedLink(event, url, label);
    }
  }
</script>

{#snippet nodes(list: InlineNode[])}
  {#each list as node}
    {#if node.kind === "text"}{node.text}{:else if node.kind === "bold"}<strong>{@render nodes(node.children)}</strong
      >{:else if node.kind === "italic"}<em>{@render nodes(node.children)}</em
      >{:else if node.kind === "underline"}<u>{@render nodes(node.children)}</u
      >{:else if node.kind === "strike"}<s>{@render nodes(node.children)}</s
      >{:else if node.kind === "code"}<code class="inline-code">{node.text}</code
      >{:else if node.kind === "link"}{@const cover = inviteCover(node.url, node.text, $streamer.hideInvites)}<a
        href={cover.href ?? node.url}
        data-rcord-sensitive={cover.mark}
        target="_blank"
        rel="noopener noreferrer nofollow"
        class:masked={node.masked === true}
        title={node.masked === true && cover.href === undefined ? node.url : undefined}
        onclick={cover.follow ?? ((event) => follow(event, node.url, node.text, node.masked === true))}
        onauxclick={cover.follow}>{node.text}</a
      >{:else if node.kind === "mention"}{#if node.target === "user"}<button
          type="button"
          class="mention"
          style:color={$nameInk(node.color, "mention") ?? undefined}
          style:--rcord-paint={$nameInk(node.color, "mention", true) ?? undefined}
          data-testid="embed-mention"
          onclick={(event) => profile(node.id, event)}>@{node.label}</button
        >{:else}<span class="mention" style:color={$nameInk(node.color, "mention") ?? undefined}
          style:--rcord-paint={$nameInk(node.color, "mention", true) ?? undefined} data-testid="embed-mention">@{node.label}</span
        >{/if}{:else if node.kind === "channel" && node.hidden === true}<span class="mention hidden">#{node.name}</span
      >{:else if node.kind === "channel"}<button
        type="button"
        class="mention"
        data-testid="embed-channel"
        onclick={() => void openChannelLink(node.id)}>#{node.name}</button
      >{:else if node.kind === "emoji"}<img
        class="emoji"
        src={emojiUrl(node.id, node.animated && !STILL_MOTION)}
        alt={`:${node.name}:`}
        title={`:${node.name}:`}
        loading="lazy"
        draggable="false"
      />{:else if node.kind === "timestamp"}<time
        class="timestamp"
        datetime={isoTimestamp(node.seconds)}
        title={fullTimestamp(node.seconds, stampOptions)}
        >{formatTimestamp(node.seconds, node.style, node.style === "R" ? $minuteClock : 0, stampOptions)}</time
      >{:else if node.kind === "spoiler"}{#if shown(node.id)}<span class="spoiler revealed"
          >{@render nodes(node.children)}</span
        >{:else}<span
          class="spoiler"
          role="button"
          tabindex="0"
          aria-label={$display.chat.spoilers === "never" ? "Contenu masqué par vos réglages" : "Afficher le contenu masqué"}
          onclick={() => reveal(node.id)}
          onkeydown={(event) => revealOnKey(event, node.id)}
          ><span class="veil" aria-hidden="true">{@render nodes(node.children)}</span></span
        >{/if}{/if}
  {/each}
{/snippet}

{#snippet blocks(list: BlockNode[])}
  {#each list as block}
    {#if block.kind === "codeblock"}
      <pre class="codeblock"><code>{block.text}</code></pre>
    {:else if block.kind === "quote"}
      <blockquote>{@render nodes(block.children)}</blockquote>
    {:else if block.kind === "heading"}
      <p class={`heading level-${block.level}`}>{@render nodes(block.children)}</p>
    {:else if block.kind === "subtext"}
      <p class="subtext">{@render nodes(block.children)}</p>
    {:else}
      <p>{@render nodes(block.children)}</p>
    {/if}
  {/each}
{/snippet}

{#if inline}
  {#each parsed.blocks as block, index (index)}{#if index > 0}{" "}{/if}{#if block.kind === "codeblock"}<code
        class="inline-code">{block.text}</code
      >{:else}{@render nodes(block.children)}{/if}{/each}
{:else}
  <div class="markdown">{@render blocks(parsed.blocks)}</div>
{/if}

<style>
  .markdown {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .markdown p {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .markdown .heading {
    margin: 4px 0 0;
    color: var(--text-strong);
    font-weight: 700;
    line-height: 1.3;
  }
  .markdown .level-1 {
    font-size: 1.25rem;
  }
  .markdown .level-2 {
    font-size: 1.125rem;
  }
  .markdown .level-3 {
    font-size: 1rem;
  }
  .markdown .subtext {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  blockquote {
    margin: 2px 0;
    padding: 0 0 0 10px;
    border-left: 3px solid var(--border-strong);
    border-radius: 2px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .codeblock {
    margin: 2px 0;
    padding: 8px 10px;
    overflow-x: auto;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-sm);
    background-color: var(--surface-inset);
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    white-space: pre;
  }
  a {
    color: var(--text-link);
  }
  a.masked {
    text-decoration: underline dotted;
  }
  .inline-code {
    padding: 1px 5px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-xs);
    background-color: var(--surface-inset);
    font-family: var(--font-mono);
    font-size: 0.875em;
  }
  .mention {
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-xs);
    background-color: var(--bg-mention);
    color: var(--text-mention);
    font: inherit;
    font-weight: 600;
    transition: background-color var(--transition);
  }
  button.mention {
    cursor: pointer;
  }
  button.mention:hover {
    background-color: var(--bg-mention-hover);
  }
  .mention.hidden {
    color: var(--text-muted);
    font-style: italic;
  }
  .emoji {
    display: inline-block;
    width: 1.375em;
    height: 1.375em;
    margin: 0 0.05em;
    vertical-align: -0.3em;
    object-fit: contain;
  }
  .timestamp {
    padding: 0 3px;
    border-radius: var(--rcord-radius-xs, 4px);
    background-color: var(--rcord-timestamp-bg);
    color: var(--rcord-timestamp-text);
    cursor: help;
  }
  .spoiler {
    border-radius: var(--radius-xs);
    background-color: var(--bg-spoiler);
    cursor: pointer;
  }
  .spoiler .veil {
    visibility: hidden;
    pointer-events: none;
  }
  .spoiler.revealed {
    background-color: var(--bg-spoiler-revealed);
    cursor: text;
  }
  @media (max-width: 767px) {
    button.mention {
      position: relative;
      min-width: 0;
      min-height: 0;
      vertical-align: baseline;
    }
    button.mention::after {
      position: absolute;
      inset: -11px -3px;
      content: "";
    }
  }
</style>
