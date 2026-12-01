<script lang="ts">
  import { ECHO_NAME, durationLabel, echoSegments } from "../lib/companion";
  import type { EchoButton, EchoField, EchoMessage } from "../lib/companion";
  import { display } from "../lib/displayPrefs";
  import { echoFeed } from "../lib/echoFeed";
  import { dismissEcho, pressButton, runAction } from "../lib/echoRun";
  import { localeTag } from "../lib/format";
  import { formatTimestamp, isTimestampStyle } from "../lib/timestamps";
  import type { IconName } from "../lib/icons";
  import { openFullProfile } from "../lib/profileModal";
  import Icon from "./Icon.svelte";

  type Props = { conversationKey: string };

  type FieldGroup = { name: string | null; fields: EchoField[] };

  const BUTTON_ICONS: Record<EchoButton["kind"], IconName> = {
    copy: "copy",
    share: "send",
    rerun: "refresh",
    help: "search",
    "timer-pause": "pause",
    "timer-resume": "play",
    "timer-stop": "close",
    "timer-extend": "plus",
    jump: "arrow-right",
    "ai-recap": "sparkle",
    cancel: "close",
    "open-saved": "bookmark",
    "afk-off": "check",
  };

  let { conversationKey }: Props = $props();

  const messages = $derived($echoFeed[conversationKey] ?? []);
  const locale = $derived(localeTag($display.locale));
  let now = $state(Date.now());
  let copied = $state<string | null>(null);
  let feedback = $state<Record<string, string>>({});
  let busy = $state<string | null>(null);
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

  function stamp(seconds: number, style: string): string {
    return isTimestampStyle(style) ? formatTimestamp(seconds, style, now, { locale }) : `<t:${seconds}>`;
  }

  function clock(at: number): string {
    return new Date(at).toLocaleTimeString(locale, { hour: "2-digit", minute: "2-digit" });
  }

  function groups(fields: readonly EchoField[]): FieldGroup[] {
    const result: FieldGroup[] = [];
    for (const field of fields) {
      const name = field.group ?? null;
      const last = result.at(-1);
      if (last !== undefined && last.name === name) {
        last.fields.push(field);
      } else {
        result.push({ name, fields: [field] });
      }
    }
    return result;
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

  async function press(message: EchoMessage, button: EchoButton, index: number): Promise<void> {
    const slot = `${message.id}:${index}`;
    if (busy === slot) {
      return;
    }
    busy = slot;
    try {
      const said = await pressButton(conversationKey, message.id, button);
      if (said !== null) {
        feedback = { ...feedback, [slot]: said };
        setTimeout(() => {
          const { [slot]: _gone, ...rest } = feedback;
          feedback = rest;
        }, 2500);
      }
    } finally {
      busy = null;
    }
  }
</script>

{#each messages as message (message.id)}
  <article
    class="echo"
    data-tone={message.tone}
    data-testid="echo-message"
    data-echo-command={message.command ?? ""}
    data-echo-id={message.id}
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
        <p class="text" data-testid="echo-body">
          {#each echoSegments(message.body, stamp) as segment, index (index)}{#if segment.kind === "bold"}<strong>{segment.text}</strong>{:else if segment.kind === "code"}<code>{segment.text}</code>{:else if segment.kind === "stamp"}<time class="stamp">{segment.text}</time>{:else}{segment.text}{/if}{/each}
        </p>
        {#each groups(message.fields) as group, groupIndex (groupIndex)}
          {#if group.name !== null}
            <p class="group" data-testid="echo-group">{group.name}</p>
          {/if}
          <dl class="fields">
            {#each group.fields as field, index (index)}
              <div class="field" data-testid="echo-field">
                <dt>{field.label}</dt>
                <dd>{field.value}</dd>
              </div>
            {/each}
          </dl>
        {/each}
        {#if message.until !== null && message.until > now}
          <p class="countdown" role="timer" data-testid="echo-countdown">
            <Icon name="hourglass" size={14} />
            Encore {durationLabel((message.until - now) / 1000)}
          </p>
        {/if}
        {#if message.footer !== null}
          <p class="footer">{message.footer}</p>
        {/if}
        {#if message.action !== null || message.buttons.length > 0}
          <div class="actions" role="group" aria-label="Actions d'Echo">
            {#if message.action !== null}
              <button type="button" class="action primary" data-testid="echo-action" onclick={() => void act(message)}>
                <Icon name={message.action.kind === "copy-report" ? "copy" : "external"} size={14} />
                {copied === message.id ? (message.command === "diagnostics" ? "Rapport copié" : "Copié") : message.action.label}
              </button>
            {/if}
            {#each message.buttons as button, index (index)}
              <button
                type="button"
                class="action"
                class:primary={button.primary === true}
                data-testid={`echo-button-${button.kind}`}
                disabled={busy === `${message.id}:${index}`}
                onclick={() => void press(message, button, index)}
              >
                <Icon name={BUTTON_ICONS[button.kind]} size={14} />
                {feedback[`${message.id}:${index}`] ?? button.label}
              </button>
            {/each}
          </div>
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
    background-image: linear-gradient(135deg, #0369a1, #047857);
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
  .group {
    margin: 12px 0 0;
    color: var(--rcord-text-strong, var(--text-normal));
    font-size: 0.75rem;
    font-weight: 700;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: 8px 16px;
    margin: 8px 0 0;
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
    overflow-wrap: anywhere;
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
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 10px;
  }
  .action {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 30px;
    padding: 5px 11px;
    border: 1px solid color-mix(in srgb, var(--echo-line) 55%, var(--rcord-border-subtle, transparent));
    border-radius: var(--rcord-radius-sm, 6px);
    background-color: var(--rcord-bg-secondary, var(--bg-secondary));
    color: var(--rcord-text-normal, var(--text-normal));
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
  }
  .action.primary {
    border-color: var(--echo-line);
    background-color: color-mix(in srgb, var(--echo-line) 18%, var(--rcord-bg-secondary, var(--bg-secondary)));
  }
  .action:hover,
  .action:focus-visible {
    background-color: var(--rcord-bg-hover, rgba(255, 255, 255, 0.08));
  }
  .action:disabled {
    cursor: progress;
    opacity: 0.7;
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
    .action {
      min-height: 44px;
    }
  }
</style>
