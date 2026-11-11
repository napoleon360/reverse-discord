<script lang="ts">
  import type { Message } from "../lib/api";
  import { accentColor, displayName } from "../lib/format";
  import { ADD_REACTIONS, MANAGE_MESSAGES, SEND_MESSAGES, grants } from "../lib/permissions";
  import {
    app,
    findUser,
    jumpToMessage,
    memberColor,
    mentionableNames,
    openProfile,
    removeMessage,
    reviseMessage,
    setReplyTarget,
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
  const own = $derived($app.user?.id === message.author_id);
  const granted = $derived(
    message.channel_id === $app.activeChannelId ? $app.channelPermissions : 0,
  );
  const canModerate = $derived(grants(granted, MANAGE_MESSAGES));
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
          content: replyTarget.content,
        },
  );

  function jumpToReply(): void {
    if (replyTarget !== null) {
      void jumpToMessage(replyTarget.channel_id, replyTarget.id);
    }
  }
</script>

<RichMessage
  id={message.id}
  content={message.content}
  edited={message.edited}
  pinned={message.pinned === true}
  reactions={message.reactions ?? []}
  authorName={displayName(author, message.author_id)}
  authorColor={memberColor($app, message.author_id)}
  avatarUrl={author?.avatar_url ?? null}
  accent={accentColor(message.author_id)}
  mentionable={mentionableNames($app)}
  selfName={$app.user?.username ?? null}
  {reply}
  replyMissing={message.reply_to !== null && replyTarget === null}
  {highlighted}
  canReact={grants(granted, ADD_REACTIONS)}
  canReply={interactive && grants(granted, SEND_MESSAGES)}
  canPin={canModerate}
  canEdit={interactive && own}
  canDelete={interactive && (own || canModerate)}
  onreact={(emoji) => void toggleReaction(message.id, emoji)}
  onreply={() => setReplyTarget(message)}
  onpin={() => void togglePin(message.id)}
  onedit={(content) => reviseMessage(message.id, content)}
  ondelete={() => void removeMessage(message.id)}
  onauthor={(event) => openProfile(message.author_id, event.clientX, event.clientY)}
  onjumpreply={jumpToReply}
/>
