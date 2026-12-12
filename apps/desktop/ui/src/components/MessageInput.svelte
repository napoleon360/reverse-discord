<script lang="ts">
  import { activityLauncher, composerPlace } from "../lib/activityState";
  import type { PollDraft, SendOptions, UploadTarget } from "../lib/api";
  import { ATTACH_FILES, SEND_MESSAGES, grants } from "../lib/permissions";
  import { slowmodeHeld, slowmodeLeft } from "../lib/slowmode";
  import {
    app,
    editLastMessage,
    explainSlowmodeHold,
    mentionDirectory,
    notifyTyping,
    postMessage,
    postPoll,
    setReplyTarget,
    slowmodeOf,
    timeoutEnd,
  } from "../lib/store";
  import Composer from "./Composer.svelte";

  const channel = $derived(
    $app.channels.find((entry) => entry.id === $app.activeChannelId) ?? null,
  );
  const silencedUntil = $derived($app.user === null ? null : timeoutEnd($app, $app.user.id));
  const allowed = $derived(
    grants($app.channelPermissions, SEND_MESSAGES) && silencedUntil === null,
  );
  const replyTo = $derived($app.replyTo);
  const slowmode = $derived(channel?.slowmode_secs ?? 0);
  const uploadTarget = $derived<UploadTarget | null>(
    channel === null ? null : { channelId: channel.id },
  );
  const placeholder = $derived(
    channel === null
      ? "Sélectionnez un salon"
      : silencedUntil !== null
        ? "Vous êtes exclu temporairement de ce serveur"
        : allowed
          ? `Envoyer un message dans #${channel.name}`
          : "Vous n'avez pas la permission d'écrire dans ce salon",
  );
</script>

<div class="input">
  {#if silencedUntil !== null}
    {#await import("./TimeoutBanner.svelte") then loaded}
      <loaded.default until={silencedUntil} />
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/if}
  {#if replyTo}
    {#await import("./ReplyBanner.svelte") then banner}
      <banner.default message={replyTo} ondismiss={() => setReplyTarget(null)} />
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/if}
  <Composer
    {placeholder}
    disabled={channel === null || !allowed}
    directory={mentionDirectory($app)}
    {uploadTarget}
    canAttach={grants($app.channelPermissions, ATTACH_FILES)}
    onsend={(content: string, attachmentIds?: string[], options?: SendOptions) => {
      if (channel !== null && slowmodeHeld(channel.id)) {
        explainSlowmodeHold(channel.id, slowmodeLeft(channel.id));
        return Promise.resolve(false);
      }
      return postMessage(content, attachmentIds, options);
    }}
    onpoll={(draft: PollDraft) =>
      channel === null ? Promise.resolve(false) : postPoll({ kind: "channel", channelId: channel.id }, draft)}
    onactivity={channel === null
      ? undefined
      : () => activityLauncher.set(composerPlace($app, channel.id, channel.guild_id, `#${channel.name}`))}
    ontyping={notifyTyping}
    onedit={() => editLastMessage("channel")}
    dropTarget
    dropPlace={channel === null ? null : `#${channel.name}`}
    onsticker={(stickerId: string) =>
      channel === null
        ? Promise.resolve(false)
        : import("../lib/chatActions").then(async (kit) => {
            const issue = await kit.sendSticker({ channelId: channel.id }, stickerId);
            if (issue !== null) {
              app.update((state) => ({ ...state, error: issue }));
            }
            return issue === null;
          })}
    commandGuild={channel?.guild_id ?? null}
    commandChannel={channel?.id ?? null}
    onschedule={(content: string, attachmentIds: string[], options: SendOptions, sendAt: number) =>
      import("../lib/scheduled")
        .then((kit) => kit.scheduleDraft("channel", content, attachmentIds, options, sendAt))
        .catch(() => "Programmation indisponible hors ligne : reconnectez-vous puis réessayez.")}
    schedulePlace={channel === null || !allowed ? null : { id: channel.id, label: `#${channel.name}` }}
  />
  {#if channel !== null && slowmode > 0 && allowed}
    {#await import("./SlowmodeNotice.svelte") then loaded}
      {@const SlowmodeNotice = loaded.default}
      <SlowmodeNotice
        channelId={channel.id}
        seconds={slowmode}
        exempt={slowmodeOf($app, channel.id) === 0}
      />
    {:catch}
      <span class="sr-only">Module indisponible hors ligne.</span>
    {/await}
  {/if}
</div>

<style>
  .input {
    display: flex;
    flex-direction: column;
  }
</style>
