<script lang="ts">
  import { absoluteUrl } from "../lib/api";
  import type { Message } from "../lib/api";
  import type {
    AppComponent,
    ButtonComponent,
    EntitySelectComponent,
    RichEmbed,
    SelectComponent,
  } from "../lib/appTypes";
  import {
    channelChoices,
    deferredStale,
    embedColor,
    embedMentionIds,
    embedTexts,
    embedTimestamp,
    selectDefaults,
  } from "../lib/botKit";
  import { guardMaskedLink } from "../lib/chatOverlay";
  import { displayName, snowflakeDate } from "../lib/format";
  import { inviteCover } from "../lib/inviteCover";
  import { mediaVeil, stranger } from "../lib/mediaVeil";
  import type { MarkdownContext, MentionLabel } from "../lib/markdown";
  import { rolePaint } from "../lib/permissions";
  import { pendingInteractions, press } from "../lib/slashCommands";
  import { app, findUser, isEveryoneRole, launcherOf, lookupUser, memberColor } from "../lib/store";
  import { streamer } from "../lib/streamerMode";
  import { dismissEphemeral } from "../lib/accountActions";
  import EmbedMarkdown from "./EmbedMarkdown.svelte";
  import Icon from "./Icon.svelte";
  import InteractionCaption from "./InteractionCaption.svelte";
  import RcordSelect from "./RcordSelect.svelte";
  import SensitiveTile from "./SensitiveTile.svelte";

  type Props = {
    message: Pick<Message, "id" | "channel_id" | "author_id" | "app" | "attachments">;
    adult?: boolean;
  };

  let { message, adult = false }: Props = $props();

  let uncovered = $state(false);
  const veil = $derived(
    uncovered
      ? "none"
      : mediaVeil($app.safety, {
          flagged: adult || (message.attachments ?? []).some((file) => file.sensitive === true),
          own: message.author_id === $app.user?.id,
          stranger: stranger($app, message.author_id),
        }),
  );

  let notice = $state<string | null>(null);
  let chosen = $state<Record<string, string[]>>({});

  const parts = $derived(message.app ?? {});
  const embeds = $derived(parts.embeds ?? []);
  const rows = $derived(parts.components ?? []);
  const label = $derived(parts.author_name ?? displayName(findUser($app, message.author_id), message.author_id));
  const busy = $derived(
    new Set(
      $pendingInteractions
        .filter((entry) => entry.messageId === message.id && entry.customId !== null)
        .map((entry) => entry.customId as string),
    ),
  );

  const context = $derived(embedContext(embeds));
  const launcher = $derived(launcherOf(message));
  const reserved = $derived(launcher !== null && launcher !== $app.user?.id);
  const reservedNote = $derived(reserved && rows.some((row) => row.components.some((entry) => entry.type !== "button" || entry.style !== "link")));

  $effect(() => {
    if (launcher !== null) {
      lookupUser(message.author_id);
    }
  });

  const deferred = $derived(parts.interaction?.deferred === true);
  const stale = $derived(deferred && deferredStale(snowflakeDate(message.id)?.getTime() ?? null, Date.now()));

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

  function embedContext(list: readonly RichEmbed[]): MarkdownContext {
    const ids = embedMentionIds(list.flatMap((embed) => embedTexts(embed)));
    const users = new Map<string, MentionLabel>();
    for (const id of ids.users) {
      const user = findUser($app, id);
      users.set(id, {
        label: user === null ? "utilisateur inconnu" : displayName(user, id),
        color: memberColor($app, id),
      });
    }
    const roles = new Map<string, MentionLabel>();
    for (const id of ids.roles) {
      const role = $app.roles.find((entry) => entry.id === id);
      roles.set(id, {
        label: role === undefined ? "rôle supprimé" : isEveryoneRole(role) ? "everyone" : role.name,
        color: role === undefined ? null : rolePaint(role),
      });
    }
    const channels = new Map(
      $app.channels.filter((channel) => channel.kind !== "category").map((channel) => [channel.id, channel.name]),
    );
    return { users, roles, channels, everyone: false, selfId: null, selfRoleIds: new Set() };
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
    notice = null;
    const failed = await press(message.channel_id, message.id, customId, values, label);
    if (failed !== null) {
      notice = failed;
    }
  }

  function toggleChoice(select: SelectComponent, value: string, on: boolean): void {
    const current = picked(select);
    const next = on ? [...current.filter((entry) => entry !== value), value] : current.filter((entry) => entry !== value);
    chosen = { ...chosen, [select.custom_id]: next.slice(0, select.max_values ?? 1) };
  }

  function dismiss(): void {
    dismissEphemeral(message.id);
  }

  function embedText(embed: RichEmbed): string {
    return embed.title ?? embed.description ?? embed.author?.name ?? "";
  }

  function localMedia(url: string | undefined): string | null {
    return absoluteUrl(url);
  }
</script>

{#if launcher === null}
  <InteractionCaption {message} />
{/if}

{#if deferred}
  {#if stale}
    <p class="thinking stale" data-testid="interaction-stale">{label} n'a pas répondu.</p>
  {:else}
    <p class="thinking" role="status" data-testid="interaction-thinking">
      <span class="dots" aria-hidden="true"><span></span><span></span><span></span></span>{label} réfléchit…
    </p>
  {/if}
{/if}

{#each embeds as embed, index (index)}
  {@const color = embedColor(embed)}
  {@const authorIcon = localMedia(embed.author?.icon_url)}
  {@const footerIcon = localMedia(embed.footer?.icon_url)}
  {@const picture = localMedia(embed.image?.url)}
  {@const thumbnail = localMedia(embed.thumbnail?.url)}
  <article
    class="embed"
    style:border-left-color={color ?? undefined}
    data-testid="rich-embed"
    aria-label={embedText(embed)}
  >
    <div class="embed-body">
      {#if embed.author}
        <p class="author" data-testid="embed-author">
          {#if authorIcon !== null}<img class="author-icon" src={authorIcon} alt="" loading="lazy" />{/if}
          {#if embed.author.url}
            {@const authorUrl = embed.author.url}
            {@const cover = inviteCover(authorUrl, embed.author.name, $streamer.hideInvites)}
            <a
              href={cover.href ?? authorUrl}
              data-rcord-sensitive={cover.mark}
              target="_blank"
              rel="noopener noreferrer"
              data-testid="embed-author-link"
              onauxclick={cover.follow}
              onclick={cover.follow ?? ((event) => guardMaskedLink(event, authorUrl, embed.author?.name ?? authorUrl))}>{embed.author.name}</a
            >
          {:else}
            <span>{embed.author.name}</span>
          {/if}
        </p>
      {/if}
      {#if embed.title}
        {#if embed.url}
          {@const titleUrl = embed.url}
          {@const cover = inviteCover(titleUrl, embed.title, $streamer.hideInvites)}
          <a
            class="title"
            href={cover.href ?? titleUrl}
            data-rcord-sensitive={cover.mark}
            target="_blank"
            rel="noopener noreferrer"
            data-testid="embed-title-link"
            onauxclick={cover.follow}
            onclick={cover.follow ?? ((event) => guardMaskedLink(event, titleUrl, embed.title ?? titleUrl))}>{embed.title}</a
          >
        {:else}
          <p class="title" data-testid="embed-title"><EmbedMarkdown text={embed.title} {context} inline /></p>
        {/if}
      {/if}
      {#if embed.description}
        <div class="description" data-testid="embed-description"><EmbedMarkdown text={embed.description} {context} /></div>
      {/if}
      {#if (embed.fields ?? []).length > 0}
        <div class="fields">
          {#each embed.fields ?? [] as field, fieldIndex (fieldIndex)}
            <div class="field" class:inline={field.inline === true} data-testid="embed-field">
              <p class="field-name"><EmbedMarkdown text={field.name} {context} inline /></p>
              <div class="field-value"><EmbedMarkdown text={field.value} {context} /></div>
            </div>
          {/each}
        </div>
      {/if}
      {#if veil !== "none" && (picture !== null || thumbnail !== null)}
        <SensitiveTile waiting={veil === "wait"} onreveal={() => (uncovered = true)} />
      {:else if picture !== null}
        <img class="picture" src={picture} alt="" loading="lazy" data-testid="embed-image" />
      {/if}
      {#if embed.footer || typeof embed.timestamp === "number"}
        <p class="footer" data-testid="embed-footer">
          {#if footerIcon !== null}<img class="footer-icon" src={footerIcon} alt="" loading="lazy" />{/if}
          {#if embed.footer}<span>{embed.footer.text}</span>{/if}
          {#if embed.footer && typeof embed.timestamp === "number"}<span aria-hidden="true">·</span>{/if}
          {#if typeof embed.timestamp === "number"}
            <time datetime={new Date(embed.timestamp).toISOString()} data-testid="embed-timestamp">
              {embedTimestamp(embed.timestamp, "fr-FR")}
            </time>
          {/if}
        </p>
      {/if}
    </div>
    {#if thumbnail !== null && veil === "none"}
      <img class="thumbnail" src={thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" data-testid="embed-thumbnail" />
    {/if}
  </article>
{/each}

{#each rows as row, rowIndex (rowIndex)}
  <div class="row" data-testid="component-row">
    {#each row.components as component, componentIndex (componentIndex)}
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
{/each}

{#if reservedNote}
  <p class="ephemeral" data-testid="components-reserved">Seule la personne qui a lancé la commande peut utiliser ces boutons.</p>
{/if}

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
  .embed {
    container-type: inline-size;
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
    line-height: 1.375;
    overflow-wrap: anywhere;
  }
  .fields {
    --field-gap: 12px;
    --field-min: 6.5rem;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(max(var(--field-min), calc((100% - 2 * var(--field-gap)) / 3)), 1fr));
    gap: 8px var(--field-gap);
  }
  @container (max-width: 340px) {
    .thumbnail {
      width: 56px;
      height: 56px;
    }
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
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .author {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    color: var(--text-strong);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .author a {
    color: inherit;
  }
  .author-icon,
  .footer-icon {
    width: 20px;
    height: 20px;
    border-radius: 50%;
    object-fit: cover;
  }
  .footer-icon {
    width: 16px;
    height: 16px;
  }
  .picture {
    max-width: 100%;
    max-height: 300px;
    border-radius: 6px;
    object-fit: contain;
  }
  .thinking {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 2px 0 4px;
    color: var(--text-muted);
    font-size: 0.875rem;
    font-style: italic;
  }
  .thinking.stale {
    color: var(--text-danger);
    font-style: normal;
  }
  .dots {
    display: inline-flex;
    gap: 3px;
  }
  .dots span {
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background-color: currentColor;
    animation: blink 1.2s infinite ease-in-out;
  }
  .dots span:nth-child(2) {
    animation-delay: 0.2s;
  }
  .dots span:nth-child(3) {
    animation-delay: 0.4s;
  }
  @keyframes blink {
    0%,
    80%,
    100% {
      opacity: 0.25;
    }
    40% {
      opacity: 1;
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .dots span {
      animation: none;
    }
  }
  .entities {
    max-height: 220px;
    overflow-y: auto;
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
  .notice {
    margin: 4px 0;
    color: var(--text-danger);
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
