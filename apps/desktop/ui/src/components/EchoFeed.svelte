<script lang="ts">
  import { ECHO_NAME, durationLabel, echoSegments } from "../lib/companion";
  import type { EchoMessage } from "../lib/companion";
  import { echoFeed } from "../lib/echoFeed";
  import { dismissEcho, runAction } from "../lib/echoRun";
  import { openFullProfile } from "../lib/profileModal";
  import Icon from "./Icon.svelte";

  type Props = { conversationKey: string };

  let { conversationKey }: Props = $props();

  const messages = $derived($echoFeed[conversationKey] ?? []);
  let now = $state(Date.now());
  let copied = $state<string | null>(null);
  const ticking = $derived(messages.some((message) => message.until !== null && message.until > now));

  $effect(() => {
    if (!ticking) {
      return;
    }
    const timer = setInterval(() => {
      now = Date.now();
    }, 1000);
    return () => clearInterval(timer);
  });

  function clock(at: number): string {
    return new Date(at).toLocaleTimeString("fr-FR", { hour: "2-digit", minute: "2-digit" });
  }

  async function act(message: EchoMessage): Promise<void> {
    if (message.action === null) {
      return;
    }
    if (message.action.kind === "copy-report") {
      try {
        await navigator.clipboard.writeText(message.report ?? "");
        copied = message.id;
      } catch {
        copied = null;
      }
      return;
    }
    runAction(message.action.kind);
  }
</script>

{#each messages as message (message.id)}
  <article
    class="echo"
    data-tone={message.tone}
    data-testid="echo-message"
    data-echo-command={message.command ?? ""}
    aria-label={`Message éphémère de ${ECHO_NAME} : ${message.title}`}
  >
    <img class="avatar" src="/brand/echo.svg" alt="" width="40" height="40" />
    <div class="body">
      <header>
        <button type="button" class="name" data-testid="echo-profile" onclick={() => openFullProfile("echo")}>{ECHO_NAME}</button>
        <span class="companion" data-testid="echo-badge">COMPAGNON</span>
        <time>{clock(message.createdAt)}</time>
        <button
          type="button"
          class="dismiss"
          title="Masquer ce message"
          aria-label="Masquer ce message"
          data-testid="echo-dismiss"
          onclick={() => dismissEcho(conversationKey, message.id)}
        >
          <Icon name="close" size={14} />
        </button>
      </header>
      <div class="card">
        <p class="title" data-testid="echo-title">{message.title}</p>
        <p class="text">
          {#each echoSegments(message.body) as segment, index (index)}{#if segment.kind === "bold"}<strong>{segment.text}</strong>{:else if segment.kind === "code"}<code>{segment.text}</code>{:else}{segment.text}{/if}{/each}
        </p>
        {#if message.fields.length > 0}
          <dl class="fields">
            {#each message.fields as field, index (index)}
              <div class="field">
                <dt>{field.label}</dt>
                <dd>{field.value}</dd>
              </div>
            {/each}
          </dl>
        {/if}
        {#if message.until !== null && message.until > now}
          <p class="countdown" role="timer" data-testid="echo-countdown">
            <Icon name="hourglass" size={14} />
            Encore {durationLabel((message.until - now) / 1000)}
          </p>
        {/if}
        {#if message.footer !== null}
          <p class="footer">{message.footer}</p>
        {/if}
        {#if message.action !== null}
          <button type="button" class="action" data-testid="echo-action" onclick={() => void act(message)}>
            <Icon name={message.action.kind === "copy-report" ? "copy" : "external"} size={14} />
            {copied === message.id ? (message.command === "diagnostics" ? "Rapport copié" : "Copié") : message.action.label}
          </button>
        {/if}
      </div>
      <p class="visibility">
        <Icon name="eye-off" size={12} />
        <span>Visible uniquement par vous</span>
        <span aria-hidden="true">·</span>
        <button type="button" class="hide" onclick={() => dismissEcho(conversationKey, message.id)}>Masquer ce message</button>
      </p>
    </div>
  </article>
{/each}

<style>
  .echo {
    --echo-line: var(--rcord-text-link, #38bdf8);
    display: flex;
    gap: 14px;
    margin: 6px 16px 6px 12px;
    padding: 8px 12px 8px 10px;
    border-left: 3px solid var(--echo-line);
    border-radius: var(--rcord-radius-md, 8px);
    background-color: color-mix(in srgb, var(--echo-line) 7%, transparent);
  }
  .echo[data-tone="warning"] {
    --echo-line: var(--rcord-warning, #f59e0b);
  }
  .echo[data-tone="security"] {
    --echo-line: var(--rcord-brand, #6366f1);
  }
  .echo[data-tone="diagnostic"] {
    --echo-line: var(--rcord-emerald, #10b981);
  }
  .echo[data-tone="success"] {
    --echo-line: var(--rcord-text-success, #22c55e);
  }
  .avatar {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: 50%;
  }
  .body {
    flex: 1;
    min-width: 0;
  }
  header {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .name {
    padding: 0;
    border: 0;
    background: transparent;
    color: var(--rcord-text-strong, var(--text-normal));
    font: inherit;
    font-weight: var(--rcord-font-weight-semibold, 600);
    cursor: pointer;
  }
  .name:hover {
    text-decoration: underline;
  }
  .companion {
    padding: 0 6px;
    border-radius: var(--rcord-radius-xs, 4px);
    background-image: linear-gradient(135deg, #0ea5e9, #10b981);
    color: #fff;
    font-size: 0.625rem;
    font-weight: 800;
    letter-spacing: 0.06em;
    line-height: 1.6;
  }
  time {
    color: var(--rcord-text-faint, var(--text-muted));
    font-size: 0.75rem;
  }
  .dismiss {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: 26px;
    height: 26px;
    margin-left: auto;
    padding: 0;
    border: 0;
    border-radius: 50%;
    background: transparent;
    color: var(--rcord-text-muted, var(--text-muted));
    cursor: pointer;
  }
  .dismiss:hover,
  .dismiss:focus-visible {
    background-color: var(--rcord-bg-hover, rgba(255, 255, 255, 0.06));
    color: var(--rcord-text-normal, var(--text-normal));
  }
  .card {
    margin-top: 4px;
    padding: 10px 12px;
    border: 1px solid var(--rcord-border-subtle, rgba(255, 255, 255, 0.08));
    border-radius: var(--rcord-radius-md, 8px);
    background-color: var(--rcord-surface-raised, var(--bg-secondary));
  }
  .title {
    margin: 0 0 4px;
    color: var(--rcord-text-strong, var(--text-normal));
    font-weight: var(--rcord-font-weight-semibold, 600);
  }
  .text {
    margin: 0;
    color: var(--rcord-text-normal, var(--text-normal));
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  code {
    padding: 0 4px;
    border-radius: 4px;
    background-color: var(--rcord-bg-tertiary, rgba(0, 0, 0, 0.3));
    font-family: var(--rcord-font-mono, monospace);
    font-size: 0.85em;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 8px 16px;
    margin: 10px 0 0;
  }
  .field {
    min-width: 0;
  }
  dt {
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.6875rem;
    font-weight: 700;
    letter-spacing: var(--rcord-letter-spacing-caps, 0.04em);
    text-transform: uppercase;
  }
  dd {
    margin: 2px 0 0;
    color: var(--rcord-text-normal, var(--text-normal));
    overflow-wrap: anywhere;
  }
  .countdown {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin: 10px 0 0;
    padding: 2px 10px;
    border-radius: var(--rcord-radius-pill, 999px);
    background-color: var(--rcord-bg-warning-soft, rgba(245, 158, 11, 0.15));
    color: var(--rcord-text-warning, #fbbf24);
    font-variant-numeric: tabular-nums;
  }
  .footer {
    margin: 8px 0 0;
    color: var(--rcord-text-muted, var(--text-muted));
    font-size: 0.8125rem;
  }
  .action {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    margin-top: 10px;
    padding: 6px 12px;
    border: 0;
    border-radius: var(--rcord-radius-sm, 6px);
    background-color: var(--echo-line);
    color: #fff;
    font-weight: 600;
    cursor: pointer;
  }
  .visibility {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 4px 0 0;
    color: var(--rcord-text-faint, var(--text-muted));
    font-size: 0.75rem;
  }
  .hide {
    padding: 0;
    border: 0;
    background: none;
    color: var(--rcord-text-link, #38bdf8);
    font-size: inherit;
    cursor: pointer;
  }
  .hide:hover,
  .hide:focus-visible {
    text-decoration: underline;
  }
  @media (max-width: 767px) {
    .echo {
      margin-right: 8px;
      margin-left: 8px;
    }
    .dismiss {
      width: 44px;
      height: 44px;
    }
  }
</style>
