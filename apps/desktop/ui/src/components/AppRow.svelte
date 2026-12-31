<script lang="ts">
  import type { Message } from "../lib/api";
  import type { AppComponent, ButtonComponent, EntitySelectComponent, SelectComponent } from "../lib/appTypes";
  import { channelChoices, selectDefaults } from "../lib/botKit";
  import { guardMaskedLink } from "../lib/chatOverlay";
  import { displayName } from "../lib/format";
  import { inviteCover } from "../lib/inviteCover";
  import { pendingInteractions, press } from "../lib/slashCommands";
  import { app, launcherOf } from "../lib/store";
  import { streamer } from "../lib/streamerMode";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = {
    message: Pick<Message, "id" | "channel_id" | "app">;
    components: readonly AppComponent[];
    label: string;
    onnotice: (notice: string | null) => void;
  };

  let { message, components, label, onnotice }: Props = $props();

  let chosen = $state<Record<string, string[]>>({});
  const sending = new Set<string>();

  const launcher = $derived(launcherOf(message));
  const reserved = $derived(launcher !== null && launcher !== $app.user?.id);
  const busy = $derived(
    new Set(
      $pendingInteractions
        .filter((entry) => entry.messageId === message.id && entry.customId !== null)
        .map((entry) => entry.customId as string),
    ),
  );

  function selectOf(component: AppComponent): SelectComponent | null {
    return component.type === "select" ? component : null;
  }

  function entityOf(component: AppComponent): EntitySelectComponent | null {
    return component.type === "user_select" ||
      component.type === "role_select" ||
      component.type === "mentionable_select" ||
      component.type === "channel_select"
      ? component
      : null;
  }

  function picked(select: SelectComponent | EntitySelectComponent): string[] {
    return chosen[select.custom_id] ?? selectDefaults(select);
  }

  function entityChoices(select: EntitySelectComponent): { value: string; label: string; hint?: string }[] {
    if (select.type === "user_select") {
      return $app.members.map((member) => ({
        value: member.id,
        label: displayName(member, member.id),
        hint: member.bot === true ? "Robot" : undefined,
      }));
    }
    if (select.type === "role_select") {
      return $app.roles
        .filter((role) => role.id !== $app.activeGuildId)
        .map((role) => ({ value: role.id, label: role.name }));
    }
    if (select.type === "mentionable_select") {
      return [
        ...$app.roles
          .filter((role) => role.id !== $app.activeGuildId)
          .map((role) => ({ value: role.id, label: `@${role.name}`, hint: "Rôle" })),
        ...$app.members.map((member) => ({
          value: member.id,
          label: displayName(member, member.id),
          hint: member.bot === true ? "Robot" : "Membre",
        })),
      ];
    }
    return channelChoices($app.channels, select).map((channel) => ({
      value: channel.id,
      label: channel.kind === "category" ? channel.name : `#${channel.name}`,
      hint: channel.kind === "voice" || channel.kind === "stage" ? "Vocal" : undefined,
    }));
  }

  function entityPlaceholder(select: EntitySelectComponent): string {
    if (select.placeholder) {
      return select.placeholder;
    }
    if (select.type === "user_select") {
      return "Choisir un membre…";
    }
    if (select.type === "mentionable_select") {
      return "Choisir un membre ou un rôle…";
    }
    return select.type === "role_select" ? "Choisir un rôle…" : "Choisir un salon…";
  }

  function toggleEntity(select: EntitySelectComponent, value: string, on: boolean): void {
    const current = picked(select);
    const next = on ? [...current.filter((entry) => entry !== value), value] : current.filter((entry) => entry !== value);
    chosen = { ...chosen, [select.custom_id]: next.slice(0, select.max_values ?? 1) };
  }

  function buttonOf(component: AppComponent): ButtonComponent | null {
    return component.type === "button" ? component : null;
  }

  async function trigger(customId: string, values: string[] = []): Promise<void> {
    if (sending.has(customId)) {
      return;
    }
    sending.add(customId);
    onnotice(null);
    const failed = await press(message.channel_id, message.id, customId, values, label).finally(() => sending.delete(customId));
    if (failed !== null) {
      onnotice(failed);
    }
  }

  function toggleChoice(select: SelectComponent, value: string, on: boolean): void {
    const current = picked(select);
    const next = on ? [...current.filter((entry) => entry !== value), value] : current.filter((entry) => entry !== value);
    chosen = { ...chosen, [select.custom_id]: next.slice(0, select.max_values ?? 1) };
  }
</script>

<div class="row" data-testid="component-row">
  {#each components as component, componentIndex (componentIndex)}
    {@const button = buttonOf(component)}
    {@const select = selectOf(component)}
    {@const entity = entityOf(component)}
    {#if button !== null}
      {#if button.style === "link" && button.url}
        {@const buttonUrl = button.url}
        {@const cover = inviteCover(buttonUrl, button.label ?? "", $streamer.hideInvites)}
        <a
          class="button link"
          href={cover.href ?? buttonUrl}
          data-rcord-sensitive={cover.mark}
          target="_blank"
          rel="noopener noreferrer"
          data-testid="component-link"
          onauxclick={cover.follow}
          onclick={cover.follow ?? ((event) => guardMaskedLink(event, buttonUrl, button.label ?? buttonUrl))}
        >
          {#if button.emoji}<span aria-hidden="true">{button.emoji}</span>{/if}{button.label ?? ""}
          <span class="external" aria-hidden="true"><Icon name="external" size={14} /></span>
          <span class="sr-only">(ouvre un site externe)</span>
        </a>
      {:else}
        <button
          type="button"
          class={`button ${button.style}`}
          disabled={reserved || button.disabled === true || busy.has(button.custom_id ?? "")}
          aria-busy={busy.has(button.custom_id ?? "")}
          data-testid={`component-button-${button.custom_id ?? ""}`}
          onclick={() => void trigger(button.custom_id ?? "")}
        >
          {#if button.emoji}<span aria-hidden="true">{button.emoji}</span>{/if}{button.label ?? ""}
        </button>
      {/if}
    {:else if select !== null}
      {#if (select.max_values ?? 1) <= 1}
        <div class="select">
          <RcordSelect
            value={selectDefaults(select)[0] ?? ""}
            options={select.options.map((option) => ({
              value: option.value,
              label: option.label,
              hint: option.description,
              emoji: option.emoji,
            }))}
            placeholder={select.placeholder ?? "Choisir…"}
            label={select.placeholder ?? "Menu de l'application"}
            testid={`component-select-${select.custom_id}`}
            disabled={reserved || select.disabled === true || busy.has(select.custom_id)}
            compact
            onchange={(value: string) => void trigger(select.custom_id, [value])}
          />
        </div>
      {:else}
        <fieldset class="multi" disabled={reserved || select.disabled === true || busy.has(select.custom_id)}>
          <legend>{select.placeholder ?? "Choisir"}</legend>
          {#each select.options as option (option.value)}
            <label class="choice">
              <input
                type="checkbox"
                checked={picked(select).includes(option.value)}
                onchange={(event) => toggleChoice(select, option.value, event.currentTarget.checked)}
              />
              {#if option.emoji}<span class="choice-emoji" aria-hidden="true">{option.emoji}</span>{/if}
              <span class="choice-text">
                <span>{option.label}</span>
                {#if option.description}<span class="choice-hint">{option.description}</span>{/if}
              </span>
            </label>
          {/each}
          <button
            type="button"
            class="button primary"
            disabled={picked(select).length < (select.min_values ?? 1)}
            onclick={() => void trigger(select.custom_id, picked(select))}
          >
            Valider
          </button>
        </fieldset>
      {/if}
    {:else if entity !== null}
      {#if (entity.max_values ?? 1) <= 1}
        <div class="select">
          <RcordSelect
            value={selectDefaults(entity)[0] ?? ""}
            options={entityChoices(entity)}
            placeholder={entityPlaceholder(entity)}
            label={entityPlaceholder(entity)}
            testid={`component-select-${entity.custom_id}`}
            disabled={reserved || entity.disabled === true || busy.has(entity.custom_id)}
            compact
            onchange={(value: string) => void trigger(entity.custom_id, [value])}
          />
        </div>
      {:else}
        <fieldset class="multi entities" disabled={reserved || entity.disabled === true || busy.has(entity.custom_id)}>
          <legend>{entityPlaceholder(entity)}</legend>
          {#each entityChoices(entity) as option (option.value)}
            <label class="choice">
              <input
                type="checkbox"
                checked={picked(entity).includes(option.value)}
                onchange={(event) => toggleEntity(entity, option.value, event.currentTarget.checked)}
              />
              <span class="choice-text">
                <span>{option.label}</span>
                {#if option.hint}<span class="choice-hint">{option.hint}</span>{/if}
              </span>
            </label>
          {/each}
          <button
            type="button"
            class="button primary"
            disabled={picked(entity).length < (entity.min_values ?? 1)}
            onclick={() => void trigger(entity.custom_id, picked(entity))}
          >
            Valider
          </button>
        </fieldset>
      {/if}
    {/if}
  {/each}
</div>

<style>
  .entities {
    max-height: 220px;
    overflow-y: auto;
  }
  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 6px 0;
  }
  .button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 32px;
    padding: 4px 14px;
    border: 0;
    border-radius: 6px;
    background-color: var(--bg-selected);
    color: var(--text-strong);
    font-size: 0.875rem;
    font-weight: 600;
    text-decoration: none;
    cursor: pointer;
  }
  .button:hover:not(:disabled) {
    filter: brightness(1.08);
  }
  .button:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .button.primary {
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent);
  }
  .button.success {
    background-color: var(--success);
    color: var(--text-on-accent);
  }
  .button.danger {
    background-color: var(--danger);
    color: var(--text-on-accent);
  }
  .button.link {
    border: 1px solid var(--border-muted);
    background-color: transparent;
  }
  .external {
    display: inline-flex;
    color: var(--text-muted);
  }
  .choice {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }
  .choice-emoji {
    flex: none;
  }
  .choice-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }
  .choice-hint {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .select {
    flex: 1 1 100%;
    width: 100%;
    max-width: 25rem;
    min-width: 0;
  }
  .multi {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 6px 10px;
    border: 1px solid var(--border-muted);
    border-radius: 8px;
  }
  .multi legend {
    padding: 0 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
</style>
