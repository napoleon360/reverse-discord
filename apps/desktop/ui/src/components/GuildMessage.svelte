<script lang="ts">
  import { BULK_DELETE_MAX } from "../lib/api";
  import type { Id, Message } from "../lib/api";
  import { openContextMenu } from "../lib/contextMenu";
  import { plainExcerpt } from "../lib/markdown";
  import { layoutRoom, visibleAttachments } from "../lib/embeddedFiles";
  import { usableEmojis } from "../lib/emoji";
  import { accentColor, displayName } from "../lib/format";
  import { chatDecoration, memberCosmetics, nameLook, profileLook, shownCosmetics } from "../lib/cosmeticIds";
  import { appearance } from "../lib/appearance";
  import { profileFrozen } from "../lib/profileMotion";
  import { reminderModal, threadPanel } from "../lib/panels";
  import { ADD_REACTIONS, MANAGE_MESSAGES, SEND_MESSAGES, grants } from "../lib/permissions";
  import { beginSelection, selection, toggleSelected } from "../lib/selection";
  import {
    app,
    editableContent,
    findUser,
    hushed,
    jumpToMessage,
    authorBadge,
    launcherOf,
    lookupUser,
    memberColor,
    mentionContext,
    messageExcerpt,
    openChannelLink,
    openProfile,
    pendingReminder,
    openReport,
    savedKey,
    setReplyTarget,
    settleEditRequest,
    timeoutEnd,
    toggleReaction,
  } from "../lib/store";
  import Icon from "./StartIcon.svelte";
  import IgnoredMessage from "./IgnoredMessage.svelte";
  import RichMessage from "./RichMessage.svelte";

  type Reactors = { count: number; names: string[] };
  type MessageKit = typeof import("../lib/messageActions");

  function withActions<T>(step: (kit: MessageKit) => Promise<T>, offline: T): Promise<T> {
    return import("../lib/messageActions").then(step).catch(() => {
      app.update((state) => ({ ...state, error: "Action indisponible hors ligne : reconnectez-vous puis réessayez." }));
      return offline;
    });
  }

  type Props = {
    message: Message;
    interactive?: boolean;
    highlighted?: boolean;
    onreact?: (emoji: string, burst: boolean) => void;
    onreactors?: (emoji: string, burst: boolean) => Promise<Reactors | null>;
    onrefresh?: () => Promise<boolean>;
  };

  let { message, interactive = true, highlighted = false, onreact, onreactors, onrefresh }: Props = $props();

  const author = $derived(findUser($app, message.author_id));
  const ignored = $derived(hushed($app, message));
  const profile = $derived($app.memberProfiles[message.author_id] ?? null);
  const reactionEmojis = $derived(usableEmojis($app.emojis, $app.guilds, $app.activeGuildId));
  $effect(() => {
    if (
      author === null &&
      message.app?.webhook_id === undefined &&
      message.app?.automation_id === undefined &&
      message.app?.follow_id === undefined
    ) {
      lookupUser(message.author_id);
    }
  });
  const badge = $derived(authorBadge($app, message));
  const layout = $derived(message.app?.layout ?? []);
  const savedFiles = $derived(
    (message.attachments ?? []).filter((file) => savedKey($app, message.id, file.id) !== null).map((file) => file.id),
  );
  const onsave = $derived(
    interactive
      ? (attachmentId: Id | null) =>
          void import("../lib/collections").then((loaded) =>
            loaded.toggleSaved({ channelId: message.channel_id }, message.id, attachmentId),
          )
      : undefined,
  );
  const renew = $derived(onrefresh ?? (() => withActions((kit) => kit.refreshAttachments(message.id), false)));
  const own = $derived($app.user?.id === message.author_id);
  const mayErase = $derived(own || ($app.user !== null && launcherOf(message) === $app.user.id));
  const worn = $derived(message.app === undefined ? memberCosmetics(author?.cosmetics, profile) : undefined);
  const decoration = $derived(
    worn === undefined ? null : chatDecoration(worn, $profileLook, own, $profileFrozen),
  );
  const roleColor = $derived(memberColor($app, message.author_id));
  const visible = $derived(shownCosmetics(worn, $profileLook, own));
  const look = $derived(nameLook(visible, $appearance.theme, roleColor !== null));
  const silenced = $derived($app.user !== null && timeoutEnd($app, $app.user.id) !== null);
  const granted = $derived(
    message.channel_id === $app.activeChannelId && !silenced ? $app.channelPermissions : 0,
  );
  const canModerate = $derived(
    message.channel_id === $app.activeChannelId && grants($app.channelPermissions, MANAGE_MESSAGES),
  );
  const publishable = $derived(
    interactive &&
      message.crossposted !== true &&
      message.app === undefined &&
      message.thread_id === undefined &&
      (canModerate || (own && grants(granted, SEND_MESSAGES))) &&
      $app.channels.some((entry) => entry.id === message.channel_id && entry.is_announcement === true),
  );

  function publish(): void {
    void import("../lib/channelTools").then((tools) => tools.publishMessage(message.channel_id, message.id));
  }
  const selecting = $derived(
    interactive && canModerate && $selection.channelId === message.channel_id,
  );
  const selected = $derived(selecting && $selection.ids.includes(message.id));
  const reportedRoom = $derived(
    message.automod === undefined ? undefined : $app.channels.find((entry) => entry.id === message.automod?.channel_id)?.kind,
  );
  const adult = $derived($app.channels.some((entry) => entry.id === message.channel_id && entry.nsfw === true));
  const replyTarget = $derived(
    message.reply_to === null
      ? null
      : ($app.messages.find((entry) => entry.id === message.reply_to) ?? null),
  );
  const reply = $derived(
    replyTarget === null
      ? null
      : {
          author: replyTarget.app?.author_name ?? displayName(findUser($app, replyTarget.author_id), replyTarget.author_id),
          content: messageExcerpt($app, replyTarget),
          badge: authorBadge($app, replyTarget),
        },
  );

  const pinged = $derived(
    replyTarget !== null &&
      replyTarget.author_id === $app.user?.id &&
      (message.mentions ?? []).some((user) => user.id === $app.user?.id),
  );
  const replyPinged = $derived(
    replyTarget !== null && (message.mentions ?? []).some((user) => user.id === replyTarget.author_id),
  );

  function jumpToReply(): void {
    if (replyTarget !== null) {
      void jumpToMessage(replyTarget.channel_id, replyTarget.id);
    }
  }

  function openReported(): void {
    const alert = message.automod;
    if (alert?.message_id !== undefined) {
      void jumpToMessage(alert.channel_id, alert.message_id);
    }
  }

  function report(): void {
    const guildId = $app.activeGuildId;
    if (guildId !== null) {
      openReport({
        kind: "message",
        guildId,
        channelId: message.channel_id,
        messageId: message.id,
        authorId: message.author_id,
      });
    }
  }
</script>

{#snippet appParts()}
  {#await import("./AppMessageParts.svelte")}
    <div aria-hidden="true" style:height={`${layoutRoom(layout)}px`}></div>
  {:then loaded}
    <loaded.default {message} {adult} {savedFiles} {onsave} onrefresh={renew} />
  {:catch}
    {#if layout.length > 0}<p>{plainExcerpt(message.content, 4_000)}</p>{/if}
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Contenu de l'application indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{/snippet}

{#snippet usedBy()}
  {#await import("./InteractionCaption.svelte") then loaded}
    <loaded.default {message} />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{/snippet}

{#snippet whole()}
  <RichMessage
    id={message.id}
    veiled={message.spoiler === true}
    content={layout.length > 0 ? "" : message.content}
    edited={message.edited}
    pinned={message.pinned === true}
    reactions={message.reactions ?? []}
    attachments={visibleAttachments(message.attachments ?? [], message.app?.embeds, layout)}
    authorId={message.app === undefined || author?.bot === true ? message.author_id : null}
    {adult}
    authorName={message.app?.author_name ?? profile?.nick ?? displayName(author, message.author_id)}
    authorColor={roleColor}
    nameLook={look}
    tag={visible?.tag ?? null}
    avatarUrl={message.app?.author_avatar_url ?? profile?.avatar_url ?? author?.avatar_url ?? null}
    {decoration}
    {badge}
    lead={launcherOf(message) === null ? undefined : usedBy}
    extra={message.app === undefined ? undefined : appParts}
    officialBot={author?.official === true}
    {reactionEmojis}
    accent={accentColor(message.author_id)}
    context={mentionContext($app, message)}
    {reply}
    replyMissing={message.reply_to !== null && replyTarget === null}
    {highlighted}
    {pinged}
    {replyPinged}
    stickers={message.stickers ?? []}
    forwarded={message.forwarded ?? null}
    place={interactive ? { channelId: message.channel_id } : null}
    {canModerate}
    canReact={grants(granted, ADD_REACTIONS)}
    canReply={interactive && grants(granted, SEND_MESSAGES)}
    canPin={canModerate}
    canEdit={interactive && own}
    canDelete={interactive && (mayErase || canModerate)}
    canReport={interactive && !mayErase && $app.activeGuildId !== null}
    canSelect={interactive && canModerate}
    {selecting}
    {selected}
    selectLocked={$selection.ids.length >= BULK_DELETE_MAX}
    onselectstart={() => beginSelection(message.channel_id, message.id)}
    onselecttoggle={() => toggleSelected(message.id)}
    onreport={report}
    onpublish={publishable ? publish : undefined}
    onreact={onreact ?? ((emoji, burst) => void toggleReaction(message.id, emoji, burst))}
    superGuildId={$app.activeGuildId}
    onreply={() => setReplyTarget(message)}
    onpin={() => void withActions((kit) => kit.togglePin(message.id), undefined)}
    onedit={(content) => withActions((kit) => kit.reviseMessage(message.id, content), false)}
    ondraft={() => editableContent($app, message)}
    ondelete={() => void withActions((kit) => kit.removeMessage(message.id), false)}
    onauthor={(event) => openProfile(message.author_id, event.clientX, event.clientY, undefined, event.currentTarget as Element | null)}
    oncontext={interactive
      ? (event) => openContextMenu(event, { kind: "message", messageId: message.id, dm: false })
      : undefined}
    onauthorcontext={interactive
      ? (event) => openContextMenu(event, { kind: "member", userId: message.author_id })
      : undefined}
    onjumpreply={jumpToReply}
    onreactors={onreactors ?? ((emoji, burst) => withActions((kit) => kit.fetchReactors(message.id, emoji, burst), null))}
    onrefresh={renew}
    onchannel={(channelId) => void openChannelLink(channelId)}
    onmention={(userId, event) => openProfile(userId, event.clientX, event.clientY, undefined, event.target as Element | null)}
    editSignal={interactive && $app.editRequest?.messageId === message.id ? $app.editRequest.nonce : 0}
    oneditstart={settleEditRequest}
    poll={message.poll ?? null}
    embeds={message.embeds}
    embedsSuppressed={message.embeds_suppressed === true}
    linkPreviews={$app.showEmbeds}
    onsuppress={interactive && (own || canModerate) ? () => void withActions((kit) => kit.hideEmbeds(message.id), false) : undefined}
    canVote={interactive}
    onvote={(answerIds: number[]) =>
      import("../lib/collections").then((loaded) =>
        loaded.castVote({ kind: "channel", channelId: message.channel_id }, message.id, answerIds),
      )}
    saved={savedKey($app, message.id, null) !== null}
    {savedFiles}
    {onsave}
    silent={message.silent === true}
    expiresAt={message.expires_at ?? null}
    reminderAt={pendingReminder($app, message.id)}
    onremind={interactive && message.thread_id === undefined
      ? () =>
          reminderModal.set({
            kind: "channel",
            guildId: $app.activeGuildId,
            channelId: message.channel_id,
            messageId: message.id,
          })
      : undefined}
  />
{/snippet}

{#if message.automod !== undefined}
  {#await import("./AutomodAlertCard.svelte") then loaded}
    <loaded.default
      alert={message.automod}
      content={message.content}
      authorName={profile?.nick ?? displayName(author, message.author_id)}
      place={{ channelId: message.channel_id, messageId: message.id }}
      reviews={interactive && canModerate}
      onopen={interactive && (reportedRoom === "text" || reportedRoom === "voice") ? openReported : undefined}
      veiled={message.spoiler === true}
    />
  {:catch}
    <span class="sr-only">Module indisponible hors ligne.</span>
  {/await}
{:else if ignored}
  <IgnoredMessage>{@render whole()}</IgnoredMessage>
{:else}
  {@render whole()}
{/if}
{#if interactive && message.thread !== undefined}
  {@const thread = message.thread}
  <button
    type="button"
    class="thread"
    data-testid="thread-indicator"
    onclick={() =>
      threadPanel.set({ channelId: message.channel_id, threadId: thread.id, starterId: null })}
  >
    <Icon name="thread" size={14} />
    <span class="name">{thread.name}</span>
    <span class="count">
      {thread.message_count} réponse{thread.message_count > 1 ? "s" : ""}
    </span>
  </button>
{/if}

<style>
  .thread {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: calc(100% - 96px);
    margin: 0 20px 6px 72px;
    padding: 4px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font-size: 0.75rem;
    cursor: pointer;
  }
  .thread:hover {
    border-color: var(--border-strong);
    color: var(--text-strong);
  }
  .name {
    overflow: hidden;
    color: var(--text-strong);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .count {
    flex: none;
    color: var(--text-accent);
    font-weight: 600;
  }
  @media (max-width: 767px) {
    .thread {
      max-width: calc(100% - 76px);
      margin-left: 64px;
    }
  }
</style>
