<script lang="ts">
  import { untrack } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import type { Id } from "../lib/api";
  import { encryptCalls } from "../lib/callChoice";
  import { SEAL_LIMITS } from "../lib/sealView";
  import { app, dmTitle } from "../lib/store";
  import Icon from "./Icon.svelte";

  type Props = { dmId: Id; onclose: () => void };

  let { dmId, onclose }: Props = $props();

  const dm = $derived($app.dms.find((entry) => entry.id === dmId) ?? null);
  const calling = $derived(Object.values($app.voiceStates).some((presence) => presence.channelId === dmId));
  const online = $derived($app.gatewayStatus === "online");

  let encrypted = $state(untrack(() => dm?.call_encrypted === true));
  let busy = $state(false);

  $effect(() => {
    if (dm === null) {
      onclose();
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    }
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || dm === null) {
      return;
    }
    if (encrypted === (dm.call_encrypted === true)) {
      onclose();
      return;
    }
    busy = true;
    const saved = await encryptCalls(dmId, encrypted);
    busy = false;
    if (saved) {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button type="button" class="ui-backdrop" aria-label="Fermer le choix du chiffrement" onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="call-seal-title"
    data-testid="call-seal-dialog"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="shield" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="call-seal-title">Chiffrement des appels</h2>
        <p class="ui-dialog-subtitle">{dm === null ? "" : dmTitle($app, dm)}</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <form class="form" onsubmit={save}>
      <div class="ui-dialog-body fields">
        <fieldset disabled={busy}>
          <legend>Prochain appel de cette conversation</legend>
          <label class="ui-choice">
            <input type="radio" name="call-seal" checked={!encrypted} onchange={() => (encrypted = false)} data-testid="call-seal-clear" />
            <span>
              <strong>Non chiffré</strong>
              <span class="help">Tous les appareils peuvent y participer.</span>
            </span>
          </label>
          <label class="ui-choice">
            <input type="radio" name="call-seal" checked={encrypted} onchange={() => (encrypted = true)} data-testid="call-seal-encrypted" />
            <span>
              <strong>Chiffré (expérimental)</strong>
              <span class="help">
                Le son et l'image sont chiffrés entre les participants. Un appareil qui ne sait pas chiffrer ne peut pas entrer.
              </span>
            </span>
          </label>
        </fieldset>
        <p class="ui-hint">{SEAL_LIMITS}</p>
        <p class="ui-hint">
          Chaque participant de la conversation peut changer ce choix, et tous le voient.
          {calling ? "L'appel en cours ne change pas." : ""}
        </p>
        {#if !online}
          <p class="ui-alert warning">Le serveur est injoignable : le choix ne peut pas être enregistré pour l'instant.</p>
        {/if}
      </div>
      <footer class="ui-dialog-foot">
        <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
        <button type="submit" class="button-primary" disabled={busy || !online} data-testid="call-seal-save">
          {busy ? "Enregistrement…" : "Enregistrer"}
        </button>
      </footer>
    </form>
  </div>
</div>

<style>
  .panel {
    width: min(460px, 100%);
  }
  .form {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }
  .fields {
    gap: 12px;
  }
  fieldset {
    display: flex;
    flex: none;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
    margin: 0;
    padding: 0;
    border: 0;
  }
  legend {
    margin-bottom: 8px;
    padding: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  .ui-choice {
    display: flex;
    flex: none;
    align-items: flex-start;
    height: auto;
    padding: 10px 12px;
    white-space: normal;
  }
  .ui-choice > span {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .help {
    color: var(--text-muted);
    font-size: 0.75rem;
    font-weight: 400;
    line-height: 1.4;
  }
</style>
