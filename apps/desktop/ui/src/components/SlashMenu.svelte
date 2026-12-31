<script lang="ts">
  import type { Id } from "../lib/api";
  import type { AvailableCommand, CommandChoice, CommandOption } from "../lib/appTypes";
  import {
    branchInsert,
    branchSuggestions,
    choiceInsert,
    choiceSuggestions,
    commandBranch,
    findCommand,
    focusedOption,
    optionHint,
    optionLabel,
    slashSuggestions,
  } from "../lib/botKit";
  import type { FocusedOption } from "../lib/botKit";
  import { NATIVE_ORIGIN, findNative, keptBinding, nativeSuggestions } from "../lib/natives";
  import type { NativeBinding, NativeCommand } from "../lib/natives";
  import { commandLists, commandsFor, pendingInteractions, suggestChoices } from "../lib/slashCommands";
  import { scopedDm } from "../lib/interactionTrace";
  import { USE_EXTERNAL_APPS, grants } from "../lib/permissions";
  import { PERSONAL_BADGE } from "../lib/personalApps";
  import { pluginCommands } from "../lib/plugins/surfaces";
  import type { PluginCommand } from "../lib/plugins/surfaces";
  import { recentAmong, recentCommands, rememberCommand } from "../lib/recentCommands";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = {
    guildId: Id | null;
    channelId: Id | null;
    content: string;
    binding?: NativeBinding | null;
    onpick: (text: string, binding: NativeBinding | null) => void;
  };

  type Entry =
    | { kind: "app"; key: string; command: AvailableCommand; recent?: boolean }
    | { kind: "native"; key: string; command: NativeCommand }
    | { kind: "plugin"; key: string; command: PluginCommand }
    | { kind: "branch"; key: string; command: AvailableCommand; option: CommandOption }
    | { kind: "choice"; key: string; focused: FocusedOption; choice: CommandChoice };

  const MENU_LIMIT = 25;
  const NATIVE_ICON = "/brand/rcord-official.svg";
  const AUTOCOMPLETE_DELAY_MS = 250;

  let { guildId, channelId, content, binding = null, onpick }: Props = $props();

  let selected = $state(0);
  let dismissed = $state<string | null>(null);
  let remote = $state<{ key: string; choices: CommandChoice[] } | null>(null);
  let recent = $state<Id[]>([]);
  let asked = 0;

  const userId = $derived($app.user?.id ?? null);

  $effect(() => {
    recent = userId === null ? [] : recentCommands(userId);
  });

  $effect(() => {
    if (guildId !== null && content.startsWith("/")) {
      void commandsFor(guildId);
    }
  });

  const listed = $derived(guildId === null ? [] : ($commandLists[guildId] ?? []));
  const nativeTyped = $derived.by((): NativeCommand | null => {
    const name = /^\/([a-z]{1,32})(?=\s|$)/.exec(content)?.[1];
    return name === undefined || keptBinding(binding, content)?.kind === "app" ? null : findNative(name);
  });
  const kept = $derived(keptBinding(binding, content));
  const typed = $derived(
    nativeTyped === null ? findCommand(listed, content, kept?.kind === "app" ? kept.commandId : null) : null,
  );
  const quietHere = $derived(
    guildId !== null &&
      scopedDm(guildId) === null &&
      channelId === $app.activeChannelId &&
      !grants($app.channelPermissions, USE_EXTERNAL_APPS),
  );
  const focused = $derived.by((): FocusedOption | null => {
    const found = typed === null ? null : focusedOption(typed, content);
    return found === null || /\s$/.test(found.partial) ? null : found;
  });
  const focusKey = $derived(focused === null ? "" : `${typed?.id ?? ""}:${content}`);

  $effect(() => {
    const command = typed;
    const target = focused;
    const key = focusKey;
    if (command === null || target === null || target.option.autocomplete !== true || channelId === null) {
      return;
    }
    const channel = channelId;
    const ticket = ++asked;
    const timer = setTimeout(() => {
      void suggestChoices(channel, command.id, target.options, target.option.name).then((choices) => {
        if (ticket === asked) {
          remote = { key, choices };
        }
      });
    }, AUTOCOMPLETE_DELAY_MS);
    return () => clearTimeout(timer);
  });

  const shown = $derived.by((): Entry[] => {
    if (dismissed === content) {
      return [];
    }
    const apps: Entry[] = slashSuggestions(listed, content).map((command) => ({
      kind: "app",
      key: `app:${command.id}`,
      command,
    }));
    const own: Entry[] = nativeSuggestions(content).map((command) => ({
      kind: "native",
      key: `native:${command.name}`,
      command,
    }));
    const typedName = /^\/([A-Za-z0-9-]{0,32})$/.exec(content)?.[1]?.toLowerCase();
    const local: Entry[] =
      typedName === undefined
        ? []
        : $pluginCommands
            .filter((command) => command.name.startsWith(typedName))
            .map((command) => ({ kind: "plugin", key: `plugin:${command.name}`, command }));
    const latest = content === "/" ? recentAmong(listed, recent) : [];
    const first: Entry[] = latest.map((command) => ({ kind: "app", key: `recent:${command.id}`, command, recent: true }));
    const others = apps.filter((entry) => entry.kind !== "app" || !latest.includes(entry.command));
    const names = [...first, ...own, ...local, ...others];
    if (names.length > 0 || typed === null) {
      return names.slice(0, MENU_LIMIT);
    }
    const command = typed;
    const branches: Entry[] = branchSuggestions(command, content).map((option) => ({
      kind: "branch",
      key: `branch:${option.name}`,
      command,
      option,
    }));
    if (branches.length > 0 || focused === null) {
      return branches;
    }
    const target = focused;
    const choices =
      target.option.autocomplete === true
        ? remote !== null && remote.key === focusKey
          ? remote.choices
          : []
        : choiceSuggestions(target.option, target.partial);
    return choices.slice(0, MENU_LIMIT).map((choice, index) => ({
      kind: "choice",
      key: `choice:${index}:${String(choice.value)}`,
      focused: target,
      choice,
    }));
  });
  const recents = $derived(shown.filter((entry) => entry.kind === "app" && entry.recent === true).length);
  const active = $derived(Math.min(selected, Math.max(shown.length - 1, 0)));
  const current = $derived(shown.length === 0 ? typed : null);
  const hinted = $derived.by((): CommandOption[] => {
    if (current === null) {
      return [];
    }
    const branch = commandBranch(current, content.trim().slice(current.name.length + 1));
    return branch.complete ? branch.leaves : [];
  });
  const nativeHint = $derived.by((): NativeCommand | null => {
    if (shown.length > 0) {
      return null;
    }
    return /^\/[a-z]{1,32}\s/.test(content) ? nativeTyped : null;
  });
  const waiting = $derived(
    $pendingInteractions.filter((entry) => entry.channelId === channelId && entry.messageId === null),
  );

  function pick(entry: Entry): void {
    selected = 0;
    if (entry.kind === "native") {
      onpick(`/${entry.command.name} `, { kind: "native", name: entry.command.name });
    } else if (entry.kind === "plugin") {
      onpick(`/${entry.command.name} `, null);
    } else if (entry.kind === "branch") {
      onpick(branchInsert(content, entry.option), { kind: "app", name: entry.command.name, commandId: entry.command.id });
    } else if (entry.kind === "choice") {
      onpick(choiceInsert(content, entry.focused, entry.choice), kept);
    } else {
      if (userId !== null) {
        recent = rememberCommand(userId, entry.command.id);
      }
      onpick(`/${entry.command.name} `, { kind: "app", name: entry.command.name, commandId: entry.command.id });
    }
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
  <ul class="slash" role="listbox" aria-label="Commandes" data-testid="slash-menu">
    {#each shown as entry, index (entry.key)}
      {#if recents > 0 && (index === 0 || index === recents)}
        <li class="group" role="presentation" aria-hidden="true" data-testid={index === 0 ? "slash-recent" : "slash-others"}>
          {index === 0 ? "Récentes" : "Toutes les commandes"}
        </li>
      {/if}
      <li role="presentation">
        <button
          type="button"
          role="option"
          class="command"
          class:active={index === active}
          aria-selected={index === active}
          data-testid={entry.kind === "app"
            ? `slash-command-${entry.command.name}`
            : entry.kind === "native"
              ? `slash-native-${entry.command.name}`
              : entry.kind === "plugin"
                ? `slash-plugin-${entry.command.name}`
                : entry.kind === "branch"
                ? `slash-branch-${entry.option.name}`
                : `slash-choice-${String(entry.choice.value)}`}
          onmousedown={(event) => event.preventDefault()}
          onclick={() => pick(entry)}
        >
          {#if entry.kind === "branch"}
            <span class="icon" aria-hidden="true"><Icon name="reply" size={16} /></span>
            <span class="main">
              <span class="line">
                <strong>/{entry.command.name} {entry.option.name}</strong>
                {#each entry.option.type === "subcommand" ? (entry.option.options ?? []) : [] as option (option.name)}
                  <span class="pill" class:required={option.required === true} title={option.description}>
                    {option.name}<small>{optionLabel(option.type)}</small>
                  </span>
                {/each}
              </span>
              <span class="description">{entry.option.description}</span>
            </span>
            <span class="origin">{entry.command.application_name}</span>
          {:else if entry.kind === "choice"}
            <span class="icon" aria-hidden="true">•</span>
            <span class="main">
              <span class="line"><strong>{entry.choice.name}</strong></span>
              <span class="description">{entry.focused.option.name} : {String(entry.choice.value)}</span>
            </span>
          {:else if entry.kind === "plugin"}
            <span class="icon native" aria-hidden="true"><Icon name="grid" size={16} /></span>
            <span class="main">
              <span class="line"><strong>/{entry.command.name}</strong></span>
              <span class="description">{entry.command.description}</span>
            </span>
            <span class="origin">Plugin <bdi class="plugin-text" data-testid="slash-plugin-name">{entry.command.pluginName}</bdi></span>
          {:else if entry.kind === "app"}
            <span class="icon" aria-hidden="true">
              {#if entry.command.application_icon_url}
                <img src={entry.command.application_icon_url} alt="" loading="lazy" />
              {:else}
                {entry.command.application_name.slice(0, 1).toUpperCase()}
              {/if}
            </span>
            <span class="main">
              <span class="line">
                <strong>/{entry.command.name}</strong>
                {#if entry.recent === true}<span class="sr-only">, commande récente</span>{/if}
                {#each entry.command.options ?? [] as option (option.name)}
                  <span class="pill" class:required={option.required === true} title={option.description}>
                    {option.name}<small>{optionLabel(option.type)}</small>
                  </span>
                {/each}
              </span>
              <span class="description">{entry.command.description}</span>
              {#if entry.command.personal === true && quietHere}
                <span class="quiet" data-testid="slash-personal-quiet"><Icon name="eye-off" size={12} />Ici, vous seul verrez la réponse</span>
              {/if}
            </span>
            <span class="origin" class:own={entry.command.personal === true}>
              {entry.command.application_name}
              {#if entry.command.personal === true}
                <span class="plugin-text" data-testid="slash-personal">{PERSONAL_BADGE}</span>
              {/if}
            </span>
          {:else}
            <span class="icon native" aria-hidden="true"><img src={NATIVE_ICON} alt="" /></span>
            <span class="main">
              <span class="line">
                <strong>/{entry.command.name}</strong>
                {#if entry.command.usage.includes(" ")}
                  <span class="pill">{entry.command.usage.slice(entry.command.name.length + 2)}</span>
                {/if}
              </span>
              <span class="description">{entry.command.description}</span>
            </span>
            <span class="origin">{NATIVE_ORIGIN}</span>
          {/if}
        </button>
      </li>
    {/each}
  </ul>
{:else if current !== null && (hinted.length > 0 || (current.personal === true && quietHere))}
  <p class="hint" data-testid="slash-hint">
    <strong>/{current.name}</strong>
    {#if current.personal === true && quietHere}
      <span class="quiet"><Icon name="eye-off" size={12} />Ici, vous seul verrez la réponse</span>
    {/if}
    {#each hinted as option (option.name)}
      <span class="pill" class:required={option.required === true} title={optionHint(option)}>{option.name}:<small>{optionLabel(option.type)}</small></span>
    {/each}
  </p>
{:else if nativeHint !== null}
  <p class="hint" data-testid="slash-native-hint">
    <strong>{nativeHint.usage}</strong>
    <span class="description">{nativeHint.description}</span>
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
  .group {
    padding: 6px 10px 2px;
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 600;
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
  .icon.native {
    border-radius: 6px;
    background: transparent;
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
  .origin.own {
    display: flex;
    flex-direction: column;
    align-items: flex-end;
    gap: 2px;
    max-width: 40%;
    overflow-wrap: anywhere;
    text-align: right;
  }
  .quiet {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .plugin-text {
    padding: 0 4px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-xs);
    background-color: var(--rcord-surface-inset);
    color: var(--text-muted);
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
