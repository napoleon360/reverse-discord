<script lang="ts">
  import { display, spoilerHidden } from "../lib/displayPrefs";
  import { animates, motion } from "../lib/avatarMotion";
  import { tick, untrack } from "svelte";
  import type { Snippet } from "svelte";
  import type { ChatDecoration, NameLook, WornTag } from "../lib/cosmeticIds";
  import { absoluteUrl, emojiUrl, getBaseUrl } from "../lib/api";
  import { animatedAvatarUrl } from "../lib/avatarPick";
  import type { Attachment, Embed, ForwardedMessage, Id, Poll, ReactionSummary, StickerItem } from "../lib/api";
  import { guardMaskedLink, openChatOverlay } from "../lib/chatOverlay";
  import { chipKey, reactionChips, superPulses } from "../lib/superReactions";
  import type { ReactionChip } from "../lib/superReactions";
  import type { ChatPlace } from "../lib/chatOverlay";
  import type { GuildEmojis } from "../lib/emoji";
  import { minuteClock } from "../lib/clock";
  import { OFFICIAL_AVATAR, avatarSource, formatTime, initials, localeTag } from "../lib/format";
  import { activityLinkOnly, messageLoads } from "../lib/activityState";
  import { inviteCover } from "../lib/inviteCover";
  import { inviteCodeOf, inviteCodesIn } from "../lib/invites";
  import { messageLinkTarget } from "../lib/messageLinks";
  import { codeBlockView } from "../lib/codeBlockView";
  import { PLAIN_CONTEXT, parseMessage, plainExcerpt, veiledBlocks } from "../lib/markdown";
  import type { BlockNode, InlineNode, MarkdownContext } from "../lib/markdown";
  import { nameInk } from "../lib/nameInk";
  import { openInviteLanding } from "../lib/store";
  import { streamer } from "../lib/streamerMode";
  import { formatTimestamp, fullTimestamp, isoTimestamp } from "../lib/timestamps";
  import Icon from "./StartIcon.svelte";
  import OfficialBadge from "./OfficialBadge.svelte";
  import TagPill from "./TagPill.svelte";

  type ReplyPreview = { author: string; content: string; badge?: string | null };

  type ReactorList = { count: number; names: string[] };

  type KnownReactors = { stamp: string; count: number; names: string[] | null };

  type Props = {
    id: string;
    content: string;
    edited?: boolean;
    pinned?: boolean;
    reactions?: ReactionSummary[];
    attachments?: Attachment[];
    authorName: string;
    authorId?: Id | null;
    adult?: boolean;
    authorColor?: string | null;
    nameLook?: NameLook | null;
    tag?: WornTag | null;
    avatarUrl?: string | null;
    decoration?: ChatDecoration | null;
    accent?: string;
    context?: MarkdownContext;
    reply?: ReplyPreview | null;
    replyMissing?: boolean;
    highlighted?: boolean;
    canReact?: boolean;
    canReply?: boolean;
    canPin?: boolean;
    canEdit?: boolean;
    canDelete?: boolean;
    canReport?: boolean;
    canSelect?: boolean;
    selecting?: boolean;
    selected?: boolean;
    selectLocked?: boolean;
    onselectstart?: () => void;
    onselecttoggle?: () => void;
    onreport?: () => void;
    onreact?: (emoji: string, burst: boolean) => void;
    onreply?: () => void;
    onpin?: () => void;
    onedit?: (content: string) => Promise<boolean>;
    ondraft?: () => string;
    ondelete?: () => void;
    onauthor?: (event: MouseEvent) => void;
    oncontext?: (event: MouseEvent) => void;
    onauthorcontext?: (event: MouseEvent) => void;
    onjumpreply?: () => void;
    onreactors?: (emoji: string, burst: boolean) => Promise<ReactorList | null>;
    onrefresh?: () => Promise<boolean>;
    onchannel?: (channelId: Id) => void;
    onmention?: (userId: Id, event: MouseEvent) => void;
    editSignal?: number;
    oneditstart?: (signal: number) => void;
    reactionEmojis?: GuildEmojis[];
    poll?: Poll | null;
    canVote?: boolean;
    onvote?: (answerIds: number[]) => Promise<boolean>;
    saved?: boolean;
    savedFiles?: readonly Id[];
    onsave?: (attachmentId: Id | null) => void;
    embeds?: readonly Embed[];
    embedsSuppressed?: boolean;
    linkPreviews?: boolean;
    onsuppress?: () => void;
    silent?: boolean;
    expiresAt?: number | null;
    reminderAt?: number | null;
    onremind?: () => void;
    onpublish?: () => void;
    badge?: string | null;
    official?: boolean;
    officialBot?: boolean;
    lead?: Snippet;
    extra?: Snippet;
    stickers?: readonly StickerItem[];
    forwarded?: ForwardedMessage | null;
    pinged?: boolean;
    replyPinged?: boolean;
    place?: ChatPlace | null;
    canModerate?: boolean;
    veiled?: boolean;
    superGuildId?: Id | null;
    secret?: boolean;
  };

  type CustomReaction = { id: Id; name: string; animated: boolean };

  const stampOptions = $derived({ locale: localeTag($display.locale), hour12: $display.chat.clock === "12h" });
  const NO_ATTACHMENTS: Attachment[] = [];
  const NO_EMBEDS: readonly Embed[] = [];
  const HOVER_DELAY_MS = 300;
  const CUSTOM_TOKEN = /^<(a?):([A-Za-z0-9_]{2,32}):(\d{1,20})>$/;
  const NO_EMOJI_GROUPS: GuildEmojis[] = [];
  const NO_IDS: readonly Id[] = [];
  const NO_STICKERS: readonly StickerItem[] = [];
  const STILL_MOTION =
    typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;

  let {
    id,
    content,
    edited = false,
    pinned = false,
    reactions = [],
    attachments = NO_ATTACHMENTS,
    authorName,
    authorId = null,
    adult = false,
    authorColor = null,
    nameLook = null,
    tag = null,
    avatarUrl = null,
    decoration = null,
    accent = "#5865f2",
    context = PLAIN_CONTEXT,
    reply = null,
    replyMissing = false,
    highlighted = false,
    canReact = false,
    canReply = false,
    canPin = false,
    canEdit = false,
    canDelete = false,
    canReport = false,
    canSelect = false,
    selecting = false,
    selected = false,
    selectLocked = false,
    onselectstart,
    onselecttoggle,
    onreport,
    onreact,
    onreply,
    onpin,
    onedit,
    ondraft,
    ondelete,
    onauthor,
    oncontext,
    onauthorcontext,
    onjumpreply,
    onreactors,
    onrefresh,
    onchannel,
    onmention,
    editSignal = 0,
    oneditstart,
    reactionEmojis = NO_EMOJI_GROUPS,
    poll = null,
    canVote = false,
    onvote,
    saved = false,
    savedFiles = NO_IDS,
    onsave,
    embeds = NO_EMBEDS,
    embedsSuppressed = false,
    linkPreviews = true,
    onsuppress,
    silent = false,
    expiresAt = null,
    reminderAt = null,
    onremind,
    onpublish,
    badge = null,
    official = false,
    officialBot = false,
    lead,
    extra,
    stickers = NO_STICKERS,
    forwarded = null,
    pinged = false,
    replyPinged = false,
    place = null,
    canModerate = false,
    veiled = false,
    superGuildId = null,
    secret = false,
  }: Props = $props();

  let unveiled = $state(false);
  const hidden = $derived(spoilerHidden(veiled, unveiled, $display.chat.spoilers));
  let forwardUnveiled = $state(false);
  const forwardHidden = $derived(
    spoilerHidden(!veiled && forwarded?.spoiler === true, forwardUnveiled, $display.chat.spoilers),
  );

  let hovering = $state(false);
  let avatarHover = $state(false);
  let focused = $state(false);

  let editing = $state(false);
  let returnFocus: HTMLElement | null = null;
  let original = $state("");
  let reveal = $state<{ source: string; ids: Record<number, boolean> }>({ source: "", ids: {} });
  let reactors = $state<Record<string, KnownReactors>>({});
  let hovered = $state<string | null>(null);
  let burstColors = $state<Record<string, string>>({});
  const chips = $derived(reactionChips(reactions));
  const pulse = $derived($superPulses[id]);

  $effect(() => {
    const wanted = chips.filter((chip) => chip.burst && burstColors[chip.emoji] === undefined).map((chip) => chip.emoji);
    if (wanted.length === 0) {
      return;
    }
    void import("../lib/superColor").then(async (loaded) => {
      for (const emoji of wanted) {
        const custom = customReaction(emoji);
        const color = await loaded.superColor(emoji, custom === null ? null : emojiUrl(custom.id, false));
        burstColors = { ...burstColors, [emoji]: color };
      }
    }).catch(() => undefined);
  });
  let hoverTimer: ReturnType<typeof setTimeout> | null = null;

  const parsed = $derived(parseMessage(content, context));
  const forwardedBlocks = $derived(forwarded === null ? [] : veiledBlocks(forwarded.content, forwardHidden, context.channels));
  const avatar = $derived(official ? OFFICIAL_AVATAR : avatarSource(avatarUrl));
  const movingAvatar = $derived(animatedAvatarUrl(avatar));
  const shownAvatar = $derived(movingAvatar !== null && animates($motion, hovering) ? movingAvatar : avatar);

  function customReaction(emoji: string): CustomReaction | null {
    const found = CUSTOM_TOKEN.exec(emoji);
    return found === null ? null : { id: found[3], name: found[2], animated: found[1] === "a" };
  }

  function reactionLabel(emoji: string): string {
    const custom = customReaction(emoji);
    return custom === null ? emoji : `:${custom.name}:`;
  }

  function customImage(id: Id, animated: boolean): string {
    return emojiUrl(id, animated && !STILL_MOTION);
  }
  let pickField = $state<HTMLInputElement | null>(null);
  let focusPick = false;

  const hasToolbar = $derived(
    canReact ||
      canReply ||
      canPin ||
      canEdit ||
      canDelete ||
      onsave !== undefined ||
      onremind !== undefined ||
      onpublish !== undefined ||
      (canReport && onreport !== undefined) ||
      (canSelect && onselectstart !== undefined),
  );

  $effect(() => {
    if (pickField !== null && focusPick) {
      focusPick = false;
      pickField.focus();
    }
  });

  function startSelection(): void {
    focusPick = true;
    onselectstart?.();
  }

  function showReactions(emoji: string | null, burst = false): void {
    if (place !== null) {
      openChatOverlay({ kind: "reactions", place, messageId: id, emoji, burst, moderate: canModerate });
    }
  }

  function reactionMenu(event: MouseEvent, chip: ReactionChip): void {
    if (place === null) {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
    showReactions(chip.emoji, chip.burst);
  }

  function onPick(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    onselecttoggle?.();
    void tick().then(() => {
      input.checked = selected;
    });
  }
  const loads = $derived(
    messageLoads(content, parsed.links, parsed.spoilers, secret, {
      codesIn: (text) => inviteCodesIn(text, getBaseUrl()),
      codeOf: (url) => inviteCodeOf(url, getBaseUrl()),
    }),
  );
  const inviteCodes = $derived(loads.invites);
  const activityIds = $derived(loads.activities);
  const gameResultIds = $derived(loads.results);
  const reviewIds = $derived(loads.reviews);
  const cardLinks = $derived(loads.previews);
  const showCards = $derived(
    loads.remote && linkPreviews && !embedsSuppressed && embeds.length + cardLinks.length > 0,
  );

  function followLink(event: MouseEvent, url: string, label: string | null): void {
    if (label !== null) {
      guardMaskedLink(event, url, label);
      return;
    }
    if (event.ctrlKey || event.metaKey || event.shiftKey) {
      return;
    }
    const code = inviteCodeOf(url, getBaseUrl());
    if (code !== null) {
      event.preventDefault();
      openInviteLanding(code);
      return;
    }
    const linked = messageLinkTarget(url, getBaseUrl());
    if (linked !== null) {
      event.preventDefault();
      void import("../lib/linkNav").then((loaded) => loaded.followMessageLink(linked));
    }
  }

  function reactionStamp(chip: ReactionChip): string {
    return `${chip.count}:${chip.mine}`;
  }

  async function loadReactors(chip: ReactionChip): Promise<void> {
    if (onreactors === undefined) {
      return;
    }
    const key = chipKey(chip.emoji, chip.burst);
    const stamp = reactionStamp(chip);
    if (reactors[key]?.stamp === stamp) {
      return;
    }
    reactors = { ...reactors, [key]: { stamp, count: chip.count, names: null } };
    const listed = await onreactors(chip.emoji, chip.burst);
    reactors = {
      ...reactors,
      [key]: {
        stamp,
        count: listed?.count ?? chip.count,
        names: listed?.names ?? [],
      },
    };
  }

  function chipCount(chip: ReactionChip): string {
    const noun = chip.burst ? "Super Réaction" : "réaction";
    return `${chip.count} ${noun}${chip.count > 1 ? "s" : ""}`;
  }

  function reactorsLabel(chip: ReactionChip): string {
    const known = reactors[chipKey(chip.emoji, chip.burst)];
    if (known === undefined || known.names === null) {
      return "Chargement…";
    }
    if (known.names.length === 0) {
      return chipCount(chip);
    }
    const hidden = Math.max(known.count - known.names.length, 0);
    const listed = known.names.join(", ");
    const names = hidden === 0 ? listed : `${listed} et ${hidden} autre${hidden > 1 ? "s" : ""}`;
    return chip.burst ? `Super Réaction de ${names}` : names;
  }

  function clearHover(): void {
    if (hoverTimer !== null) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
  }

  function hoverReaction(chip: ReactionChip): void {
    if (onreactors === undefined) {
      return;
    }
    clearHover();
    hovered = chipKey(chip.emoji, chip.burst);
    hoverTimer = setTimeout(() => {
      hoverTimer = null;
      void loadReactors(chip);
    }, HOVER_DELAY_MS);
  }

  function leaveReaction(): void {
    clearHover();
    hovered = null;
  }

  function mentionClicked(userId: Id | null, event: MouseEvent): void {
    if (userId !== null) {
      onmention?.(userId, event);
    }
  }

  function slotHeight(attachment: Attachment): number {
    const { width, height } = attachment;
    if (width === null || height === null || width <= 0 || height <= 0) {
      return 62;
    }
    return Math.max(Math.round(height * Math.min(400 / width, 300 / height, 1)), 1) + 2;
  }

  function isRevealed(spoilerId: number): boolean {
    return reveal.source === content && reveal.ids[spoilerId] === true;
  }

  function revealSpoiler(spoilerId: number): void {
    if ($display.chat.spoilers === "never") {
      return;
    }
    const known = reveal.source === content ? reveal.ids : {};
    reveal = { source: content, ids: { ...known, [spoilerId]: true } };
  }

  function revealOnKey(event: KeyboardEvent, spoilerId: number): void {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      revealSpoiler(spoilerId);
    }
  }

  function react(emoji: string, burst = false): void {
    onreact?.(emoji, burst);
  }

  function startEdit(): void {
    original = ondraft?.() ?? content;
    editing = true;
  }

  $effect(() => {
    const signal = editSignal;
    if (signal <= 0 || !canEdit) {
      return;
    }
    untrack(() => {
      const focused = document.activeElement;
      returnFocus = focused instanceof HTMLElement && focused !== document.body ? focused : null;
      if (!editing) {
        startEdit();
      }
      oneditstart?.(signal);
    });
  });

  function cancelEdit(): void {
    editing = false;
    const target = returnFocus;
    returnFocus = null;
    if (target !== null && target.isConnected) {
      void tick().then(() => target.focus());
    }
  }

  async function saveEdit(next: string): Promise<boolean> {
    if (onedit === undefined) {
      return false;
    }
    const saved = await onedit(next);
    if (saved) {
      cancelEdit();
    }
    return saved;
  }

  function leave(): void {
    leaveReaction();
  }

  function focusLeft(event: FocusEvent): void {
    const article = event.currentTarget as HTMLElement;
    if (!(event.relatedTarget instanceof Node) || !article.contains(event.relatedTarget)) {
      focused = false;
    }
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
      >{:else if node.kind === "link"}{@const cover = inviteCover(node.url, node.text, $streamer.hideInvites)}<a
        href={cover.href ?? node.url}
        data-rcord-sensitive={cover.mark}
        target="_blank"
        rel="noopener noreferrer nofollow"
        class:masked={node.masked === true}
        title={node.masked === true && cover.href === undefined ? node.url : undefined}
        onclick={(event) => (cover.follow === undefined ? followLink(event, node.url, node.masked === true ? node.text : null) : cover.follow(event))}
        onauxclick={(event) => {
          if (cover.follow !== undefined) {
            cover.follow(event);
          } else if (node.masked === true && event.button === 1) {
            followLink(event, node.url, node.text);
          }
        }}>{node.text}</a
      >{:else if node.kind === "mention"}{#if node.target === "user"}<button
          type="button"
          class="mention"
          class:self={node.self}
          style:color={$nameInk(node.color, "mention") ?? undefined}
          style:--rcord-paint={$nameInk(node.color, "mention", true) ?? undefined}
          onclick={(event) => mentionClicked(node.id, event)}>@{node.label}</button
        >{:else}<span class="mention" class:self={node.self} style:color={$nameInk(node.color, "mention") ?? undefined}
          style:--rcord-paint={$nameInk(node.color, "mention", true) ?? undefined}
          >@{node.label}</span
        >{/if}{:else if node.kind === "channel" && node.hidden === true}<span
        class="mention channel hidden"
        data-testid="hidden-channel-mention">#{node.name}</span
      >{:else if node.kind === "channel"}<button
        type="button"
        class="mention channel"
        onclick={() => onchannel?.(node.id)}>#{node.name}</button
      >{:else if node.kind === "emoji" && !loads.remote}:{node.name}:{:else if node.kind === "emoji"}<img
        class="emoji"
        class:jumbo={parsed.emojiOnly}
        src={customImage(node.id, node.animated)}
        alt={`:${node.name}:`}
        title={`:${node.name}:`}
        loading="lazy"
        draggable="false"
      />{:else if node.kind === "timestamp"}<time
        class="timestamp"
        data-testid="timestamp"
        data-style={node.style}
        datetime={isoTimestamp(node.seconds)}
        title={fullTimestamp(node.seconds, stampOptions)}
        >{formatTimestamp(node.seconds, node.style, node.style === "R" ? $minuteClock : 0, stampOptions)}</time
      >{:else if node.kind === "spoiler"}{#if isRevealed(node.id)}<span class="spoiler revealed"
          >{@render inline(node.children)}</span
        >{:else}<span
          class="spoiler"
          role="button"
          tabindex="0"
          aria-label={$display.chat.spoilers === "never" ? "Contenu masqué par vos réglages" : "Afficher le contenu masqué"}
          onclick={() => revealSpoiler(node.id)}
          onkeydown={(event) => revealOnKey(event, node.id)}
          ><span class="veil" aria-hidden="true">{@render inline(node.children)}</span></span
        >{/if}{/if}
  {/each}
{/snippet}

{#snippet veil(testid: string, label: string, reveal: (shown: boolean) => void)}
  <button
    type="button"
    class="message-veil"
    data-testid={testid}
    disabled={$display.chat.spoilers === "never"}
    onclick={() => reveal(true)}
    onpointerenter={() => reveal($display.chat.spoilers === "hover")}
  >
    <Icon name="eye-off" size={14} />{$display.chat.spoilers === "never" ? "Spoiler masqué par vos réglages" : label}
  </button>
{/snippet}

{#snippet blockList(blocks: BlockNode[])}
  {#each blocks as block}
    {#if block.kind === "codeblock" && secret}
      {@const View = $codeBlockView}
      {#if View === null}
        <div class="codeblock">
          <div class="code-head"><span class="code-language">{block.language ?? "texte"}</span></div>
          <pre><code>{block.text}</code></pre>
        </div>
      {:else}
        <View language={block.language} text={block.text} />
      {/if}
    {:else if block.kind === "codeblock"}
      {#await import("./CodeBlock.svelte")}
        <div class="codeblock">
          <div class="code-head"><span class="code-language">{block.language ?? "texte"}</span></div>
          <pre><code>{block.text}</code></pre>
        </div>
      {:then loaded}
        <loaded.default language={block.language} text={block.text} />
      {:catch}
        <div class="codeblock">
          <div class="code-head"><span class="code-language">{block.language ?? "texte"}</span></div>
          <pre><code>{block.text}</code></pre>
        </div>
      {/await}
    {:else if block.kind === "quote"}
      <blockquote>{@render inline(block.children)}</blockquote>
    {:else if block.kind === "heading"}
      {#if block.level === 1}
        <h1 class="md-heading">{@render inline(block.children)}</h1>
      {:else if block.level === 2}
        <h2 class="md-heading">{@render inline(block.children)}</h2>
      {:else}
        <h3 class="md-heading">{@render inline(block.children)}</h3>
      {/if}
    {:else if block.kind === "subtext"}
      <p class="md-subtext">{@render inline(block.children)}</p>
    {:else}
      <p>{@render inline(block.children)}</p>
    {/if}
  {/each}
{/snippet}

<article
  class="message"
  class:mentioned={parsed.mentionsSelf || pinged}
  class:highlighted
  class:selecting
  class:selected={selecting && selected}
  id={`message-${id}`}
  onmouseenter={() => (hovering = true)}
  onfocusin={() => (focused = true)}
  onfocusout={focusLeft}
  onmouseleave={() => {
    hovering = false;
    leave();
  }}
  oncontextmenu={(event) => oncontext?.(event)}
>
  {#if reply}
    <button type="button" class="reply-context" onclick={() => onjumpreply?.()}>
      <span class="reply-arrow" aria-hidden="true"><Icon name="thread" size={14} /></span>
      <strong>{replyPinged ? "@" : ""}{reply.author}</strong>
      {#if reply.badge}<span class="app-badge" data-testid="reply-badge">{reply.badge}</span>{/if}
      <span class="reply-excerpt">{plainExcerpt(reply.content)}</span>
    </button>
  {:else if replyMissing}
    <p class="reply-context missing">
      <span class="reply-arrow" aria-hidden="true"><Icon name="thread" size={14} /></span>
      Message d'origine indisponible
    </p>
  {/if}

  <div class="row">
    {#if selecting}
      <label class="pick">
        <input
          type="checkbox"
          checked={selected}
          disabled={selectLocked && !selected}
          aria-label={`Sélectionner le message de ${authorName}, ${formatTime(id)}`}
          data-testid={`select-message-${id}`}
          bind:this={pickField}
          onchange={onPick}
        />
      </label>
    {/if}
    <button
      type="button"
      class="avatar"
      class:decorated={decoration !== null}
      style:background={avatar === null ? accent : undefined}
      aria-label={`Profil de ${authorName}`}
      onclick={(event) => onauthor?.(event)}
      oncontextmenu={(event) => onauthorcontext?.(event)}
      onpointerenter={() => (avatarHover = true)}
      onpointerleave={() => (avatarHover = false)}
    >
      {#if shownAvatar}
        <img src={shownAvatar} alt="" loading="lazy" referrerpolicy="no-referrer" />
      {:else}
        {initials(authorName)}
      {/if}
      {#if decoration !== null}
        <img
          class="rcord-decoration"
          src={avatarHover ? decoration.moving : decoration.still}
          alt=""
          aria-hidden="true"
          data-testid="message-decoration"
        />
      {/if}
    </button>

    <div class="body">
      <header>
        <button
          type="button"
          class="author rcord-name"
          data-name-font={nameLook?.font}
          data-gradient={nameLook?.gradient ? "" : undefined}
          style:color={$nameInk(authorColor, "message") ?? nameLook?.color ?? undefined}
          style:--rcord-paint={$nameInk(authorColor, "message", true) ?? undefined}
          style:--name-from={nameLook?.gradient ? nameLook.color : undefined}
          style:--name-to={nameLook?.gradient ?? undefined}
          onclick={(event) => onauthor?.(event)}
          oncontextmenu={(event) => onauthorcontext?.(event)}
        >
          {authorName}
        </button>
        {#if tag !== null}
          <TagPill {tag} />
        {/if}
        {#if official}
          <OfficialBadge />
        {:else}
          {#if officialBot}
            <OfficialBadge compact kind="bot" />
          {/if}
          {#if badge !== null}
            <span class="app-badge" data-testid="author-badge">{badge}</span>
          {/if}
        {/if}
        <time>{formatTime(id, $display.chat.clock, $display.locale)}</time>
        {#if pinned}
          <span class="tag" title="Message épinglé"><Icon name="pin" size={12} />épinglé</span>
        {/if}
        {#if edited}
          <span class="edited">(modifié)</span>
        {/if}
        {#if silent}
          <span
            class="quiet"
            title="Message silencieux : envoyé sans son ni notification"
            data-testid="silent-badge"
          >
            <Icon name="bell-off" size={11} />Silencieux
          </span>
        {/if}
        {#if expiresAt !== null && expiresAt !== undefined}
          {#await import("./EphemeralTag.svelte") then loaded}
            <loaded.default expiresAt={expiresAt ?? 0} />
          {:catch}
            <span class="sr-only">Module indisponible hors ligne.</span>
          {/await}
        {/if}
        {#if reminderAt !== null && reminderAt !== undefined}
          <span
            class="quiet"
            title={`Rappel prévu le ${new Date(reminderAt * 1000).toLocaleString("fr-FR")}`}
            data-testid="reminder-badge"
          >
            <Icon name="clock" size={11} />{new Date(reminderAt * 1000).toLocaleTimeString("fr-FR", {
              hour: "2-digit",
              minute: "2-digit",
            })}
          </span>
        {/if}
      </header>

      {#if editing}
        {#await import("./MessageEditor.svelte") then loaded}
          <loaded.default initial={original} canBeEmpty={attachments.length > 0} onsave={saveEdit} oncancel={cancelEdit} />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Éditeur indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      {:else}
        {#if hidden}
          {@render veil("spoiler-veil", "Spoiler : afficher le message", (shown) => (unveiled = shown))}
        {/if}
        {#if forwarded && !hidden}
          <div class="forwarded" data-testid="forwarded-message">
            <span class="forwarded-tag"><span class="forward-mark"><Icon name="reply" size={12} /></span>Transféré</span>
            <span class="forwarded-author">{forwarded.author_name === "" ? "Utilisateur supprimé" : forwarded.author_name}{#if forwarded.author_bot}&nbsp;<span class="app-badge" data-testid="forward-badge">APP</span>{/if}</span>
            {#if forwardHidden}
              {@render veil("forward-veil", "Spoiler : afficher le message transféré", (shown) => (forwardUnveiled = shown))}
            {:else if forwardedBlocks.length > 0}
              <div class="content">{@render blockList(forwardedBlocks)}</div>
            {/if}
            {#if forwarded.attachment_count > attachments.length}
              <span class="forwarded-files">{forwarded.attachment_count - attachments.length} fichier(s) non copié(s)</span>
            {/if}
          </div>
        {/if}
        {#if lead && !hidden}
          {@render lead()}
        {/if}
        {#if !hidden && parsed.blocks.length > 0 && !(activityIds.length + gameResultIds.length + reviewIds.length > 0 && activityLinkOnly(content))}
          <div class="content" class:jumbo={parsed.emojiOnly}>{@render blockList(parsed.blocks)}</div>
        {/if}
        {#if stickers.length > 0 && !hidden}
          <div class="stickers">
            {#each stickers as sticker (sticker.id)}
              <img
                class="sticker"
                src={absoluteUrl(sticker.url) ?? ""}
                alt={sticker.name}
                title={sticker.name}
                width="160"
                height="160"
                loading="lazy"
                draggable="false"
                data-testid="message-sticker"
              />
            {/each}
          </div>
        {/if}

        {#if extra && !hidden}
          {@render extra()}
        {/if}

        {#if showCards && !hidden}
          {#await import("./EmbedList.svelte") then loaded}
            {@const EmbedList = loaded.default}
            <EmbedList {embeds} links={cardLinks} {authorId} {adult} {onsuppress} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Aperçus de liens indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}

        {#if inviteCodes.length > 0 && !hidden}
          {#await import("./InviteCard.svelte") then loaded}
            {@const InviteCard = loaded.default}
            {#each inviteCodes as code (code)}
              <InviteCard {code} />
            {/each}
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Carte d'invitation indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}

        {#if activityIds.length > 0 && !hidden}
          {#await import("./ActivityInviteCard.svelte") then loaded}
            {@const ActivityInviteCard = loaded.default}
            {#each activityIds as sessionId (sessionId)}
              <ActivityInviteCard {sessionId} />
            {/each}
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Invitation à une activité indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}

        {#if gameResultIds.length > 0 && !hidden}
          {#await import("./activities/GameResultCard.svelte") then loaded}
            {@const GameResultCard = loaded.default}
            {#each gameResultIds as resultId (resultId)}
              <GameResultCard {resultId} />
            {/each}
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Résultat de partie indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}

        {#if reviewIds.length > 0 && !hidden}
          {#await import("./activities/review/ReviewShareCard.svelte") then loaded}
            {#each reviewIds as resultId (resultId)}
              <loaded.default {resultId} />
            {/each}
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Bilan de partie indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}

        {#if poll !== null && !hidden}
          {#await import("./PollView.svelte") then loaded}
            {@const PollView = loaded.default}
            <PollView
              messageId={id}
              {poll}
              canVote={canVote && onvote !== undefined}
              onvote={(answerIds: number[]) => onvote?.(answerIds) ?? Promise.resolve(false)}
            />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Sondage indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}

        {#if attachments.length > 0}
          {#await import("./MessageAttachments.svelte")}
            <div class="attachment-slots" aria-hidden="true">
              {#each attachments as attachment (attachment.id)}
                <span class="attachment-slot" style:height={`${slotHeight(attachment)}px`}></span>
              {/each}
            </div>
          {:then loaded}
            <loaded.default {attachments} {savedFiles} {authorId} {adult} {onsave} {onrefresh} />
          {:catch}
            <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Pièces jointes indisponible hors ligne : reconnectez-vous puis réessayez.</p>
          {/await}
        {/if}

        {#if reactions.length > 0}
          <div class="reactions">
            {#each chips as chip (chipKey(chip.emoji, chip.burst))}
              {@const custom = customReaction(chip.emoji)}
              <span class="reaction-wrap">
                <button
                  type="button"
                  class="reaction"
                  class:mine={chip.mine}
                  class:super={chip.burst}
                  style:--burst-color={chip.burst ? burstColors[chip.emoji] : undefined}
                  aria-pressed={chip.mine}
                  aria-label={`${reactionLabel(chip.emoji)} ${chipCount(chip)}`}
                  data-testid={chip.burst ? "super-reaction" : undefined}
                  disabled={!canReact && !chip.mine}
                  onclick={() => react(chip.emoji, chip.burst)}
                  onmouseenter={() => hoverReaction(chip)}
                  onmouseleave={leaveReaction}
                  onfocus={() => hoverReaction(chip)}
                  onblur={leaveReaction}
                  oncontextmenu={(event) => reactionMenu(event, chip)}
                >
                  {#if custom}
                    <img
                      class="reaction-emoji"
                      src={customImage(custom.id, custom.animated)}
                      alt=""
                      loading="lazy"
                    />
                  {:else}
                    <span aria-hidden="true">{chip.emoji}</span>
                  {/if}
                  <span class="count">{chip.count}</span>
                  {#if chip.burst && pulse !== undefined && pulse.emoji === chip.emoji}
                    {#key pulse.stamp}
                      <span class="super-burst" aria-hidden="true" data-testid="super-burst"></span>
                    {/key}
                  {/if}
                </button>
                {#if hovered === chipKey(chip.emoji, chip.burst)}
                  <span class="reactors-tip" role="tooltip">{reactorsLabel(chip)}</span>
                {/if}
              </span>
            {/each}
            {#if place !== null}
              <button
                type="button"
                class="reaction details"
                title="Voir les réactions"
                aria-label="Voir les réactions"
                data-testid="reaction-details"
                onclick={() => showReactions(null)}
              >
                <Icon name="more" size={16} />
              </button>
            {/if}
          </div>
        {/if}
      {/if}
    </div>
  </div>

  {#if hasToolbar && !editing && !selecting && (hovering || focused)}
    {#await import("./MessageToolbar.svelte") then loaded}
      <loaded.default
        {canReact}
        {canReply}
        {canPin}
        {canEdit}
        {canDelete}
        {canReport}
        {canSelect}
        {pinned}
        {saved}
        {reactions}
        {reactionEmojis}
        {superGuildId}
        canSuper={canReact}
        onreact={(emoji: string, burst: boolean) => onreact?.(emoji, burst)}
        onreply={onreply}
        onpin={onpin}
        onsave={onsave}
        onremind={onremind}
        onselect={canSelect && onselectstart ? startSelection : undefined}
        onedit={startEdit}
        ondelete={() => ondelete?.()}
        onreport={onreport}
        {onpublish}
      />
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/if}
</article>

<style>
  .emoji {
    display: inline-block;
    width: 1.375em;
    height: 1.375em;
    margin: 0 0.05em;
    vertical-align: -0.3em;
    object-fit: contain;
  }
  .emoji.jumbo {
    width: 3rem;
    height: 3rem;
    vertical-align: middle;
  }
  .content.jumbo p {
    font-size: 2.25rem;
    line-height: 1.2;
  }
  .reaction-emoji {
    width: 1.125rem;
    height: 1.125rem;
    object-fit: contain;
  }
  .message {
    position: relative;
    padding: 7px 20px 7px 18px;
    border-left: 2px solid transparent;
    transition: background-color var(--transition);
  }
  .message:hover,
  .message:focus-within {
    background-color: var(--bg-message-hover);
  }
  .message.mentioned {
    border-left-color: var(--warning);
    background-color: var(--bg-warning-tint);
  }
  .message.highlighted {
    border-left-color: var(--brand);
    background-color: var(--bg-accent-tint);
  }
  .message.selected {
    border-left-color: var(--brand);
    background-color: var(--bg-accent-tint);
  }
  .message.selecting .reply-context {
    max-width: calc(100% - 92px);
    margin-left: 92px;
  }
  .pick {
    display: flex;
    flex: none;
    align-items: flex-start;
    justify-content: center;
    cursor: pointer;
  }
  .pick input {
    position: relative;
    display: grid;
    place-items: center;
    width: 24px;
    height: 40px;
    margin: 0;
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background-color: transparent;
    cursor: pointer;
    appearance: none;
  }
  .pick input::before {
    box-sizing: border-box;
    width: 20px;
    height: 20px;
    border: 2px solid var(--border-neutral);
    border-radius: var(--radius-sm);
    content: "";
    transition:
      background-color var(--transition),
      border-color var(--transition);
  }
  .pick input::after {
    position: absolute;
    top: 50%;
    left: 50%;
    width: 5px;
    height: 10px;
    border: solid var(--text-on-accent);
    border-width: 0 2px 2px 0;
    content: "";
    opacity: 0;
    transform: translate(-50%, -60%) rotate(45deg);
  }
  .pick input:checked::before {
    border-color: var(--accent);
    background-color: var(--accent);
  }
  .pick input:checked::after {
    opacity: 1;
  }
  .pick input:disabled {
    cursor: default;
    opacity: 0.5;
  }
  .reply-context {
    display: flex;
    align-items: center;
    gap: 6px;
    box-sizing: border-box;
    max-width: calc(100% - 54px);
    margin: 0 0 3px 54px;
    padding: 0;
    border: 0;
    background-color: transparent;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-align: left;
    cursor: pointer;
    transition: color var(--transition);
  }
  button.reply-context:hover {
    color: var(--text-strong);
  }
  .reply-context.missing {
    cursor: default;
    font-style: italic;
  }
  .reply-arrow {
    display: inline-flex;
    flex: none;
    color: var(--text-faint);
  }
  .reply-excerpt {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .row {
    display: flex;
    gap: 14px;
  }
  .avatar {
    flex: none;
    width: 40px;
    height: 40px;
    margin-top: 2px;
    padding: 0;
    overflow: hidden;
    border: 0;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.8125rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    cursor: pointer;
    box-shadow: 0 0 0 1px var(--border-subtle);
    transition:
      box-shadow var(--transition),
      transform var(--transition);
  }
  .avatar:hover {
    box-shadow: 0 0 0 2px var(--brand);
  }
  .avatar:active {
    transform: scale(0.96);
  }
  .avatar img:not(.rcord-decoration) {
    display: block;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .avatar.decorated {
    position: relative;
    overflow: visible;
  }
  .avatar.decorated img:not(.rcord-decoration) {
    border-radius: 50%;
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
  .app-badge {
    align-self: center;
    padding: 0 5px;
    border-radius: 4px;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-size: 0.625rem;
    font-weight: 700;
    letter-spacing: 0.04em;
    line-height: 1.6;
  }
  .author {
    padding: 0;
    border: 0;
    border-radius: var(--radius-xs);
    background-color: transparent;
    color: var(--text-strong);
    font-size: 0.9375rem;
    font-weight: 600;
    line-height: 1.375;
    cursor: pointer;
  }
  .author:hover {
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  time,
  .edited,
  .tag {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  time {
    font-variant-numeric: tabular-nums;
    letter-spacing: 0.01em;
  }
  .tag {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 1px 7px 1px 5px;
    border-radius: var(--radius-pill);
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
    font-weight: 600;
  }
  .quiet {
    display: inline-flex;
    align-items: center;
    gap: 3px;
    color: var(--text-faint);
    font-size: 0.6875rem;
    font-weight: 500;
  }
  .content {
    font-size: 0.9375rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
  }
  .content p,
  .content blockquote {
    margin: 1px 0;
    white-space: pre-wrap;
  }
  .content blockquote {
    margin: 4px 0;
    padding: 1px 0 1px 12px;
    border-left: 3px solid var(--border-strong);
    border-radius: 2px;
    color: var(--text-normal);
  }
  .content a {
    color: var(--text-link);
    text-decoration: underline;
    text-decoration-thickness: 1px;
    text-underline-offset: 3px;
  }
  .content a:hover {
    text-decoration-thickness: 2px;
  }
  .timestamp {
    padding: 0 3px;
    border-radius: var(--rcord-radius-xs, 4px);
    background-color: var(--rcord-timestamp-bg);
    color: var(--rcord-timestamp-text);
    cursor: help;
  }
  .timestamp:hover {
    background-color: var(--rcord-timestamp-bg-hover);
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
  .mention.self {
    background-color: var(--bg-mention-self);
    color: var(--text-warning);
  }
  .mention.hidden {
    color: var(--text-muted);
    font-style: italic;
  }
  .attachment-slots {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin-top: 6px;
  }
  .attachment-slot {
    display: block;
    width: min(400px, 100%);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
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
  .message-veil {
    display: inline-flex;
    gap: 6px;
    align-items: center;
    min-height: 32px;
    margin-top: 2px;
    padding: 4px 12px;
    border: 0;
    border-radius: var(--radius-sm);
    background-color: var(--bg-spoiler);
    color: var(--text-normal);
    font: inherit;
    font-size: 0.875rem;
    cursor: pointer;
  }
  .message-veil:disabled {
    cursor: not-allowed;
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
    padding: 2px 9px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-pill);
    background-color: var(--bg-secondary);
    color: var(--text-normal);
    font-size: 0.875rem;
    cursor: pointer;
    transition:
      background-color var(--transition),
      border-color var(--transition),
      transform var(--transition);
  }
  .reaction:hover:not(:disabled) {
    border-color: var(--border-strong);
    background-color: var(--bg-hover);
  }
  .reaction:active:not(:disabled) {
    transform: scale(0.96);
  }
  .reaction.mine {
    border-color: var(--brand);
    background-color: var(--bg-accent-soft);
  }
  .reaction.super {
    --burst-tint: var(--burst-color, var(--brand));
    position: relative;
    border-color: color-mix(in srgb, var(--burst-tint) 70%, var(--border-subtle));
    background-color: color-mix(in srgb, var(--burst-tint) 14%, var(--bg-secondary));
    box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--burst-tint) 35%, transparent);
  }
  .reaction.super.mine {
    border-color: var(--burst-tint);
    background-color: color-mix(in srgb, var(--burst-tint) 26%, var(--bg-secondary));
  }
  .super-burst {
    position: absolute;
    inset: -6px;
    border: 2px solid var(--burst-tint);
    border-radius: var(--radius-pill);
    opacity: 0;
    pointer-events: none;
    animation: super-burst 250ms cubic-bezier(0.2, 0, 0, 1);
  }
  @keyframes super-burst {
    from {
      opacity: 0.9;
      transform: scale(0.7);
    }
    to {
      opacity: 0;
      transform: scale(1.25);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .super-burst {
      display: none;
    }
  }
  :global(:root[data-rcord-motion="reduced"]) .super-burst {
    display: none;
  }
  .reaction:disabled {
    cursor: default;
  }
  .reaction .count {
    font-size: 0.75rem;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .reaction.details {
    padding: 1px 6px;
    color: var(--text-faint);
  }
  .reaction-wrap {
    position: relative;
    display: inline-flex;
  }
  .reactors-tip {
    position: absolute;
    bottom: calc(100% + 6px);
    left: 0;
    z-index: 3;
    width: max-content;
    max-width: 260px;
    padding: 6px 10px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--bg-floating);
    color: var(--text-normal);
    font-size: 0.75rem;
    box-shadow: var(--shadow-md);
    pointer-events: none;
  }
  .forwarded {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 4px 0 2px;
    padding: 6px 10px 6px 12px;
    border-left: 3px solid var(--border-strong, var(--border-muted));
    border-radius: 4px;
    background-color: var(--bg-secondary);
  }
  .forwarded-tag {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-faint);
    font-size: 0.75rem;
    font-style: italic;
  }
  .forward-mark {
    display: inline-flex;
    transform: scaleX(-1);
  }
  .forwarded-author {
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .forwarded-files {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .stickers {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 4px;
  }
  .sticker {
    width: 160px;
    height: 160px;
    object-fit: contain;
  }
  .content :global(.md-heading) {
    margin: 6px 0 2px;
    color: var(--text-strong);
    line-height: 1.3;
  }
  .content h1.md-heading {
    font-size: 1.5rem;
  }
  .content h2.md-heading {
    font-size: 1.25rem;
  }
  .content h3.md-heading {
    font-size: 1.0625rem;
  }
  .content .md-subtext {
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .content a.masked {
    text-decoration: underline dotted;
  }
  @media (max-width: 767px) {
    .message {
      padding: 6px 12px 6px 10px;
    }
    .row {
      gap: 10px;
    }
    .avatar {
      width: 44px;
      height: 44px;
    }
    .pick input {
      width: 44px;
      height: 44px;
    }
    .message-veil {
      min-height: 44px;
    }
    .reply-context {
      margin-left: 54px;
    }
    .message.selecting .reply-context {
      max-width: calc(100% - 108px);
      margin-left: 108px;
    }
    .reaction {
      min-height: 44px;
      padding: 2px 12px;
    }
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
