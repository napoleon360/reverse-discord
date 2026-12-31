<script lang="ts">
  import { absoluteUrl } from "../lib/api";
  import type { Id, Message } from "../lib/api";
  import type { RichEmbed } from "../lib/appTypes";
  import { deferredStale, embedColor, embedTexts, embedTimestamp } from "../lib/botKit";
  import { guardMaskedLink } from "../lib/chatOverlay";
  import { layoutRoom } from "../lib/embeddedFiles";
  import { displayName, snowflakeDate } from "../lib/format";
  import { inviteCover } from "../lib/inviteCover";
  import { mediaVeil, stranger } from "../lib/mediaVeil";
  import { layoutControls } from "../lib/layout";
  import { textContext } from "../lib/robotText";
  import { app, findUser, launcherOf, lookupUser } from "../lib/store";
  import { streamer } from "../lib/streamerMode";
  import { dismissEphemeral } from "../lib/accountActions";
  import AppRow from "./AppRow.svelte";
  import EmbedMarkdown from "./EmbedMarkdown.svelte";
  import InteractionCaption from "./InteractionCaption.svelte";
  import SensitiveTile from "./SensitiveTile.svelte";

  type Props = {
    message: Pick<Message, "id" | "channel_id" | "author_id" | "app" | "attachments" | "content">;
    adult?: boolean;
    savedFiles?: readonly Id[];
    onsave?: (attachmentId: Id | null) => void;
    onrefresh?: () => Promise<boolean>;
  };

  let { message, adult = false, savedFiles = [], onsave, onrefresh }: Props = $props();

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

  const parts = $derived(message.app ?? {});
  const embeds = $derived(parts.embeds ?? []);
  const rows = $derived(parts.components ?? []);
  const layout = $derived(parts.layout ?? []);
  const label = $derived(parts.author_name ?? displayName(findUser($app, message.author_id), message.author_id));
  const context = $derived(textContext($app, embeds.flatMap((embed) => embedTexts(embed))));
  const launcher = $derived(launcherOf(message));
  const reserved = $derived(launcher !== null && launcher !== $app.user?.id);
  const reservedNote = $derived(
    reserved &&
      [...rows.flatMap((row) => row.components), ...layoutControls(layout)].some(
        (entry) => entry.type !== "button" || entry.style !== "link",
      ),
  );

  $effect(() => {
    if (launcher !== null) {
      lookupUser(message.author_id);
    }
  });

  const deferred = $derived(parts.interaction?.deferred === true);
  const stale = $derived(deferred && deferredStale(snowflakeDate(message.id)?.getTime() ?? null, Date.now()));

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
  <AppRow {message} components={row.components} {label} onnotice={(next) => (notice = next)} />
{/each}

{#if layout.length > 0}
  {#await import("./ComponentsV2.svelte")}
    <div aria-hidden="true" style:height={`${layoutRoom(layout)}px`}></div>
  {:then loaded}
    <loaded.default {message} {layout} {adult} {label} {savedFiles} {onsave} {onrefresh} onnotice={(next: string | null) => (notice = next)} />
  {:catch}
    <div class="plain" data-testid="layout-text"><EmbedMarkdown text={message.content} context={textContext($app, [message.content])} /></div>
    <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Mise en page indisponible hors ligne : reconnectez-vous puis réessayez.</p>
  {/await}
{/if}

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
  .thumbnail {
    flex: none;
    width: 80px;
    height: 80px;
    border-radius: 6px;
    object-fit: cover;
  }
  .plain {
    margin: 2px 0;
    overflow-wrap: anywhere;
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
