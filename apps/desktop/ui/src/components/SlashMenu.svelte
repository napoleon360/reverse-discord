<script lang="ts">
  import type { Id } from "../lib/api";
  import type { AvailableCommand } from "../lib/appTypes";
  import { findCommand, optionLabel, slashSuggestions } from "../lib/botKit";
  import { commandLists, commandsFor, pendingInteractions } from "../lib/slashCommands";

  type Props = {
    guildId: Id;
    channelId: Id | null;
    content: string;
    onpick: (text: string) => void;
  };

  let { guildId, channelId, content, onpick }: Props = $props();

  let selected = $state(0);
  let dismissed = $state<string | null>(null);

  $effect(() => {
    if (content.startsWith("/")) {
      void commandsFor(guildId);
    }
  });

  const listed = $derived($commandLists[guildId] ?? []);
  const shown = $derived(dismissed === content ? [] : slashSuggestions(listed, content));
  const active = $derived(Math.min(selected, Math.max(shown.length - 1, 0)));
  const current = $derived(shown.length === 0 ? findCommand(listed, content) : null);
  const waiting = $derived(
    $pendingInteractions.filter((entry) => entry.channelId === channelId && entry.messageId === null),
  );

  function pick(command: AvailableCommand): void {
    selected = 0;
    onpick(`/${command.name} `);
  }

  export function handleKey(event: KeyboardEvent): boolean {
    if (shown.length === 0 || event.isComposing) {
      return false;
    }
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      event.preventDefault();
      const step = event.key === "ArrowDown" ? 1 : -1;
      selected = (active + step + shown.length) % shown.length;
      return true;
    }
    if (event.key === "Enter" || event.key === "Tab") {
      event.preventDefault();
      pick(shown[active]);
      return true;
    }
    if (event.key === "Escape") {
      event.preventDefault();
      dismissed = content;
      return true;
    }
    return false;
  }
</script>

{#if shown.length > 0}
  <ul class="slash" role="listbox" aria-label="Commandes des applications" data-testid="slash-menu">
    {#each shown as command, index (command.id)}
      <li role="presentation">
        <button
          type="button"
          role="option"
          class="command"
          class:active={index === active}
          aria-selected={index === active}
          data-testid={`slash-command-${command.name}`}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => pick(command)}
        >
          <span class="icon" aria-hidden="true">
            {#if command.application_icon_url}
              <img src={command.application_icon_url} alt="" loading="lazy" />
            {:else}
              {command.application_name.slice(0, 1).toUpperCase()}
            {/if}
          </span>
          <span class="main">
            <span class="line">
              <strong>/{command.name}</strong>
              {#each command.options ?? [] as option (option.name)}
                <span class="pill" class:required={option.required === true} title={option.description}>
                  {option.name}<small>{optionLabel(option.type)}</small>
                </span>
              {/each}
            </span>
            <span class="description">{command.description}</span>
          </span>
          <span class="origin">{command.application_name}</span>
        </button>
      </li>
    {/each}
  </ul>
{:else if current !== null && (current.options ?? []).length > 0}
  <p class="hint" data-testid="slash-hint">
    <strong>/{current.name}</strong>
    {#each current.options ?? [] as option (option.name)}
      <span class="pill" class:required={option.required === true}>{option.name}:<small>{optionLabel(option.type)}</small></span>
    {/each}
  </p>
{/if}
{#each waiting as entry (entry.id)}
  <p class="waiting" role="status" data-testid="interaction-pending">
    <span class="dot" aria-hidden="true"></span>{entry.label} réfléchit…
  </p>
{/each}

<style>
  .slash {
    position: absolute;
    right: 0;
    bottom: calc(100% + 8px);
    left: 0;
    z-index: 5;
    max-height: 300px;
    margin: 0;
    padding: 6px;
    overflow-y: auto;
    border: 1px solid var(--border-muted);
    border-radius: 12px;
    background-color: var(--surface-raised);
    box-shadow: var(--shadow-lg);
    list-style: none;
  }
  .command {
    display: flex;
    align-items: center;
    gap: 10px;
    width: 100%;
    padding: 7px 10px;
    border: 0;
    border-radius: var(--radius-md);
    background-color: transparent;
    color: var(--text-normal);
    text-align: left;
    cursor: pointer;
  }
  .command.active,
  .command:hover {
    background-color: var(--bg-selected);
    color: var(--text-selected);
  }
  .icon {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    overflow: hidden;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
    font-weight: 700;
  }
  .icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .main {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .description {
    overflow: hidden;
    color: var(--text-muted);
    font-size: 0.8125rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .origin {
    flex: none;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .pill {
    display: inline-flex;
    align-items: baseline;
    gap: 4px;
    padding: 1px 6px;
    border: 1px solid var(--border-muted);
    border-radius: 999px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .pill.required {
    border-color: var(--rcord-accent, var(--accent));
    color: var(--text-normal);
  }
  .pill small {
    color: var(--text-faint);
    font-size: 0.6875rem;
  }
  .hint {
    position: absolute;
    bottom: calc(100% + 8px);
    left: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--border-muted);
    border-radius: 10px;
    background-color: var(--surface-raised);
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  .waiting {
    position: absolute;
    right: 10px;
    bottom: calc(100% + 6px);
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background-color: var(--rcord-accent, var(--accent));
    animation: pulse 1s ease-in-out infinite alternate;
  }
  @keyframes pulse {
    from {
      opacity: 0.3;
    }
    to {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dot {
      animation: none;
    }
  }
</style>
