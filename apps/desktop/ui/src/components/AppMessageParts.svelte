<script lang="ts">
  import type { Message } from "../lib/api";
  import type { AppComponent, ButtonComponent, RichEmbed, SelectComponent } from "../lib/appTypes";
  import { embedColor } from "../lib/botKit";
  import { displayName } from "../lib/format";
  import { pendingInteractions, press } from "../lib/slashCommands";
  import { app, findUser } from "../lib/store";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { message: Message };

  let { message }: Props = $props();

  let notice = $state<string | null>(null);
  let chosen = $state<Record<string, string[]>>({});

  const parts = $derived(message.app ?? {});
  const embeds = $derived(parts.embeds ?? []);
  const rows = $derived(parts.components ?? []);
  const invoker = $derived(
    parts.interaction === undefined ? null : displayName(findUser($app, parts.interaction.user_id), parts.interaction.user_id),
  );
  const label = $derived(parts.author_name ?? displayName(findUser($app, message.author_id), message.author_id));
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

  function buttonOf(component: AppComponent): ButtonComponent | null {
    return component.type === "button" ? component : null;
  }

  async function trigger(customId: string, values: string[] = []): Promise<void> {
    notice = null;
    const failed = await press(message.channel_id, message.id, customId, values, label);
    if (failed !== null) {
      notice = failed;
    }
  }

  function toggleChoice(select: SelectComponent, value: string, on: boolean): void {
    const current = chosen[select.custom_id] ?? [];
    const next = on ? [...current.filter((entry) => entry !== value), value] : current.filter((entry) => entry !== value);
    chosen = { ...chosen, [select.custom_id]: next.slice(0, select.max_values ?? 1) };
  }

  function dismiss(): void {
    app.update((state) => ({
      ...state,
      messages: state.messages.filter((entry) => entry.id !== message.id),
    }));
  }

  function embedText(embed: RichEmbed): string {
    return embed.title ?? embed.description ?? "";
  }
</script>

{#if parts.interaction !== undefined && invoker !== null}
  <p class="caption" data-testid="interaction-caption">
    <span aria-hidden="true">↳</span>
    <strong>{invoker}</strong> a utilisé <code>/{parts.interaction.name}</code>
  </p>
{/if}

{#each embeds as embed, index (index)}
  {@const color = embedColor(embed)}
  <article class="embed" style:border-left-color={color ?? undefined} data-testid="rich-embed" aria-label={embedText(embed)}>
    <div class="embed-body">
      {#if embed.title}
        {#if embed.url}
          <a class="title" href={embed.url} target="_blank" rel="noopener noreferrer">{embed.title}</a>
        {:else}
          <p class="title">{embed.title}</p>
        {/if}
      {/if}
      {#if embed.description}
        <p class="description">{embed.description}</p>
      {/if}
      {#if (embed.fields ?? []).length > 0}
        <div class="fields">
          {#each embed.fields ?? [] as field, fieldIndex (fieldIndex)}
            <div class="field" class:inline={field.inline === true} data-testid="embed-field">
              <p class="field-name">{field.name}</p>
              <p class="field-value">{field.value}</p>
            </div>
          {/each}
        </div>
      {/if}
      {#if embed.footer}
        <p class="footer">{embed.footer.text}</p>
      {/if}
    </div>
    {#if embed.thumbnail}
      <img class="thumbnail" src={embed.thumbnail.url} alt="" loading="lazy" referrerpolicy="no-referrer" />
    {/if}
  </article>
{/each}

{#each rows as row, rowIndex (rowIndex)}
  <div class="row" data-testid="component-row">
    {#each row.components as component, componentIndex (componentIndex)}
      {@const button = buttonOf(component)}
      {@const select = selectOf(component)}
      {#if button !== null}
        {#if button.style === "link" && button.url}
          <a
            class="button link"
            href={button.url}
            target="_blank"
            rel="noopener noreferrer"
            data-testid="component-link"
          >
            {#if button.emoji}<span aria-hidden="true">{button.emoji}</span>{/if}{button.label ?? ""}
          </a>
        {:else}
          <button
            type="button"
            class={`button ${button.style}`}
            disabled={button.disabled === true || busy.has(button.custom_id ?? "")}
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
              value={""}
              options={select.options.map((option) => ({ value: option.value, label: option.label, hint: option.description }))}
              placeholder={select.placeholder ?? "Choisir…"}
              label={select.placeholder ?? "Menu de l'application"}
              testid={`component-select-${select.custom_id}`}
              disabled={select.disabled === true || busy.has(select.custom_id)}
              compact
              onchange={(value: string) => void trigger(select.custom_id, [value])}
            />
          </div>
        {:else}
          <fieldset class="multi" disabled={select.disabled === true || busy.has(select.custom_id)}>
            <legend>{select.placeholder ?? "Choisir"}</legend>
            {#each select.options as option (option.value)}
              <label>
                <input
                  type="checkbox"
                  checked={(chosen[select.custom_id] ?? []).includes(option.value)}
                  onchange={(event) => toggleChoice(select, option.value, event.currentTarget.checked)}
                />
                {option.label}
              </label>
            {/each}
            <button
              type="button"
              class="button primary"
              disabled={(chosen[select.custom_id] ?? []).length < (select.min_values ?? 1)}
              onclick={() => void trigger(select.custom_id, chosen[select.custom_id] ?? [])}
            >
              Valider
            </button>
          </fieldset>
        {/if}
      {/if}
    {/each}
  </div>
{/each}

{#if notice !== null}
  <p class="notice" role="alert">{notice}</p>
{/if}

{#if parts.ephemeral === true}
  <p class="ephemeral" data-testid="ephemeral-note">
    <span>Visible uniquement par vous</span>
    <span aria-hidden="true">·</span>
    <button type="button" class="dismiss" data-testid="ephemeral-dismiss" onclick={dismiss}>Ignorer ce message</button>
  </p>
{/if}

<style>
  .caption {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 2px 0 4px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .caption code {
    color: var(--text-normal);
    font-family: var(--rcord-font-mono, monospace);
  }
  .embed {
    display: flex;
    gap: 12px;
    max-width: 520px;
    margin: 6px 0;
    padding: 10px 12px;
    border: 1px solid var(--border-muted);
    border-left: 4px solid var(--border-strong, var(--border-muted));
    border-radius: 8px;
    background-color: var(--surface-raised);
  }
  .embed-body {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 6px;
    min-width: 0;
  }
  .title {
    margin: 0;
    color: var(--text-strong);
    font-weight: 700;
    overflow-wrap: anywhere;
  }
  a.title {
    color: var(--text-link, var(--rcord-accent));
  }
  .description,
  .field-value {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .field {
    grid-column: 1 / -1;
    min-width: 0;
  }
  .field.inline {
    grid-column: auto;
  }
  .field-name {
    margin: 0 0 2px;
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 700;
  }
  .footer {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .thumbnail {
    flex: none;
    width: 80px;
    height: 80px;
    border-radius: 6px;
    object-fit: cover;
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
  .button:disabled {
    opacity: 0.55;
    cursor: not-allowed;
  }
  .button.primary {
    background-color: var(--rcord-accent, var(--accent));
    color: var(--text-on-accent, #fff);
  }
  .button.success {
    background-color: var(--rcord-success, #248046);
    color: #fff;
  }
  .button.danger {
    background-color: var(--rcord-danger, #da373c);
    color: #fff;
  }
  .button.link {
    border: 1px solid var(--border-muted);
    background-color: transparent;
  }
  .select {
    min-width: 220px;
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
  .notice {
    margin: 4px 0;
    color: var(--rcord-danger, #da373c);
    font-size: 0.8125rem;
  }
  .ephemeral {
    display: flex;
    align-items: center;
    gap: 6px;
    margin: 4px 0 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .dismiss {
    padding: 0;
    border: 0;
    background: none;
    color: var(--text-link, var(--rcord-accent));
    font-size: inherit;
    cursor: pointer;
  }
</style>
