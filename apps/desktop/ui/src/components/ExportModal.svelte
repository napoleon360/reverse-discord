<script lang="ts">
  import { onDestroy } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { absoluteUrl, getBaseUrl, idSegment, listDmMessages, listMessages, request } from "../lib/api";
  import type { Attachment, DmMessage, Id, Message, ThreadInfo } from "../lib/api";
  import {
    ARCHIVE_LIMITS,
    ARCHIVE_PAGE,
    archiveExcerpt,
    archiveFilename,
    attachmentReference,
    createEmbedBudget,
    htmlFooter,
    htmlHeader,
    htmlMessages,
    markdownHeader,
    markdownMessages,
  } from "../lib/archiveExport";
  import type { ArchiveFormat, ArchiveMessage, ArchiveMeta } from "../lib/archiveExport";
  import { saveBlob } from "../lib/download";
  import { reactionChips } from "../lib/superReactions";
  import { displayName } from "../lib/format";
  import type { ExportTarget } from "../lib/panels";
  import { app, editableContent, findUser } from "../lib/store";
  import Icon from "./Icon.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Props = { target: ExportTarget; onclose?: () => void; inline?: boolean };

  type Raw = Message | DmMessage;

  type Phase = "idle" | "reading" | "images" | "writing";

  let { target, onclose, inline = false }: Props = $props();

  const CUSTOM_EMOJI = /^<a?:([A-Za-z0-9_]{2,32}):\d{1,20}>$/;

  let format = $state<ArchiveFormat>("html");
  let embedImages = $state(true);
  let limit = $state(2000);
  let phase = $state<Phase>("idle");
  let fetched = $state(0);
  let imagesDone = $state(0);
  let imagesTotal = $state(0);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let cancelled = false;
  let closed = false;

  const busy = $derived(phase !== "idle");
  const title = $derived(describe());

  onDestroy(() => {
    cancelled = true;
    closed = true;
  });

  function describe(): string {
    const state = $app;
    if (target.kind === "dm") {
      const channel = state.dms.find((entry) => entry.id === target.dmId);
      if (channel === undefined) {
        return "Conversation privée";
      }
      if (channel.saved_notes === true) {
        return "Messages enregistrés";
      }
      if (channel.is_group && channel.name) {
        return channel.name;
      }
      const others = channel.recipients.filter((user) => user.id !== state.user?.id);
      return (others.length > 0 ? others : channel.recipients).map((user) => displayName(user)).join(", ");
    }
    const channel = state.channels.find((entry) => entry.id === target.channelId);
    return channel === undefined ? "Salon" : `#${channel.name}`;
  }

  async function fetchPage(before: Id | undefined): Promise<Raw[]> {
    const cursor = before === undefined ? {} : { before };
    if (target.kind === "channel") {
      return listMessages(target.channelId, cursor, ARCHIVE_PAGE);
    }
    if (target.kind === "dm") {
      return listDmMessages(target.dmId, cursor, ARCHIVE_PAGE);
    }
    const query = `limit=${ARCHIVE_PAGE}${before === undefined ? "" : `&before=${idSegment(before)}`}`;
    return request<Message[]>("GET", `/threads/${idSegment(target.threadId)}/messages?${query}`);
  }

  async function buildMeta(
    count: number,
    truncated: boolean,
    server: string,
    thread: ThreadInfo | null,
  ): Promise<ArchiveMeta> {
    const state = $app;
    const exportedBy = state.user?.username ?? "?";
    if (target.kind === "dm") {
      return {
        title,
        kind: "dm",
        guild: null,
        place: title,
        topic: null,
        exportedAt: Date.now(),
        exportedBy,
        server,
        count,
        truncated,
      };
    }
    const channel = state.channels.find((entry) => entry.id === target.channelId);
    const guild = state.guilds.find((entry) => entry.id === target.guildId);
    const channelName = channel === undefined ? "salon" : `#${channel.name}`;
    if (target.kind === "thread") {
      const name = thread?.name ?? "Fil";
      return {
        title: name,
        kind: "thread",
        guild: guild?.name ?? null,
        place: `${name} (${channelName})`,
        topic: null,
        exportedAt: Date.now(),
        exportedBy,
        server,
        count,
        truncated,
      };
    }
    return {
      title: channelName,
      kind: "channel",
      guild: guild?.name ?? null,
      place: channelName,
      topic: channel?.topic ?? null,
      exportedAt: Date.now(),
      exportedBy,
      server,
      count,
      truncated,
    };
  }

  function reactionLabel(emoji: string): string {
    const custom = CUSTOM_EMOJI.exec(emoji);
    return custom === null ? emoji : `:${custom[1]}:`;
  }

  function toArchive(raw: Raw, authors: Map<Id, { author: string; excerpt: string }>, server: string): ArchiveMessage {
    const state = $app;
    const reply = raw.reply_to === null || raw.reply_to === undefined ? null : (authors.get(raw.reply_to) ?? null);
    return {
      id: raw.id,
      author: displayName(findUser(state, raw.author_id), raw.author_id),
      content: editableContent(state, raw),
      edited: raw.edited === true,
      pinned: raw.pinned === true,
      reply,
      replyMissing: raw.reply_to !== null && raw.reply_to !== undefined && reply === null,
      attachments: (raw.attachments ?? []).map((file: Attachment) => ({
        id: file.id,
        filename: file.filename,
        contentType: file.content_type,
        size: file.size_bytes,
        reference: attachmentReference(server, file.id),
        spoiler: file.spoiler === true,
        dataUri: null,
      })),
      reactions: reactionChips(raw.reactions ?? []).map((chip) => ({
        emoji: reactionLabel(chip.emoji),
        count: chip.count,
        burst: chip.burst,
      })),
      spoiler: "spoiler" in raw && raw.spoiler === true,
    };
  }

  async function dataUriOf(file: Attachment): Promise<string | null> {
    const url = absoluteUrl(file.url);
    if (url === null) {
      return null;
    }
    try {
      const response = await fetch(url, { credentials: "omit" });
      if (!response.ok) {
        return null;
      }
      const blob = await response.blob();
      return await new Promise<string | null>((resolve) => {
        const reader = new FileReader();
        reader.onload = () => resolve(typeof reader.result === "string" ? reader.result : null);
        reader.onerror = () => resolve(null);
        reader.readAsDataURL(blob);
      });
    } catch {
      return null;
    }
  }

  async function run(): Promise<void> {
    if (busy) {
      return;
    }
    cancelled = false;
    notice = null;
    failure = null;
    fetched = 0;
    imagesDone = 0;
    imagesTotal = 0;
    phase = "reading";
    const thread =
      target.kind === "thread"
        ? await request<ThreadInfo>("GET", `/threads/${idSegment(target.threadId)}`).catch(() => null)
        : null;
    const collected: Raw[] = [];
    let before: Id | undefined;
    let more = false;
    try {
      while (collected.length < limit && !cancelled) {
        const page = await fetchPage(before);
        if (page.length === 0) {
          more = false;
          break;
        }
        collected.push(...page);
        fetched = collected.length;
        before = page.reduce(
          (oldest, message) => (BigInt(message.id) < BigInt(oldest) ? message.id : oldest),
          page[0].id,
        );
        more = page.length >= ARCHIVE_PAGE;
        if (!more) {
          break;
        }
      }
    } catch {
      failure = "L'historique n'a pas pu être lu entièrement ; l'archive contient ce qui a été reçu.";
    }
    if (closed) {
      return;
    }
    const ordered = collected
      .sort((left, right) => (BigInt(left.id) < BigInt(right.id) ? -1 : 1))
      .slice(-limit);
    const starterId = thread?.starter_message_id ?? null;
    if (target.kind === "thread" && starterId !== null && !ordered.some((raw) => raw.id === starterId)) {
      const around = await listMessages(target.channelId, { around: starterId }, 1).catch(() => []);
      const starter = around.find((raw) => raw.id === starterId);
      if (starter !== undefined) {
        ordered.unshift(starter);
      }
    }
    const truncated = cancelled || more || collected.length > limit;
    const server = (getBaseUrl() || location.origin).replace(/\/+$/, "");
    const authors = new Map<Id, { author: string; excerpt: string }>();
    for (const raw of ordered) {
      authors.set(raw.id, {
        author: displayName(findUser($app, raw.author_id), raw.author_id),
        excerpt: "spoiler" in raw && raw.spoiler === true ? "Spoiler" : archiveExcerpt(editableContent($app, raw)),
      });
    }
    const meta = await buildMeta(ordered.length, truncated, server, thread);
    const options = {
      formatTime: (ms: number) => new Date(ms).toLocaleString("fr-FR", { dateStyle: "short", timeStyle: "short" }),
    };
    const html = format === "html";
    const embedding = html && embedImages;
    const budget = createEmbedBudget();
    if (embedding) {
      imagesTotal = ordered.reduce(
        (total, raw) =>
          total + (raw.attachments ?? []).filter((file) => (file.content_type ?? "").startsWith("image/")).length,
        0,
      );
      phase = "images";
    } else {
      phase = "writing";
    }
    const parts: BlobPart[] = [html ? htmlHeader(meta, options) : markdownHeader(meta, options)];
    for (let start = 0; start < ordered.length; start += ARCHIVE_PAGE) {
      const chunk = ordered.slice(start, start + ARCHIVE_PAGE);
      const archived = chunk.map((raw) => toArchive(raw, authors, server));
      if (embedding && !cancelled) {
        for (let index = 0; index < chunk.length; index += 1) {
          const files = chunk[index].attachments ?? [];
          for (let position = 0; position < files.length; position += 1) {
            const file = files[position];
            if (!(file.content_type ?? "").startsWith("image/")) {
              continue;
            }
            if (!cancelled && budget.admits(file.content_type, file.size_bytes)) {
              archived[index].attachments[position].dataUri = await dataUriOf(file);
            }
            imagesDone += 1;
          }
        }
      }
      parts.push(new Blob([html ? htmlMessages(archived, options) : markdownMessages(archived, options)]));
    }
    if (html) {
      parts.push(htmlFooter());
    }
    if (closed) {
      return;
    }
    saveBlob(
      new Blob(parts, { type: html ? "text/html;charset=utf-8" : "text/markdown;charset=utf-8" }),
      archiveFilename(meta, format),
    );
    notice = `${ordered.length} message${ordered.length > 1 ? "s" : ""} exporté${ordered.length > 1 ? "s" : ""} en ${
      html ? "HTML" : "Markdown"
    }${embedding ? `, ${imagesDone} image${imagesDone > 1 ? "s" : ""} parcourue${imagesDone > 1 ? "s" : ""}` : ""}${
      cancelled ? " (export interrompu)" : ""
    }.`;
    phase = "idle";
  }

  function onKey(event: KeyboardEvent): void {
    if (!inline && event.key === "Escape" && !busy) {
      onclose?.();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet form()}
  <fieldset class="ui-section first" disabled={busy}>
    <legend>Format</legend>
    <div class="formats" role="radiogroup" aria-label="Format de l'archive">
      <label class="format" class:chosen={format === "html"}>
        <input type="radio" name="archive-format" value="html" bind:group={format} data-testid="export-format-html" />
        <strong>HTML autonome</strong>
        <span>Page stylisée rcord, lisible hors ligne, sans script ni ressource externe.</span>
      </label>
      <label class="format" class:chosen={format === "markdown"}>
        <input
          type="radio"
          name="archive-format"
          value="markdown"
          bind:group={format}
          data-testid="export-format-markdown"
        />
        <strong>Markdown (.md)</strong>
        <span>Texte propre : métadonnées, horodatages, auteurs, réponses et liens des pièces jointes.</span>
      </label>
    </div>
    <label class="check">
      <input type="checkbox" bind:checked={embedImages} disabled={format !== "html"} data-testid="export-embed" />
      Embarquer les images dans le fichier (4 Mo par image, 40 Mo au total)
    </label>
    <label class="ui-form-label">
      Messages au plus
      <RcordSelect
        testid="export-modal-limit"
        bind:value={limit}
        options={ARCHIVE_LIMITS.map((value) => ({ value, label: value.toLocaleString("fr-FR") }))}
      />
    </label>
    <p class="ui-hint">
      L'archive est fabriquée sur cet appareil avec vos droits de lecture : seuls les messages que vous pouvez lire y
      figurent et rien n'est envoyé ailleurs.
    </p>
  </fieldset>
  {#if busy}
    <div class="progress" data-testid="export-progress">
      {#if phase === "reading"}
        <span>Lecture de l'historique… {fetched} message{fetched > 1 ? "s" : ""}</span>
        <progress max={limit} value={Math.min(fetched, limit)}></progress>
      {:else if phase === "images"}
        <span>Images : {imagesDone} / {imagesTotal}</span>
        <progress max={Math.max(imagesTotal, 1)} value={imagesDone}></progress>
      {:else}
        <span>Écriture du fichier…</span>
        <progress></progress>
      {/if}
    </div>
  {/if}
  <div class="ui-actions">
    <button type="button" class="button-primary" disabled={busy} data-testid="export-start" onclick={() => void run()}>
      <Icon name="download" size={16} />
      Exporter l'archive
    </button>
    {#if busy}
      <button type="button" class="button-ghost" onclick={() => (cancelled = true)}>Interrompre</button>
    {/if}
  </div>
  {#if notice}
    <p class="ui-alert success" role="status" data-testid="export-modal-notice">{notice}</p>
  {/if}
  {#if failure}
    <p class="ui-alert warning" role="status">{failure}</p>
  {/if}
{/snippet}

{#if inline}
  <div class="inline" data-testid="export-inline">
    {@render form()}
  </div>
{:else}
  <div class="ui-overlay">
    <button type="button" class="ui-backdrop" aria-label="Fermer l'export" onclick={() => !busy && onclose?.()}></button>
    <div
      class="ui-dialog panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby="export-title"
      data-testid="export-modal"
      use:focusTrap
    >
      <header class="ui-dialog-head">
        <span class="ui-dialog-mark" aria-hidden="true"><Icon name="download" size={20} /></span>
        <div class="ui-dialog-titles">
          <h2 class="ui-dialog-title" id="export-title">Exporter l'archive</h2>
          <p class="ui-dialog-subtitle">{title}</p>
        </div>
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" disabled={busy} onclick={() => onclose?.()}>
          <Icon name="close" size={18} />
        </button>
      </header>
      <div class="ui-dialog-body">
        {@render form()}
      </div>
    </div>
  </div>
{/if}

<style>
  .panel {
    width: min(520px, calc(100vw - 32px));
  }
  .inline {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  .formats {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
    gap: 8px;
  }
  .format {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    background-color: var(--bg-secondary);
    cursor: pointer;
  }
  .format.chosen {
    border-color: var(--brand);
    background-color: var(--bg-accent-faint);
  }
  .format input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }
  .format strong {
    color: var(--text-strong);
    font-size: 0.875rem;
  }
  .format span {
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.8125rem;
  }
  .progress {
    display: flex;
    flex-direction: column;
    gap: 6px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  progress {
    width: 100%;
    height: 6px;
    accent-color: var(--brand);
  }
</style>
