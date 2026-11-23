<script lang="ts">
  import { display } from "../lib/displayPrefs";
  import { tick, untrack } from "svelte";
  import { absoluteUrl, animatedAvatarUrl, emojiUrl, getBaseUrl } from "../lib/api";
  import type { Attachment, Embed, Id, Poll, ReactionSummary } from "../lib/api";
  import { customToken } from "../lib/emoji";
  import type { GuildEmojis } from "../lib/emoji";
  import { avatarSource, formatBytes, formatTime, initials } from "../lib/format";
  import { inviteCodeOf, inviteCodesIn } from "../lib/invites";
  import { messageLinkTarget } from "../lib/messageLinks";
  import { openLightbox } from "../lib/lightbox";
  import type { LightboxItem } from "../lib/lightbox";
  import { PLAIN_CONTEXT, parseMessage, plainExcerpt } from "../lib/markdown";
  import type { InlineNode, MarkdownContext } from "../lib/markdown";
  import { openInviteLanding } from "../lib/store";
  import EphemeralTag from "./EphemeralTag.svelte";
  import Icon from "./Icon.svelte";

  type ReplyPreview = { author: string; content: string };

  type ReactorList = { count: number; names: string[] };

  type KnownReactors = { stamp: string; count: number; names: string[] | null };

  type MediaKind = "image" | "audio" | "video" | "file";

  type Props = {
    id: string;
    content: string;
    edited?: boolean;
    pinned?: boolean;
    reactions?: ReactionSummary[];
    attachments?: Attachment[];
    authorName: string;
    authorColor?: string | null;
    avatarUrl?: string | null;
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
    onreact?: (emoji: string) => void;
    onreply?: () => void;
    onpin?: () => void;
    onedit?: (content: string) => Promise<boolean>;
    ondraft?: () => string;
    ondelete?: () => void;
    onauthor?: (event: MouseEvent) => void;
    oncontext?: (event: MouseEvent) => void;
    onauthorcontext?: (event: MouseEvent) => void;
    onjumpreply?: () => void;
    onreactors?: (emoji: string) => Promise<ReactorList | null>;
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
  };

  type CustomReaction = { id: Id; name: string; animated: boolean };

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
  const IMAGE_TYPES: readonly string[] = ["image/png", "image/jpeg", "image/gif", "image/webp"];
  const AUDIO_TYPES: readonly string[] = [
    "audio/mpeg",
    "audio/ogg",
    "audio/wav",
    "audio/flac",
    "audio/mp4",
    "audio/aac",
    "audio/webm",
  ];
  const VIDEO_TYPES: readonly string[] = ["video/mp4", "video/webm", "video/ogg"];
  const NO_ATTACHMENTS: Attachment[] = [];
  const NO_EMBEDS: readonly Embed[] = [];
  const THUMB_MAX_WIDTH = 400;
  const THUMB_MAX_HEIGHT = 300;
  const REFRESH_GAP_MS = 30_000;
  const EXPIRY_MARGIN_MS = 5_000;
  const HOVER_DELAY_MS = 300;
  const CUSTOM_TOKEN = /^<(a?):([A-Za-z0-9_]{2,32}):(\d{1,20})>$/;
  const NO_EMOJI_GROUPS: GuildEmojis[] = [];
  const NO_IDS: readonly Id[] = [];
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
    authorColor = null,
    avatarUrl = null,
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
  }: Props = $props();

  let hovering = $state(false);

  let pickerOpen = $state(false);
  let editing = $state(false);
  let editField = $state<HTMLTextAreaElement | undefined>(undefined);
  let returnFocus: HTMLElement | null = null;
  let saving = $state(false);
  let draft = $state("");
  let original = "";
  let confirmingDelete = $state(false);
  let reveal = $state<{ source: string; ids: Record<number, boolean> }>({ source: "", ids: {} });
  let failedMedia = $state<Record<string, string>>({});
  let reactors = $state<Record<string, KnownReactors>>({});
  let hovered = $state<string | null>(null);
  let detailsOpen = $state(false);
  let hoverTimer: ReturnType<typeof setTimeout> | null = null;
  let lastRefresh = 0;

  const parsed = $derived(parseMessage(content, context));
  const avatar = $derived(avatarSource(avatarUrl));
  const movingAvatar = $derived(STILL_MOTION ? null : animatedAvatarUrl(avatar));
  const shownAvatar = $derived(hovering && movingAvatar !== null ? movingAvatar : avatar);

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
    confirmingDelete = false;
    pickerOpen = false;
    onselectstart?.();
  }

  function onPick(event: Event): void {
    const input = event.currentTarget as HTMLInputElement;
    onselecttoggle?.();
    void tick().then(() => {
      input.checked = selected;
    });
  }
  const inviteCodes = $derived(inviteCodesIn(content, getBaseUrl()));
  const previewLinks = $derived(
    inviteCodes.length === 0
      ? parsed.links
      : parsed.links.filter((link) => inviteCodeOf(link.url, getBaseUrl()) === null),
  );
  const cardLinks = $derived(parsed.spoilers === 0 ? previewLinks : []);
  const showCards = $derived(
    linkPreviews && !embedsSuppressed && embeds.length + cardLinks.length > 0,
  );

  function followLink(event: MouseEvent, url: string): void {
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

  function mediaKind(attachment: Attachment): MediaKind {
    const type = attachment.content_type ?? "";
    if (failedMedia[attachment.id] === attachment.url) {
      return "file";
    }
    if (IMAGE_TYPES.includes(type)) {
      return "image";
    }
    if (AUDIO_TYPES.includes(type)) {
      return "audio";
    }
    return VIDEO_TYPES.includes(type) ? "video" : "file";
  }

  function thumbSize(attachment: Attachment): { width: number; height: number } | null {
    const { width, height } = attachment;
    if (width === null || height === null || width <= 0 || height <= 0) {
      return null;
    }
    const scale = Math.min(THUMB_MAX_WIDTH / width, THUMB_MAX_HEIGHT / height, 1);
    return {
      width: Math.max(Math.round(width * scale), 1),
      height: Math.max(Math.round(height * scale), 1),
    };
  }

  async function mediaFailed(attachment: Attachment): Promise<void> {
    const failedUrl = attachment.url;
    if (failedMedia[attachment.id] === failedUrl) {
      return;
    }
    const now = Date.now();
    if (onrefresh !== undefined && now - lastRefresh > REFRESH_GAP_MS) {
      lastRefresh = now;
      const refreshed = await onrefresh();
      const current = attachments.find((entry) => entry.id === attachment.id);
      if (refreshed && current !== undefined && current.url !== failedUrl) {
        return;
      }
    }
    failedMedia = { ...failedMedia, [attachment.id]: failedUrl };
  }

  function linkExpired(url: string): boolean {
    try {
      const expiry = Number(new URL(url).searchParams.get("exp"));
      return (
        Number.isFinite(expiry) && expiry > 0 && expiry * 1000 <= Date.now() + EXPIRY_MARGIN_MS
      );
    } catch {
      return false;
    }
  }

  async function openAttachment(event: MouseEvent, attachment: Attachment): Promise<void> {
    const url = absoluteUrl(attachment.url);
    if (url === null || onrefresh === undefined || !linkExpired(url)) {
      return;
    }
    event.preventDefault();
    const tab = window.open("about:blank", "_blank");
    lastRefresh = Date.now();
    const refreshed = await onrefresh();
    const current = attachments.find((entry) => entry.id === attachment.id);
    const next = refreshed && current !== undefined ? absoluteUrl(current.url) : null;
    if (tab === null) {
      return;
    }
    if (next === null) {
      tab.close();
      return;
    }
    tab.opener = null;
    tab.location.replace(next);
  }

  function gallery(): LightboxItem[] {
    const items: LightboxItem[] = [];
    for (const attachment of attachments) {
      const url = absoluteUrl(attachment.url);
      if (url !== null && mediaKind(attachment) === "image") {
        items.push({
          key: attachment.id,
          src: url,
          fallback: absoluteUrl(attachment.thumb_url),
          original: url,
          name: attachment.filename,
          download: true,
        });
      }
    }
    return items;
  }

  async function zoomAttachment(event: MouseEvent, attachment: Attachment): Promise<void> {
    if (event.ctrlKey || event.metaKey || event.shiftKey) {
      await openAttachment(event, attachment);
      return;
    }
    event.preventDefault();
    const url = absoluteUrl(attachment.url);
    if (url !== null && onrefresh !== undefined && linkExpired(url)) {
      lastRefresh = Date.now();
      await onrefresh();
    }
    openLightbox(gallery(), attachment.id);
  }

  function reactionStamp(reaction: ReactionSummary): string {
    return `${reaction.count}:${reaction.me}`;
  }

  async function loadReactors(reaction: ReactionSummary): Promise<void> {
    if (onreactors === undefined) {
      return;
    }
    const stamp = reactionStamp(reaction);
    if (reactors[reaction.emoji]?.stamp === stamp) {
      return;
    }
    reactors = { ...reactors, [reaction.emoji]: { stamp, count: reaction.count, names: null } };
    const listed = await onreactors(reaction.emoji);
    reactors = {
      ...reactors,
      [reaction.emoji]: {
        stamp,
        count: listed?.count ?? reaction.count,
        names: listed?.names ?? [],
      },
    };
  }

  function reactorsLabel(reaction: ReactionSummary): string {
    const known = reactors[reaction.emoji];
    if (known === undefined || known.names === null) {
      return "Chargement…";
    }
    if (known.names.length === 0) {
      return `${reaction.count} réaction${reaction.count > 1 ? "s" : ""}`;
    }
    const hidden = Math.max(known.count - known.names.length, 0);
    const listed = known.names.join(", ");
    return hidden === 0 ? listed : `${listed} et ${hidden} autre${hidden > 1 ? "s" : ""}`;
  }

  function clearHover(): void {
    if (hoverTimer !== null) {
      clearTimeout(hoverTimer);
      hoverTimer = null;
    }
  }

  function hoverReaction(reaction: ReactionSummary): void {
    if (onreactors === undefined) {
      return;
    }
    clearHover();
    hovered = reaction.emoji;
    hoverTimer = setTimeout(() => {
      hoverTimer = null;
      void loadReactors(reaction);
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

  $effect(() => {
    const listed = reactions;
    if (detailsOpen) {
      untrack(() => {
        for (const reaction of listed) {
          void loadReactors(reaction);
        }
      });
    }
  });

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
    original = ondraft?.() ?? content;
    draft = original;
    editing = true;
    pickerOpen = false;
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
    void tick().then(() => {
      if (editField !== undefined) {
        editField.focus();
        editField.setSelectionRange(editField.value.length, editField.value.length);
        editField.scrollIntoView({ block: "nearest" });
      }
    });
  });

  function cancelEdit(): void {
    editing = false;
    draft = "";
    const target = returnFocus;
    returnFocus = null;
    if (target !== null && target.isConnected) {
      void tick().then(() => target.focus());
    }
  }

  async function submitEdit(): Promise<void> {
    const next = draft.trim();
    if (saving || (next === "" && attachments.length === 0) || onedit === undefined) {
      return;
    }
    if (next === original.trim()) {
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
    leaveReaction();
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
        data-rcord-sensitive={inviteCodeOf(node.url, null) === null ? undefined : "invite"}
        target="_blank"
        rel="noopener noreferrer nofollow"
        onclick={(event) => followLink(event, node.url)}>{node.text}</a
      >{:else if node.kind === "mention"}{#if node.target === "user"}<button
          type="button"
          class="mention"
          class:self={node.self}
          style:color={node.color ?? undefined}
          onclick={(event) => mentionClicked(node.id, event)}>@{node.label}</button
        >{:else}<span class="mention" class:self={node.self} style:color={node.color ?? undefined}
          >@{node.label}</span
        >{/if}{:else if node.kind === "channel"}<button
        type="button"
        class="mention channel"
        onclick={() => onchannel?.(node.id)}>#{node.name}</button
      >{:else if node.kind === "emoji"}<img
        class="emoji"
        class:jumbo={parsed.emojiOnly}
        src={customImage(node.id, node.animated)}
        alt={`:${node.name}:`}
        title={`:${node.name}:`}
        loading="lazy"
        draggable="false"
      />{:else if node.kind === "spoiler"}{#if isRevealed(node.id)}<span class="spoiler revealed"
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
  class:selecting
  class:selected={selecting && selected}
  id={`message-${id}`}
  onmouseenter={() => (hovering = true)}
  onmouseleave={() => {
    hovering = false;
    leave();
  }}
  oncontextmenu={(event) => oncontext?.(event)}
>
  {#if reply}
    <button type="button" class="reply-context" onclick={() => onjumpreply?.()}>
      <span class="reply-arrow" aria-hidden="true"><Icon name="thread" size={14} /></span>
      <strong>{reply.author}</strong>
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
      style:background={avatar === null ? accent : undefined}
      aria-label={`Profil de ${authorName}`}
      onclick={(event) => onauthor?.(event)}
      oncontextmenu={(event) => onauthorcontext?.(event)}
    >
      {#if shownAvatar}
        <img src={shownAvatar} alt="" loading="lazy" referrerpolicy="no-referrer" />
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
          oncontextmenu={(event) => onauthorcontext?.(event)}
        >
          {authorName}
        </button>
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
          <EphemeralTag {expiresAt} />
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
        <form class="editor" onsubmit={onEditSubmit}>
          <textarea
            bind:this={editField}
            bind:value={draft}
            maxlength="4000"
            rows="3"
            aria-label="Modifier le message"
            onkeydown={onEditKey}
          ></textarea>
          <div class="editor-actions">
            <button type="submit" class="button-primary" disabled={saving || draft.trim() === ""}>Enregistrer</button>
            <button type="button" class="button-quiet" onclick={cancelEdit}>Annuler</button>
            <span class="hint">Entrée pour enregistrer, Échap pour annuler</span>
          </div>
        </form>
      {:else}
        <div class="content" class:jumbo={parsed.emojiOnly}>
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

        {#if showCards}
          {#await import("./EmbedList.svelte") then loaded}
            {@const EmbedList = loaded.default}
            <EmbedList {embeds} links={cardLinks} {onsuppress} />
          {/await}
        {/if}

        {#if inviteCodes.length > 0}
          {#await import("./InviteCard.svelte") then loaded}
            {@const InviteCard = loaded.default}
            {#each inviteCodes as code (code)}
              <InviteCard {code} />
            {/each}
          {/await}
        {/if}

        {#if poll !== null}
          {#await import("./PollView.svelte") then loaded}
            {@const PollView = loaded.default}
            <PollView
              messageId={id}
              {poll}
              canVote={canVote && onvote !== undefined}
              onvote={(answerIds: number[]) => onvote?.(answerIds) ?? Promise.resolve(false)}
            />
          {/await}
        {/if}

        {#if attachments.length > 0}
          <div class="attachments">
            {#each attachments as attachment (attachment.id)}
              {@const url = absoluteUrl(attachment.url)}
              {@const kind = mediaKind(attachment)}
              {@const size = thumbSize(attachment)}
              {@const fileSaved = savedFiles.includes(attachment.id)}
              <div class="attachment-row">
              {#if url === null}
                <span class="file-card">
                  <span class="file-icon" aria-hidden="true"><Icon name="file" size={22} /></span>
                  <span class="file-text">
                    <span class="file-name">{attachment.filename}</span>
                    <span class="file-meta">Fichier indisponible</span>
                  </span>
                </span>
              {:else if kind === "image"}
                <a
                  class="image-attachment"
                  href={url}
                  target="_blank"
                  rel="noopener noreferrer"
                  title={attachment.filename}
                  aria-label={`Agrandir l'image ${attachment.filename}`}
                  data-testid="image-attachment"
                  onclick={(event) => void zoomAttachment(event, attachment)}
                >
                  <img
                    src={absoluteUrl(attachment.thumb_url) ?? url}
                    alt={attachment.filename}
                    width={size?.width}
                    height={size?.height}
                    loading="lazy"
                    onerror={() => void mediaFailed(attachment)}
                  />
                </a>
              {:else if kind === "audio" && attachment.duration_ms}
                {#await import("./VoiceNotePlayer.svelte") then player}
                  {@const VoiceNotePlayer = player.default}
                  <VoiceNotePlayer
                    {url}
                    durationMs={attachment.duration_ms}
                    waveform={attachment.waveform ?? null}
                    onerror={() => void mediaFailed(attachment)}
                  />
                {/await}
              {:else if kind === "audio"}
                <figure class="media">
                  <figcaption>
                    <span class="file-name">{attachment.filename}</span>
                    <span class="file-meta">{formatBytes(attachment.size_bytes)}</span>
                  </figcaption>
                  <audio
                    controls
                    preload="none"
                    src={url}
                    aria-label={`Lecture audio de ${attachment.filename}`}
                    onerror={() => void mediaFailed(attachment)}
                  ></audio>
                </figure>
              {:else if kind === "video"}
                <figure class="media">
                  <video
                    controls
                    preload="metadata"
                    src={url}
                    aria-label={`Lecture vidéo de ${attachment.filename}`}
                    onerror={() => void mediaFailed(attachment)}
                  >
                    <track kind="captions" />
                  </video>
                  <figcaption>
                    <span class="file-name">{attachment.filename}</span>
                    <span class="file-meta">{formatBytes(attachment.size_bytes)}</span>
                  </figcaption>
                </figure>
              {:else}
                <a
                  class="file-card"
                  href={url}
                  target="_blank"
                  rel="noopener noreferrer"
                  download={attachment.filename}
                  aria-label={`Télécharger ${attachment.filename}`}
                  onclick={(event) => void openAttachment(event, attachment)}
                >
                  <span class="file-icon" aria-hidden="true"><Icon name="file" size={22} /></span>
                  <span class="file-text">
                    <span class="file-name">{attachment.filename}</span>
                    <span class="file-meta">
                      {formatBytes(attachment.size_bytes)} · Télécharger
                    </span>
                  </span>
                </a>
              {/if}
              {#if onsave}
                <button
                  type="button"
                  class="icon-button save-file"
                  class:active={fileSaved}
                  title={fileSaved ? "Retirer des fichiers enregistrés" : "Enregistrer le fichier"}
                  aria-label={fileSaved
                    ? `Retirer ${attachment.filename} des fichiers enregistrés`
                    : `Enregistrer le fichier ${attachment.filename}`}
                  aria-pressed={fileSaved}
                  data-testid="save-file"
                  onclick={() => onsave?.(attachment.id)}
                >
                  <Icon name="bookmark" size={14} filled={fileSaved} />
                </button>
              {/if}
              </div>
            {/each}
          </div>
        {/if}

        {#if reactions.length > 0}
          <div class="reactions">
            {#each reactions as reaction (reaction.emoji)}
              {@const custom = customReaction(reaction.emoji)}
              <span class="reaction-wrap">
                <button
                  type="button"
                  class="reaction"
                  class:mine={reaction.me}
                  aria-pressed={reaction.me}
                  aria-label={`${reactionLabel(reaction.emoji)} ${reaction.count} réaction${reaction.count > 1 ? "s" : ""}`}
                  disabled={!canReact && !reaction.me}
                  onclick={() => react(reaction.emoji)}
                  onmouseenter={() => hoverReaction(reaction)}
                  onmouseleave={leaveReaction}
                  onfocus={() => hoverReaction(reaction)}
                  onblur={leaveReaction}
                >
                  {#if custom}
                    <img
                      class="reaction-emoji"
                      src={customImage(custom.id, custom.animated)}
                      alt=""
                      loading="lazy"
                    />
                  {:else}
                    <span aria-hidden="true">{reaction.emoji}</span>
                  {/if}
                  <span class="count">{reaction.count}</span>
                </button>
                {#if hovered === reaction.emoji}
                  <span class="reactors-tip" role="tooltip">{reactorsLabel(reaction)}</span>
                {/if}
              </span>
            {/each}
            {#if onreactors}
              <button
                type="button"
                class="reaction details"
                title="Voir qui a réagi"
                aria-label="Voir qui a réagi"
                aria-expanded={detailsOpen}
                onclick={() => (detailsOpen = !detailsOpen)}
              >
                <Icon name="more" size={16} />
              </button>
            {/if}
          </div>
          {#if detailsOpen && onreactors}
            <ul class="reactors" aria-label="Personnes ayant réagi">
              {#each reactions as reaction (reaction.emoji)}
                <li>
                  <span class="reactor-emoji" aria-hidden="true">{reactionLabel(reaction.emoji)}</span>
                  <span class="reactor-names">{reactorsLabel(reaction)}</span>
                </li>
              {/each}
            </ul>
          {/if}
        {/if}
      {/if}
    </div>
  </div>

  {#if hasToolbar && !editing && !selecting}
    <div class="toolbar" class:open={pickerOpen || confirmingDelete} role="toolbar" aria-label="Actions du message">
      {#if canReact}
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
          title={saved ? "Retirer des messages enregistrés" : "Enregistrer le message"}
          aria-label={saved ? "Retirer des messages enregistrés" : "Enregistrer le message"}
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
      {#if canSelect && onselectstart}
        <button
          type="button"
          title="Sélectionner des messages"
          aria-label="Sélectionner des messages"
          data-testid="select-messages"
          onclick={startSelection}
        >
          <Icon name="check-square" size={18} />
        </button>
      {/if}
      {#if canEdit}
        <button type="button" title="Modifier" aria-label="Modifier le message" onclick={startEdit}>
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
          {#each QUICK_EMOJIS as emoji (emoji)}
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
                <img class="picker-emoji" src={customImage(emoji.id, emoji.animated)} alt="" loading="lazy" />
              </button>
            {/each}
          {/each}
        </div>
      {/if}
    </div>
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
  .picker-emoji {
    width: 1.375rem;
    height: 1.375rem;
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
  .inline-code {
    padding: 1px 5px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-xs);
    background-color: var(--surface-inset);
    font-family: var(--font-mono);
    font-size: 0.875em;
  }
  .codeblock {
    position: relative;
    margin: 6px 0;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
  }
  .codeblock .language {
    position: absolute;
    top: 6px;
    right: 10px;
    color: var(--text-faint);
    font-family: var(--font-mono);
    font-size: 0.6875rem;
  }
  .codeblock pre {
    margin: 0;
    padding: 12px 14px;
    overflow-x: auto;
    font-family: var(--font-mono);
    font-size: 0.8125rem;
    line-height: 1.5;
    white-space: pre;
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
  .attachments {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-top: 6px;
  }

  .attachment-row {
    display: flex;
    gap: 4px;
    align-items: flex-start;
    box-sizing: border-box;
    width: 100%;
    min-width: 0;
  }

  .attachment-row > :global(*) {
    min-width: 0;
  }

  .save-file {
    flex: none;
    width: 28px;
    height: 28px;
    opacity: 0.55;
  }

  .attachment-row:hover .save-file,
  .save-file:focus-visible,
  .save-file.active {
    opacity: 1;
  }

  .save-file.active {
    color: var(--text-accent);
  }
  .image-attachment {
    display: block;
    border-radius: var(--radius-lg);
    cursor: zoom-in;
  }
  .image-attachment img {
    display: block;
    max-width: min(420px, 100%);
    max-height: 320px;
    height: auto;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    transition: box-shadow var(--transition);
  }
  .image-attachment:hover img {
    box-shadow: var(--shadow-md);
  }
  .media {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: min(440px, 100%);
    margin: 0;
    padding: 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
  }
  .media figcaption {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }
  .media audio {
    width: min(400px, 100%);
  }
  .media video {
    display: block;
    max-width: 100%;
    max-height: 320px;
    border-radius: var(--radius-md);
    background-color: var(--media-bg);
  }
  .file-card {
    display: flex;
    align-items: center;
    gap: 12px;
    max-width: min(440px, 100%);
    padding: 10px 14px 10px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
    color: inherit;
    text-decoration: none;
    transition:
      border-color var(--transition),
      background-color var(--transition);
  }
  a.file-card:hover {
    border-color: var(--brand);
    background-color: var(--bg-hover);
  }
  .file-icon {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.5rem;
    height: 2.5rem;
    border-radius: var(--radius-md);
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .file-text {
    display: flex;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .file-name {
    overflow: hidden;
    color: var(--text-link);
    font-size: 0.875rem;
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .file-meta {
    flex: none;
    color: var(--text-faint);
    font-size: 0.6875rem;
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
  .reaction.details[aria-expanded="true"] {
    border-color: var(--brand);
    color: var(--text-strong);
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
  .reactors {
    display: flex;
    flex-direction: column;
    gap: 4px;
    max-width: min(440px, 100%);
    margin: 6px 0 0;
    padding: 8px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary);
    font-size: 0.8125rem;
    list-style: none;
  }
  .reactors li {
    display: flex;
    gap: 8px;
  }
  .reactor-emoji {
    flex: none;
  }
  .reactor-names {
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .toolbar {
    position: absolute;
    top: -16px;
    right: 20px;
    z-index: 2;
    display: none;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--border-muted);
    border-radius: 10px;
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-md);
  }
  .message:hover .toolbar,
  .message:focus-within .toolbar,
  .toolbar.open {
    display: flex;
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
      color var(--transition);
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
  .editor {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-top: 4px;
  }
  .editor textarea {
    padding: 10px 12px;
    border: 1px solid var(--border-muted);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: inherit;
    font: inherit;
    font-size: 0.9375rem;
    line-height: 1.5;
    resize: vertical;
  }
  .editor textarea:focus-visible {
    border-color: var(--brand);
  }
  .editor-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .hint {
    color: var(--text-faint);
    font-size: 0.6875rem;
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
    .reply-context {
      margin-left: 54px;
    }
    .message.selecting .reply-context {
      max-width: calc(100% - 108px);
      margin-left: 108px;
    }
    .toolbar {
      right: 12px;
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
