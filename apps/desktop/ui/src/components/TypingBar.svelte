<script lang="ts">
  import type { Id } from "../lib/api";
  import { displayName } from "../lib/format";
  import { typingStyle } from "../lib/identityPrefs";
  import { app, findUser, typingUsers } from "../lib/store";

  type Props = { conversationId: Id | null };

  let { conversationId }: Props = $props();

  const names = $derived(
    typingUsers($app, conversationId).map((userId) =>
      displayName(findUser($app, userId), userId),
    ),
  );
  const label = $derived.by((): string => {
    if (names.length === 0) {
      return "";
    }
    if (names.length === 1) {
      return `${names[0]} est en train d'écrire…`;
    }
    if (names.length === 2) {
      return `${names[0]} et ${names[1]} sont en train d'écrire…`;
    }
    return "Plusieurs personnes sont en train d'écrire…";
  });
</script>

<p class="typing" aria-live="polite">
  {#if label !== ""}
    <span class="dots" data-style={$typingStyle} data-testid="typing-indicator" aria-hidden="true">
      {#if $typingStyle === "keyboard"}
        <span></span><span></span><span></span><span></span>
      {:else if $typingStyle === "bar"}
        <span></span>
      {:else}
        <span></span><span></span><span></span>
      {/if}
    </span>
    <span class="label">{label}</span>
  {/if}
</p>

<style>
  .typing {
    display: flex;
    flex: none;
    align-items: center;
    gap: 6px;
    height: 22px;
    margin: 0;
    padding: 0 22px;
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.75rem;
    white-space: nowrap;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .dots {
    display: inline-flex;
    gap: 3px;
  }
  .dots span {
    width: 5px;
    height: 5px;
    border-radius: 50%;
    background-color: var(--text-accent);
    animation: pulse 1.2s infinite ease-in-out;
  }
  .dots span:nth-child(2) {
    animation-delay: 0.2s;
  }
  .dots span:nth-child(3) {
    animation-delay: 0.4s;
  }
  .dots span:nth-child(4) {
    animation-delay: 0.6s;
  }
  .dots[data-style="wave"] {
    align-items: flex-end;
    height: 10px;
  }
  .dots[data-style="wave"] span {
    animation-name: wave;
  }
  .dots[data-style="bar"] span {
    position: relative;
    width: 22px;
    height: 4px;
    overflow: hidden;
    border-radius: 2px;
    background-color: var(--rcord-bg-selected-strong);
    animation: none;
  }
  .dots[data-style="bar"] span::after {
    position: absolute;
    inset: 0 auto 0 0;
    width: 8px;
    border-radius: 2px;
    background-color: var(--text-accent);
    animation: slide 1.1s infinite ease-in-out alternate;
    content: "";
  }
  .dots[data-style="keyboard"] {
    gap: 2px;
    padding: 2px;
    border: 1px solid var(--text-muted);
    border-radius: 3px;
  }
  .dots[data-style="keyboard"] span {
    width: 4px;
    height: 3px;
    border-radius: 1px;
    animation-name: key;
    animation-duration: 0.9s;
  }
  @keyframes wave {
    0%,
    60%,
    100% {
      transform: translateY(0);
    }
    30% {
      transform: translateY(-4px);
    }
  }
  @keyframes slide {
    from {
      transform: translateX(0);
    }
    to {
      transform: translateX(14px);
    }
  }
  @keyframes key {
    0%,
    100% {
      opacity: 0.35;
    }
    50% {
      opacity: 1;
    }
  }
  @keyframes pulse {
    0%,
    80%,
    100% {
      opacity: 0.3;
      transform: scale(0.8);
    }
    40% {
      opacity: 1;
      transform: scale(1);
    }
  }
</style>
