<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { escapeLayer } from "../lib/escapeStack";
  import { linkHost, maskedLinkMismatch } from "../lib/chatV2";
  import { TRUSTED_HOSTS_KEY } from "../lib/chatOverlay";
  import { leadsToInvite } from "../lib/inviteCover";
  import { streamer } from "../lib/streamerMode";
  import { app } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { url: string; label: string; onclose: () => void };

  let props: Props = $props();
  const url = untrack(() => props.url);
  const label = untrack(() => props.label);
  const host = linkHost(url);
  const mismatch = maskedLinkMismatch(label, url);
  const hidden = $derived($streamer.hideInvites && (leadsToInvite(url) || leadsToInvite(label)));

  let trust = $state(false);
  const sheltered = $derived($app.safety?.protected === true);

  function remember(): void {
    if (!trust) {
      return;
    }
    try {
      const listed: unknown = JSON.parse(localStorage.getItem(TRUSTED_HOSTS_KEY) ?? "[]");
      const hosts = Array.isArray(listed) ? listed.filter((entry): entry is string => typeof entry === "string") : [];
      if (!hosts.includes(host.toLowerCase())) {
        localStorage.setItem(TRUSTED_HOSTS_KEY, JSON.stringify([...hosts, host.toLowerCase()].slice(-200)));
      }
    } catch {
      return;
    }
  }

  function proceed(): void {
    remember();
    props.onclose();
  }

  function leave(): void {
    window.open(url, "_blank", "noopener,noreferrer");
    proceed();
  }

  function close(): void {
    props.onclose();
  }
</script>

<div class="ui-overlay link-layer" data-rcord-protected="link">
  <button type="button" class="ui-backdrop" aria-label="Fermer" onclick={() => props.onclose()}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="link-confirm-title"
    data-testid="link-confirm"
    data-link-confirm
    use:focusTrap
    use:escapeLayer={close}
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="external" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="link-confirm-title">Vous quittez rcord</h2>
        <p class="ui-dialog-subtitle">{sheltered ? "Compte protégé : vérifiez l'adresse du site" : "Ce lien masqué mène vers un site extérieur."}</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={() => props.onclose()}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body">
      <p class="target">Domaine réel : <strong data-testid="link-confirm-host">{host}</strong></p>
      <p class="address" data-testid="link-confirm-url">{hidden ? "Invitation masquée pendant le mode streamer." : url}</p>
      {#if mismatch}
        <p class="ui-alert danger" role="alert" data-testid="link-confirm-mismatch">
          Attention : le texte affiche {hidden ? "une autre adresse" : `« ${label} »`} mais le lien mène vers {host}.
        </p>
      {/if}
      {#if !sheltered}
        <label class="trust">
          <input type="checkbox" bind:checked={trust} data-testid="link-confirm-trust" />
          Faire confiance à {host} et ne plus demander
        </label>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" onclick={() => props.onclose()}>Annuler</button>
      {#if hidden}
        <button type="button" class="button-primary" data-testid="link-confirm-go" onclick={leave}>Continuer vers le site</button>
      {:else}
        <a
          class="button-primary go"
          href={url}
          target="_blank"
          rel="noopener noreferrer nofollow"
          data-testid="link-confirm-go"
          onclick={proceed}
        >
          Continuer vers le site
        </a>
      {/if}
    </footer>
  </div>
</div>

<style>
  .link-layer {
    z-index: calc(var(--z-modal) + 40);
  }
  .panel {
    width: min(460px, 100%);
  }
  .target {
    margin: 0 0 6px;
    color: var(--text-normal);
  }
  .address {
    margin: 0 0 12px;
    padding: 8px 10px;
    overflow-wrap: anywhere;
    border-radius: var(--radius-md);
    background-color: var(--surface-inset);
    color: var(--text-muted);
    font-family: var(--font-mono, monospace);
    font-size: 0.8125rem;
  }
  .trust {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
    color: var(--text-muted);
    font-size: 0.8125rem;
  }
  .go {
    text-decoration: none;
  }
</style>
