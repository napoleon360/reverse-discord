<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import type { Channel } from "../lib/api";
  import Icon from "./Icon.svelte";
  import { escapeLayer } from "../lib/escapeStack";
  import { portal } from "../lib/portal";
  import PublicName from "./PublicName.svelte";

  type Props = { channel: Channel; compact?: boolean };

  let { channel, compact = false }: Props = $props();

  const uid = $props.id();
  let open = $state(false);

  function close(): void {
    open = false;
  }
</script>

{#if compact}
  <button
    type="button"
    class="mark"
    title="Public sur le web : en savoir plus"
    aria-label="Public sur le web : en savoir plus"
    aria-haspopup="dialog"
    data-testid="public-mark"
    onclick={() => (open = true)}
  >
    <Icon name="globe" size={14} /><span>Public sur le web</span>
  </button>
{:else}
  <p class="note" data-testid="public-note">
    <span class="said">
      <Icon name="globe" size={14} /><span>Public sur le web : tout le monde peut lire ce que vous écrivez ici.</span>
    </span>
    <button type="button" class="link" aria-haspopup="dialog" data-testid="public-note-more" onclick={() => (open = true)}>
      Choisir mon nom
    </button>
  </p>
{/if}

{#if open}
  <div class="ui-overlay" use:portal use:escapeLayer={close}>
    <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={close}></button>
    <div
      class="ui-dialog panel"
      role="dialog"
      aria-modal="true"
      aria-labelledby={`${uid}-title`}
      data-testid="public-dialog"
      use:focusTrap
    >
      <header class="ui-dialog-head">
        <span class="ui-dialog-mark" aria-hidden="true"><Icon name="globe" size={20} /></span>
        <div class="ui-dialog-titles">
          <h2 class="ui-dialog-title" id={`${uid}-title`}>« {channel.name} » est public sur le web</h2>
        </div>
        <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={close}>
          <Icon name="close" size={18} />
        </button>
      </header>
      <div class="body">
        <ul>
          <li>Une personne sans compte peut lire les messages écrits dans ce salon depuis son ouverture, et leurs images.</li>
          <li>Votre avatar, vos réactions et les fils n'y paraissent jamais.</li>
          <li>Un message supprimé quitte la page aussitôt ; un moteur de recherche peut en garder une copie un temps.</li>
        </ul>
        <PublicName guildId={channel.guild_id} />
      </div>
    </div>
  </div>
{/if}

<style>
  .mark,
  .note {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--rcord-text-warning);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .mark {
    flex: none;
    min-height: 28px;
    padding: 4px 8px;
    border: 1px solid currentColor;
    border-radius: 6px;
    background-color: transparent;
    cursor: pointer;
  }
  .mark:hover {
    background-color: var(--rcord-bg-hover);
  }
  .note {
    display: flex;
    flex-wrap: wrap;
    margin: 0;
    padding: 4px 16px;
  }
  .said {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }
  .link {
    padding: 4px;
    border: 0;
    background: none;
    color: var(--rcord-text-link);
    font: inherit;
    text-decoration: underline;
    cursor: pointer;
  }
  .panel {
    width: min(480px, 100%);
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 16px;
    overflow-y: auto;
  }
  ul {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding-left: 16px;
    font-size: 0.875rem;
  }
  @media (max-width: 767px) {
    .mark span {
      display: none;
    }
    .mark,
    .link {
      min-width: 44px;
      min-height: 44px;
      justify-content: center;
    }
  }
</style>
