<script lang="ts">
  import { BULK_DELETE_MAX } from "../lib/api";
  import type { Id, Message } from "../lib/api";
  import { openContextMenu } from "../lib/contextMenu";
  import { usableEmojis } from "../lib/emoji";
  import { accentColor, displayName } from "../lib/format";
  import { ADD_REACTIONS, MANAGE_MESSAGES, SEND_MESSAGES, grants } from "../lib/permissions";
  import { beginSelection, selection, toggleSelected } from "../lib/selection";
  import {
    app,
    editableContent,
    fetchReactors,
    findUser,
    hideEmbeds,
    jumpToMessage,
    lookupUser,
    memberColor,
    mentionContext,
    messageExcerpt,
    openChannelLink,
    openProfile,
    openReport,
    refreshAttachments,
    removeMessage,
    reviseMessage,
    savedKey,
    setReplyTarget,
    settleEditRequest,
    timeoutEnd,
    togglePin,
    toggleReaction,
  } from "../lib/store";
  import RichMessage from "./RichMessage.svelte";

  type Props = {
    message: Message;
    interactive?: boolean;
    highlighted?: boolean;
  };

  let { message, interactive = true, highlighted = false }: Props = $props();

  const author = $derived(findUser($app, message.author_id));
  const profile = $derived($app.memberProfiles[message.author_id] ?? null);
  const reactionEmojis = $derived(usableEmojis($app.emojis, $app.guilds, $app.activeGuildId));
  $effect(() => {
    if (author === null) {
      lookupUser(message.author_id);
    }
  });
  const own = $derived($app.user?.id === message.author_id);
  const silenced = $derived($app.user !== null && timeoutEnd($app, $app.user.id) !== null);
  const granted = $derived(
    message.channel_id === $app.activeChannelId && !silenced ? $app.channelPermissions : 0,
  );
  const canModerate = $derived(
    message.channel_id === $app.activeChannelId && grants($app.channelPermissions, MANAGE_MESSAGES),
  );
  const selecting = $derived(
    interactive && canModerate && $selection.channelId === message.channel_id,
  );
  const selected = $derived(selecting && $selection.ids.includes(message.id));
  const replyTarget = $derived(
    message.reply_to === null
      ? null
      : ($app.messages.find((entry) => entry.id === message.reply_to) ?? null),
  );
  const reply = $derived(
    replyTarget === null
      ? null
      : {
          author: displayName(findUser($app, replyTarget.author_id), replyTarget.author_id),
          content: messageExcerpt($app, replyTarget),
        },
  );

  function jumpToReply(): void {
    if (replyTarget !== null) {
      void jumpToMessage(replyTarget.channel_id, replyTarget.id);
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

<RichMessage
  id={message.id}
  content={message.content}
  edited={message.edited}
  pinned={message.pinned === true}
  reactions={message.reactions ?? []}
  attachments={message.attachments ?? []}
  authorName={profile?.nick ?? displayName(author, message.author_id)}
  authorColor={memberColor($app, message.author_id)}
  avatarUrl={profile?.avatar_url ?? author?.avatar_url ?? null}
  {reactionEmojis}
  accent={accentColor(message.author_id)}
  context={mentionContext($app, message)}
  {reply}
  replyMissing={message.reply_to !== null && replyTarget === null}
  {highlighted}
  canReact={grants(granted, ADD_REACTIONS)}
  canReply={interactive && grants(granted, SEND_MESSAGES)}
  canPin={canModerate}
  canEdit={interactive && own}
  canDelete={interactive && (own || canModerate)}
  canReport={interactive && !own && $app.activeGuildId !== null}
  canSelect={interactive && canModerate}
  {selecting}
  {selected}
  selectLocked={$selection.ids.length >= BULK_DELETE_MAX}
  onselectstart={() => beginSelection(message.channel_id, message.id)}
  onselecttoggle={() => toggleSelected(message.id)}
  onreport={report}
  onreact={(emoji) => void toggleReaction(message.id, emoji)}
  onreply={() => setReplyTarget(message)}
  onpin={() => void togglePin(message.id)}
  onedit={(content) => reviseMessage(message.id, content)}
  ondraft={() => editableContent($app, message)}
  ondelete={() => void removeMessage(message.id)}
  onauthor={(event) => openProfile(message.author_id, event.clientX, event.clientY)}
  oncontext={interactive
    ? (event) => openContextMenu(event, { kind: "message", messageId: message.id, dm: false })
    : undefined}
  onauthorcontext={interactive
    ? (event) => openContextMenu(event, { kind: "member", userId: message.author_id })
    : undefined}
  onjumpreply={jumpToReply}
  onreactors={(emoji) => fetchReactors(message.id, emoji)}
  onrefresh={() => refreshAttachments(message.id)}
  onchannel={(channelId) => void openChannelLink(channelId)}
  onmention={(userId, event) => openProfile(userId, event.clientX, event.clientY)}
  editSignal={interactive && $app.editRequest?.messageId === message.id ? $app.editRequest.nonce : 0}
  oneditstart={settleEditRequest}
  poll={message.poll ?? null}
  embeds={message.embeds}
  embedsSuppressed={message.embeds_suppressed === true}
  linkPreviews={$app.showEmbeds}
  onsuppress={interactive && (own || canModerate) ? () => void hideEmbeds(message.id) : undefined}
  canVote={interactive}
  onvote={(answerIds: number[]) =>
    import("../lib/collections").then((loaded) =>
      loaded.castVote({ kind: "channel", channelId: message.channel_id }, message.id, answerIds),
    )}
  saved={savedKey($app, message.id, null) !== null}
  savedFiles={(message.attachments ?? [])
    .filter((file) => savedKey($app, message.id, file.id) !== null)
    .map((file) => file.id)}
  onsave={interactive
    ? (attachmentId: Id | null) =>
        void import("../lib/collections").then((loaded) =>
          loaded.toggleSaved({ channelId: message.channel_id }, message.id, attachmentId),
        )
    : undefined}
/>
