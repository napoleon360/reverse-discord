<script lang="ts">
  import { onDestroy } from "svelte";
  import { ApiError, idSegment, request } from "../lib/api";
  import { guardMaskedLink } from "../lib/chatOverlay";
  import {
    POPOUT_CONNECTIONS,
    connectionError,
    metadataLine,
    providerInfo,
    readConnections,
    readPublicConnections,
    readUserConnection,
    riotIdParts,
    taggedLabel,
  } from "../lib/connections";
  import type { PublicConnection } from "../lib/connections";
  import ConnectionMark from "./ConnectionMark.svelte";
  import Icon from "./Icon.svelte";

  type Props = {
    raw: unknown[];
    self?: boolean;
    compact?: boolean;
    onadd?: () => void;
    onmore?: () => void;
    testid?: string;
  };

  let { raw, self = false, compact = false, onadd, onmore, testid = "profile-connections" }: Props = $props();

  const uid = $props.id();
  const COPIED_MS = 2000;

  let overrides = $state<Record<string, PublicConnection>>({});
  let open = $state<string | null>(null);
  let refreshable = $state<Set<string> | null>(null);
  let ownFailed = $state(false);
  let busy = $state<string | null>(null);
  let failures = $state<Record<string, string>>({});
  let copied = $state<string | null>(null);
  let copyKind = $state("Riot ID");
  let copyFailed = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  const connections = $derived(
    readPublicConnections(raw).map((connection) => overrides[connection.id] ?? connection),
  );
  const shown = $derived(compact ? connections.slice(0, POPOUT_CONNECTIONS) : connections);
  const hidden = $derived(connections.length - shown.length);

  onDestroy(() => {
    if (copyTimer !== null) {
      clearTimeout(copyTimer);
    }
  });

  async function loadOwn(): Promise<void> {
    if (!self || refreshable !== null) {
      return;
    }
    try {
      const own = readConnections(await request<unknown>("GET", "/users/@me/connections"));
      refreshable = new Set(own.filter((entry) => entry.refreshable).map((entry) => entry.id));
      ownFailed = false;
    } catch {
      ownFailed = true;
    }
  }

  function toggle(connection: PublicConnection): void {
    open = open === connection.id ? null : connection.id;
    if (open !== null) {
      void loadOwn();
    }
  }

  function setFailure(id: string, message: string | null): void {
    const next = { ...failures };
    if (message === null) {
      delete next[id];
    } else {
      next[id] = message;
    }
    failures = next;
  }

  async function refresh(connection: PublicConnection): Promise<void> {
    if (busy !== null) {
      return;
    }
    busy = connection.id;
    setFailure(connection.id, null);
    try {
      const updated = readUserConnection(
        await request<unknown>("POST", `/users/@me/connections/${idSegment(connection.id)}/refresh`, {}),
      );
      if (updated !== null) {
        overrides = {
          ...overrides,
          [connection.id]: {
            id: updated.id,
            provider: updated.provider,
            name: updated.name,
            profile_url: updated.profile_url,
            verified: true,
            metadata: updated.show_metadata ? updated.metadata : null,
          },
        };
      }
    } catch (error) {
      setFailure(
        connection.id,
        error instanceof ApiError ? connectionError(error.code, error.status) : connectionError(null, 0),
      );
    } finally {
      busy = null;
    }
  }

  async function copyTagged(connection: PublicConnection, kind: string): Promise<void> {
    if (copyTimer !== null) {
      clearTimeout(copyTimer);
    }
    copyKind = kind;
    try {
      await navigator.clipboard.writeText(connection.name);
      copied = connection.id;
      copyFailed = false;
    } catch {
      copied = null;
      copyFailed = true;
    }
    copyTimer = setTimeout(() => {
      copied = null;
      copyFailed = false;
      copyTimer = null;
    }, COPIED_MS);
  }
</script>

{#if connections.length > 0 || (self && onadd !== undefined)}
  <section class="connections" class:compact data-testid={testid} aria-labelledby={`${uid}-title`}>
    <h3 id={`${uid}-title`}>Connexions</h3>
    {#if connections.length > 0}
      <ul class="list">
        {#each shown as connection (connection.id)}
          {@const info = providerInfo(connection.provider)}
          {@const line = metadataLine(connection.provider, connection.metadata)}
          {@const kind = taggedLabel(connection.provider)}
          {@const riot = kind === null ? null : riotIdParts(connection.name)}
          {@const expanded = open === connection.id}
          {@const drawer = `${uid}-drawer-${connection.id}`}
          <li class="item" data-testid="profile-connection" data-provider={connection.provider}>
            <div class="row">
              <ConnectionMark provider={connection.provider} size={16} />
              <span class="text">
                {#if connection.profile_url}
                  {@const url = connection.profile_url}
                  <a
                    class="name"
                    href={url}
                    target="_blank"
                    rel="noopener noreferrer"
                    aria-label={`${connection.name}, compte ${info.label} vérifié (site extérieur)`}
                    data-testid="profile-connection-link"
                    onclick={(event) => guardMaskedLink(event, url, connection.name)}
                  >
                    <span class="label">{connection.name}</span>
                    <span class="badge" title="Compte vérifié"><Icon name="verified" size={14} /></span>
                    <span class="arrow" aria-hidden="true"><Icon name="external" size={14} /></span>
                  </a>
                {:else}
                  <span class="name">
                    {#if riot}
                      <span class="label" data-testid="profile-connection-name">{riot.game}<span class="tag">#{riot.tag}</span></span>
                    {:else}
                      <span class="label" data-testid="profile-connection-name">{connection.name}</span>
                    {/if}
                    <span class="badge" title="Compte vérifié"><Icon name="verified" size={14} /></span>
                  </span>
                {/if}
                {#if !compact && line}
                  <span class="meta" data-testid="profile-connection-meta">{line}</span>
                {/if}
              </span>
              {#if riot && kind}
                <button
                  type="button"
                  class="icon"
                  aria-label={`Copier le ${kind} ${connection.name}`}
                  title={`Copier le ${kind}`}
                  data-testid="profile-connection-copy"
                  onclick={() => void copyTagged(connection, kind)}
                >
                  <Icon name={copied === connection.id ? "check" : "copy"} size={14} />
                </button>
              {/if}
              <button
                type="button"
                class="icon"
                aria-expanded={expanded}
                aria-controls={drawer}
                aria-label={`${expanded ? "Masquer" : "Afficher"} les détails de ${info.label}`}
                title={expanded ? "Masquer les détails" : "Afficher les détails"}
                data-testid="profile-connection-details"
                onclick={() => toggle(connection)}
              >
                <span class="chevron" class:turned={expanded}><Icon name="chevron-down" size={14} /></span>
              </button>
            </div>
            {#if expanded}
              <div class="drawer" id={drawer} data-testid="profile-connection-drawer">
                <p class="drawer-line">Compte {info.label} vérifié par le service lui-même.</p>
                {#if line}
                  <p class="drawer-line" data-testid="profile-connection-drawer-meta">{line}</p>
                {/if}
                {#if self}
                  {#if refreshable?.has(connection.id)}
                    <button
                      type="button"
                      class="button-secondary ui-compact refresh"
                      disabled={busy !== null}
                      data-testid="profile-connection-refresh"
                      onclick={() => void refresh(connection)}
                    >
                      <Icon name="refresh" size={14} />
                      {busy === connection.id ? "Actualisation…" : "Actualiser"}
                    </button>
                  {:else if ownFailed}
                    <p class="drawer-line">L'actualisation n'est pas disponible hors ligne.</p>
                  {/if}
                {/if}
                {#if failures[connection.id]}
                  <p class="ui-alert danger" role="alert" data-testid="profile-connection-error">{failures[connection.id]}</p>
                {/if}
              </div>
            {/if}
          </li>
        {/each}
      </ul>
      {#if hidden > 0 && onmore !== undefined}
        <button type="button" class="more" data-testid="profile-connections-more" onclick={onmore}>
          Voir {hidden > 1 ? `les ${hidden} autres connexions` : "l'autre connexion"}
        </button>
      {/if}
    {/if}
    <span class="sr-only" aria-live="polite" data-testid="profile-connection-copied">
      {copied !== null ? `${copyKind} copié dans le presse-papiers.` : copyFailed ? `Copie impossible : sélectionnez le ${copyKind} à la main.` : ""}
    </span>
    {#if self && onadd !== undefined}
      <button type="button" class="more" data-testid="profile-add-connection" onclick={onadd}>
        <span aria-hidden="true">+</span> Ajouter une connexion
      </button>
    {/if}
  </section>
{/if}

<style>
  .connections {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  h3 {
    margin: 0;
    color: var(--rcord-text-strong, var(--text-normal));
    font-size: 0.75rem;
    font-weight: 700;
    letter-spacing: 0.02em;
    text-transform: uppercase;
  }
  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .compact .list {
    gap: 4px;
  }
  .item {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }
  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }
  .text {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .name {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    color: var(--rcord-text-strong, var(--text-normal));
    font-size: 0.875rem;
    font-weight: 600;
    text-decoration: none;
  }
  a.name:hover .label,
  a.name:focus-visible .label {
    text-decoration: underline;
  }
  .label {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .tag {
    color: var(--text-muted);
    font-weight: 500;
  }
  .icon {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    padding: 0;
    border: 0;
    border-radius: var(--rcord-radius-sm, 6px);
    background: none;
    color: var(--text-muted);
    cursor: pointer;
    transition:
      background-color var(--rcord-transition),
      color var(--rcord-transition);
  }
  .icon:hover,
  .icon:focus-visible {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong, var(--text-normal));
  }
  .chevron {
    display: inline-flex;
    transition: transform 0.12s cubic-bezier(0.2, 0, 0, 1);
  }
  .chevron.turned {
    transform: rotate(180deg);
  }
  .badge {
    display: inline-flex;
    flex: none;
    color: var(--rcord-brand);
  }
  .arrow {
    flex: none;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .meta {
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .drawer {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 6px;
    margin-left: 39px;
    padding: 8px 10px;
    border-left: 1px solid var(--rcord-border-subtle);
    background-color: var(--rcord-bg-secondary);
    border-radius: 0 var(--rcord-radius-sm, 6px) var(--rcord-radius-sm, 6px) 0;
  }
  .drawer-line {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.75rem;
    overflow-wrap: anywhere;
  }
  .drawer .ui-alert {
    margin: 0;
  }
  .more {
    align-self: flex-start;
    padding: 4px 0;
    border: 0;
    background: none;
    color: var(--text-link, var(--rcord-brand));
    font: inherit;
    font-size: 0.8125rem;
    font-weight: 600;
    cursor: pointer;
  }
  .more:hover,
  .more:focus-visible {
    text-decoration: underline;
  }
  @media (prefers-reduced-motion: reduce) {
    .chevron {
      transition: none;
    }
  }
  @media (max-width: 767px) {
    .more,
    .name {
      min-height: 44px;
    }
    .icon {
      width: 44px;
      height: 44px;
    }
    .drawer {
      margin-left: 0;
    }
  }
</style>
