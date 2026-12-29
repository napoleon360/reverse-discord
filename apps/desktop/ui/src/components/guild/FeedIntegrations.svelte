<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { FEEDS_PER_GUILD, feedSource, feedStatus } from "../../lib/feedSources";
  import type { GithubFeed } from "../../lib/feedSources";
  import { checkFeed, createFeed, deleteFeed, listFeeds, updateFeed } from "../../lib/serverTools";
  import type { ChannelFeed } from "../../lib/serverTools";
  import { app } from "../../lib/store";
  import { codeFailure } from "../../lib/sharedActions";
  import { UNSEEN_ROOM, UNSEEN_ROOM_LABEL } from "../../lib/unseenRoom";
  import RcordSelect from "../RcordSelect.svelte";

  type Props = { guildId: Id };

  let { guildId }: Props = $props();

  let feeds = $state<ChannelFeed[]>([]);
  let address = $state("");
  let mode = $state<GithubFeed>("releases");
  let channelId = $state<Id>("");
  let busy = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);

  const textChannels = $derived(
    $app.channels.filter((channel) => channel.guild_id === guildId && channel.kind === "text"),
  );
  const choices = $derived(textChannels.map((channel) => ({ value: channel.id, label: `# ${channel.name}` })));
  const source = $derived(feedSource(address, mode));
  const full = $derived(feeds.length >= FEEDS_PER_GUILD);

  const FEED_FAILURES: Readonly<Record<number, string>> = {
    40072: "Adresse refusée : seules les adresses https publiques sont suivies (pas de réseau local ni d'adresse privée).",
    40073: `Ce serveur suit déjà ${FEEDS_PER_GUILD} flux, le maximum.`,
    40074: "Le flux n'a pas pu être lu",
  };

  function reason(error: unknown): string {
    if (!(error instanceof ApiError)) {
      return "La requête n'a pas abouti.";
    }
    const known = error.code === null ? undefined : FEED_FAILURES[error.code];
    if (error.code === 40074 && known !== undefined) {
      return `${known} (${error.message}).`;
    }
    return known ?? codeFailure(error) ?? error.message;
  }

  function channelName(target: Id): string {
    return $app.channels.find((channel) => channel.id === target)?.name ?? "salon supprimé";
  }

  async function refresh(): Promise<void> {
    try {
      feeds = await listFeeds(guildId);
    } catch (error) {
      failure = reason(error);
    }
  }

  onMount(() => {
    void refresh();
  });

  $effect(() => {
    if (channelId === "" && textChannels.length > 0) {
      channelId = textChannels[0].id;
    }
  });

  async function run(work: () => Promise<void>): Promise<void> {
    busy = true;
    failure = null;
    notice = null;
    try {
      await work();
    } catch (error) {
      failure = reason(error);
    } finally {
      busy = false;
    }
  }

  function add(event: SubmitEvent): void {
    event.preventDefault();
    if (source.kind === "invalid" || channelId === "") {
      return;
    }
    void run(async () => {
      const created = await createFeed(guildId, channelId, address.trim(), mode);
      feeds = [...feeds, created];
      address = "";
      notice = `Flux « ${created.title || created.normalized_url} » suivi dans #${channelName(created.channel_id)}. Les prochains articles y seront publiés.`;
    });
  }

  function check(feed: ChannelFeed): void {
    void run(async () => {
      const result = await checkFeed(guildId, feed.id);
      notice = result.not_modified
        ? "Rien de nouveau : le site a répondu « non modifié »."
        : `${result.posted} nouvel${result.posted > 1 ? "les" : ""} publication${result.posted > 1 ? "s" : ""}.`;
      await refresh();
    });
  }

  function revive(feed: ChannelFeed): void {
    void run(async () => {
      const updated = await updateFeed(guildId, feed.id, { enabled: true });
      feeds = feeds.map((entry) => (entry.id === updated.id ? updated : entry));
    });
  }

  function remove(feed: ChannelFeed): void {
    void run(async () => {
      await deleteFeed(guildId, feed.id);
      feeds = feeds.filter((entry) => entry.id !== feed.id);
    });
  }
</script>

<fieldset class="ui-section" data-testid="feed-integrations">
  <legend>Flux GitHub et RSS · {feeds.length} / {FEEDS_PER_GUILD}</legend>
  <p class="ui-hint">
    Collez l'adresse d'un dépôt GitHub ou d'un flux RSS/Atom en https. Le serveur relève le flux toutes les 15
    minutes (requête conditionnelle, aucun octet quand rien ne change) et publie chaque nouvel article une seule fois
    avec le badge FLUX. Les adresses privées ou locales sont refusées.
  </p>
  <form class="feed-form" onsubmit={add}>
    <label class="ui-form-label">
      Adresse
      <input
        type="url"
        bind:value={address}
        placeholder="https://github.com/propriétaire/dépôt ou https://site.example/feed.xml"
        maxlength="2048"
        disabled={busy || full}
        data-testid="feed-url"
      />
    </label>
    {#if source.kind === "github"}
      <div class="modes" role="radiogroup" aria-label="Contenu GitHub suivi">
        <label>
          <input type="radio" name="github-mode" value="releases" bind:group={mode} data-testid="feed-mode-releases" />
          Versions publiées
        </label>
        <label>
          <input type="radio" name="github-mode" value="commits" bind:group={mode} data-testid="feed-mode-commits" />
          Commits
        </label>
      </div>
      <p class="ui-hint" data-testid="feed-preview">Flux suivi : {source.url}</p>
    {:else if source.kind === "invalid" && address.trim() !== ""}
      <p class="ui-hint warning" data-testid="feed-invalid">{source.reason}</p>
    {/if}
    <label class="ui-form-label">
      Salon de publication
      <RcordSelect testid="feed-channel" bind:value={channelId} options={choices} />
    </label>
    <div class="ui-actions">
      <button
        type="submit"
        class="button-primary"
        disabled={busy || full || source.kind === "invalid" || channelId === ""}
        data-testid="feed-add"
      >
        Suivre ce flux
      </button>
    </div>
  </form>
  {#if notice !== null}
    <p class="ui-alert success" role="status" data-testid="feed-notice">{notice}</p>
  {/if}
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="feed-error">{failure}</p>
  {/if}
  {#if feeds.length > 0}
    <ul class="feeds">
      {#each feeds as feed (feed.id)}
        <li class:disabled={feed.disabled} data-testid="feed-row">
          <span class="feed-text">
            <strong>{feed.title || feed.normalized_url}</strong>
            <span class="meta">
              {feed.kind === "rss" ? "RSS/Atom" : feed.kind === "github_releases" ? "GitHub · versions" : "GitHub · commits"}
              · {feed.channel_id === UNSEEN_ROOM ? UNSEEN_ROOM_LABEL : `#${channelName(feed.channel_id)}`} · {feedStatus(feed)}
            </span>
          </span>
          {#if feed.disabled}
            <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="feed-revive" onclick={() => revive(feed)}>
              Réactiver
            </button>
          {:else}
            <button type="button" class="button-quiet ui-compact" disabled={busy} data-testid="feed-check" onclick={() => check(feed)}>
              Vérifier maintenant
            </button>
          {/if}
          <button type="button" class="button-ghost ui-compact" disabled={busy} data-testid="feed-remove" onclick={() => remove(feed)}>
            Supprimer
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</fieldset>

<style>
  .feed-form {
    display: grid;
    gap: 10px;
  }
  .modes {
    display: flex;
    gap: 16px;
    flex-wrap: wrap;
  }
  .modes label {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .warning {
    color: var(--text-warning);
  }
  .feeds {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .feeds li {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 10px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
    flex-wrap: wrap;
  }
  .feeds li.disabled {
    opacity: 0.7;
  }
  .feed-text {
    display: grid;
    flex: 1;
    min-width: 12rem;
  }
  .meta {
    color: var(--text-muted);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
  }
</style>
