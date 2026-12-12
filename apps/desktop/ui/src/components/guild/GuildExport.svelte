<script lang="ts">
  import { untrack } from "svelte";
  import { listMessages } from "../../lib/api";
  import type { Id, Message } from "../../lib/api";
  import { saveBlob } from "../../lib/download";
  import { displayName } from "../../lib/format";
  import { app, findUser } from "../../lib/store";
  import RcordSelect from "../RcordSelect.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  const PAGE = 100;
  const LIMITS: readonly number[] = [500, 2000, 10000];

  let channelId = $state<string>(
    untrack(() => $app.channels.find((channel) => channel.guild_id === guildId && channel.kind === "text")?.id ?? ""),
  );
  let limit = $state(2000);
  let busy = $state(false);
  let fetched = $state(0);
  let notice = $state<string | null>(null);
  let failure = $state<string | null>(null);
  let cancelled = false;

  const channels = $derived(
    $app.channels
      .filter((channel) => channel.guild_id === guildId && channel.kind === "text")
      .sort((left, right) => left.position - right.position),
  );
  const guild = $derived($app.guilds.find((entry) => entry.id === guildId) ?? null);

  function slug(value: string): string {
    return value
      .normalize("NFD")
      .replace(/[̀-ͯ]/g, "")
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, 40);
  }

  async function run(): Promise<void> {
    const channel = channels.find((entry) => entry.id === channelId);
    if (channel === undefined || busy) {
      return;
    }
    busy = true;
    cancelled = false;
    fetched = 0;
    notice = null;
    failure = null;
    const collected: Message[] = [];
    let before: Id | undefined;
    try {
      while (collected.length < limit && !cancelled) {
        const page = await listMessages(channel.id, before === undefined ? {} : { before }, PAGE);
        if (page.length === 0) {
          break;
        }
        collected.push(...page);
        fetched = collected.length;
        before = page.reduce((oldest, message) => (BigInt(message.id) < BigInt(oldest) ? message.id : oldest), page[0].id);
        if (page.length < PAGE) {
          break;
        }
      }
    } catch {
      failure = "L'historique n'a pas pu être lu entièrement ; l'export contient ce qui a été reçu.";
    }
    const messages = collected
      .slice(0, limit)
      .sort((left, right) => (BigInt(left.id) < BigInt(right.id) ? -1 : 1))
      .map((message) => ({
        id: message.id,
        author_id: message.author_id,
        author: displayName(findUser($app, message.author_id), message.author_id),
        content: message.content,
        edited: message.edited,
        reply_to: message.reply_to,
        pinned: message.pinned === true,
        spoiler: message.spoiler === true,
        attachments: (message.attachments ?? []).map((attachment) => ({
          id: attachment.id,
          filename: attachment.filename,
          spoiler: attachment.spoiler === true,
        })),
      }));
    const archive = {
      format: "rcord-channel-archive",
      version: 1,
      exported_at: new Date().toISOString(),
      guild: { id: guildId, name: guild?.name ?? "" },
      channel: { id: channel.id, name: channel.name, topic: channel.topic ?? null },
      count: messages.length,
      messages,
    };
    saveBlob(
      new Blob([JSON.stringify(archive, null, 2)], { type: "application/json" }),
      `rcord-${slug(guild?.name ?? "serveur")}-${slug(channel.name)}.json`,
    );
    notice = `${messages.length} message${messages.length > 1 ? "s" : ""} exporté${messages.length > 1 ? "s" : ""}${cancelled ? " (export interrompu)" : ""}.`;
    busy = false;
  }
</script>

<div class="pane" data-testid="guild-panel-export">
  <fieldset class="ui-section first" disabled={busy}>
    <legend>Export d'archives</legend>
    <p class="ui-hint">
      Télécharge l'historique d'un salon texte dans un fichier JSON, sur cet appareil, avec vos droits de lecture :
      rien n'est envoyé ailleurs. Les pièces jointes sont listées par leur nom, sans leur contenu.
    </p>
    {#if channels.length === 0}
      <p class="ui-empty">Aucun salon texte dans ce serveur.</p>
    {:else}
      <label class="ui-form-label">
        Salon
        <RcordSelect
          testid="export-channel"
          bind:value={channelId}
          options={channels.map((channel) => ({ value: channel.id as string, label: `# ${channel.name}` }))}
        />
      </label>
      <label class="ui-form-label">
        Messages au plus
        <RcordSelect
          testid="export-limit"
          bind:value={limit}
          options={LIMITS.map((value) => ({ value, label: value.toLocaleString("fr-FR") }))}
        />
      </label>
    {/if}
  </fieldset>
  <div class="ui-actions">
    <button type="button" class="button-primary" disabled={busy || channels.length === 0} data-testid="export-run" onclick={() => void run()}>
      {busy ? `Lecture… ${fetched} messages` : "Exporter en JSON"}
    </button>
    {#if busy}
      <button type="button" class="button-ghost" onclick={() => (cancelled = true)}>Interrompre</button>
    {/if}
  </div>
  {#if notice}
    <p class="ui-alert success" role="status" data-testid="export-notice">{notice}</p>
  {/if}
  {#if failure}
    <p class="ui-alert warning" role="status">{failure}</p>
  {/if}
  {#if channelId !== ""}
    <section class="archive" aria-labelledby="archive-formats-title">
      <h3 class="ui-label" id="archive-formats-title">Archive lisible : Markdown ou HTML autonome</h3>
      {#key channelId}
        {#await import("../ExportModal.svelte") then loaded}
          <loaded.default target={{ kind: "channel", guildId, channelId }} inline />
        {:catch}
          <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Export indisponible hors ligne : reconnectez-vous puis réessayez.</p>
        {/await}
      {/key}
    </section>
  {/if}
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 16px;
    min-width: 0;
  }
  .archive {
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 12px;
    border-top: 1px solid var(--border-subtle);
  }
</style>
