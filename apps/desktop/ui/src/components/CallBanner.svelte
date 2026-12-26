<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { accentColor, avatarPicture, displayName, initials } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import { app, findUser, selectDm } from "../lib/store";
  import { declineDmCall } from "../lib/lateActions";
  import { callSealed } from "../lib/callSeal";
  import { ringtoneAudible } from "../lib/voiceActions";
  import type { DmCallState } from "../lib/store";
  import { voiceJoining } from "../lib/voiceDock";
  import { joinCall } from "../lib/stageActions";
  import Icon from "./Icon.svelte";

  type Props = { call: DmCallState; title: string; floating?: boolean };

  let { call, title, floating = false }: Props = $props();

  let dialog = $state<HTMLDivElement | null>(null);

  const selfId = $derived($app.user?.id ?? null);
  const ringing = $derived(selfId !== null && call.ringing.includes(selfId));
  const caller = $derived(findUser($app, call.callerId));
  const callerName = $derived(displayName(caller, call.callerId));
  const portrait = $derived(avatarPicture(caller?.avatar_url, { motion: $motion, always: true }));
  const filming = $derived(
    call.participants.some((member) => member.userId === call.callerId && member.video),
  );
  const count = $derived(call.participants.length);
  const audible = $derived(ringtoneAudible($app, call.dmId));
  const busy = $derived($voiceJoining !== null);
  const sealing = $derived(callSealed($app, call.dmId) ? "chiffré (expérimental)" : "non chiffré");
  const headingId = $derived(`call-heading-${call.dmId}`);
  const noteId = $derived(`call-note-${call.dmId}`);
  const headline = $derived(
    ringing
      ? filming
        ? `${callerName} vous appelle en vidéo`
        : `${callerName} vous appelle`
      : `Appel en cours avec ${title}`,
  );
  const note = $derived.by((): string => {
    if (!ringing) {
      return `${count} participant${count > 1 ? "s" : ""} connecté${count > 1 ? "s" : ""} · ${sealing}`;
    }
    const origin = floating ? `Conversation : ${title}` : "Appel entrant";
    return audible ? `${origin} · ${sealing}` : `${origin} · ${sealing} · sonnerie coupée`;
  });

  async function answer(video: boolean): Promise<void> {
    const dmId = call.dmId;
    if (floating) {
      await selectDm(dmId);
    }
    await joinCall(dmId, video);
  }

  function ignore(): void {
    void declineDmCall(call.dmId);
  }

  function onKey(event: KeyboardEvent): void {
    if (floating && event.key === "Escape" && !event.defaultPrevented) {
      event.preventDefault();
      ignore();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet content()}
  <span
    class="face"
    class:ringing
    aria-hidden="true"
    style:background={portrait === null ? accentColor(call.callerId) : undefined}
  >
    {#if portrait}
      <img src={portrait} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {:else}
      {initials(callerName)}
    {/if}
  </span>
  <span class="text">
    <strong class="headline" id={headingId}>{headline}</strong>
    <span class="note" id={noteId}>
      {#if ringing && !audible}
        <Icon name="bell-off" size={12} />
      {/if}
      {note}
    </span>
  </span>
  <span class="actions">
    <button
      type="button"
      class="button-primary answer"
      data-testid="call-join"
      disabled={busy}
      onclick={() => void answer(false)}
    >
      <Icon name="phone" size={16} />
      <span>Rejoindre l'appel</span>
    </button>
    <button
      type="button"
      class="button-quiet video"
      data-testid="call-join-video"
      disabled={busy}
      onclick={() => void answer(true)}
    >
      <Icon name="camera" size={16} />
      <span>Rejoindre en vidéo</span>
    </button>
    {#if ringing}
      <button type="button" class="button-quiet ignore" data-testid="call-ignore" onclick={ignore}>
        <Icon name="phone-off" size={16} />
        <span>Ignorer</span>
      </button>
    {/if}
  </span>
{/snippet}

{#if floating}
  <div
    class="incoming ui-glass"
    role="dialog"
    aria-modal="true"
    aria-labelledby={headingId}
    aria-describedby={noteId}
    tabindex="-1"
    data-testid="incoming-call"
    data-dm-id={call.dmId}
    bind:this={dialog}
    use:focusTrap={{ initial: () => dialog }}
  >
    {@render content()}
  </div>
{:else}
  <section
    class="banner"
    class:ringing
    aria-labelledby={headingId}
    data-testid="call-banner"
    data-dm-id={call.dmId}
    data-ringing={ringing ? "true" : "false"}
  >
    {@render content()}
  </section>
{/if}

<style>
  .incoming {
    position: fixed;
    top: 16px;
    right: 16px;
    z-index: var(--z-toast);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    box-sizing: border-box;
    width: min(420px, calc(100vw - 32px));
    padding: 14px 16px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-lg);
    box-shadow: var(--shadow-lg);
  }
  .banner {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px;
    margin: 8px 12px 0;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
    box-shadow: var(--shadow-sm);
  }
  .banner.ringing {
    border-color: var(--emerald);
  }
  .face {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.75rem;
    height: 2.75rem;
    overflow: hidden;
    border-radius: 50%;
    color: var(--text-on-accent);
    font-size: 0.875rem;
    font-weight: 700;
    box-shadow: 0 0 0 2px transparent;
  }
  .face.ringing {
    animation: ring 1.6s var(--ease) infinite;
  }
  .face img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .text {
    display: flex;
    flex: 1 1 160px;
    flex-direction: column;
    gap: 3px;
    min-width: 0;
  }
  .headline {
    overflow: hidden;
    color: var(--text-strong);
    font-size: 0.9375rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .note {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .actions button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .incoming .actions {
    flex: 1 1 100%;
    justify-content: flex-end;
  }
  .ignore:hover:not(:disabled) {
    border-color: var(--danger);
    color: var(--text-danger);
  }
  button:disabled {
    opacity: 0.45;
    cursor: default;
  }
  @keyframes ring {
    0%,
    100% {
      box-shadow: 0 0 0 2px var(--emerald);
    }
    50% {
      box-shadow: 0 0 0 6px transparent;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .face.ringing {
      animation: none;
      box-shadow: 0 0 0 2px var(--emerald);
    }
  }
  @media (max-width: 767px) {
    .incoming {
      top: 8px;
      right: 8px;
      left: 8px;
      width: auto;
    }
    .banner {
      margin: 6px 8px 0;
    }
    .actions button {
      min-height: 44px;
    }
  }
</style>
