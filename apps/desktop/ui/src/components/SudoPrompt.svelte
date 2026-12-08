<script lang="ts">
  import { onMount, tick } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { request } from "../lib/api";
  import { app } from "../lib/store";
  import { failureText } from "../lib/sharedActions";
  import Icon from "./Icon.svelte";

  type Props = { settle: (confirmed: boolean) => void };

  let { settle }: Props = $props();

  let useCode = $state(false);
  let secret = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);

  const hasTwoFactor = $derived($app.account?.totp_enabled === true);

  onMount(() => {
    void tick().then(() => field?.focus());
  });

  async function confirm(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const value = secret.trim();
    if (busy || value === "") {
      return;
    }
    busy = true;
    error = null;
    try {
      await request<{ sudo_until: number | null }>(
        "POST",
        "/auth/sudo",
        useCode ? { totp_code: value.replace(/\s+/g, "") } : { password: secret },
        true,
        true,
      );
      settle(true);
    } catch (failure) {
      error = failureText(failure);
      secret = "";
    } finally {
      busy = false;
    }
  }

  function cancel(): void {
    settle(false);
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      event.stopImmediatePropagation();
      cancel();
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<div class="ui-overlay sudo-layer">
  <button type="button" class="ui-backdrop" aria-label="Annuler" tabindex="-1" onclick={cancel}></button>
  <div
    class="ui-dialog sudo"
    role="dialog"
    aria-modal="true"
    aria-labelledby="sudo-title"
    data-testid="sudo-prompt"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="lock" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="sudo-title">Confirme que c'est bien toi</h2>
        <p class="ui-dialog-subtitle">Action sensible : la confirmation reste valable 10 minutes.</p>
      </div>
    </header>
    <form class="ui-dialog-body" onsubmit={confirm}>
      <label class="ui-form-label">
        {useCode ? "Code de double authentification" : "Mot de passe actuel"}
        <input
          class="ui-field"
          type={useCode ? "text" : "password"}
          inputmode={useCode ? "numeric" : undefined}
          autocomplete={useCode ? "one-time-code" : "current-password"}
          bind:value={secret}
          bind:this={field}
          data-testid="sudo-secret"
        />
      </label>
      {#if hasTwoFactor}
        <button type="button" class="button-ghost" onclick={() => { useCode = !useCode; secret = ""; error = null; }}>
          {useCode ? "Utiliser le mot de passe" : "Utiliser un code de double authentification"}
        </button>
      {/if}
      {#if error}
        <p class="ui-alert danger" role="alert" data-testid="sudo-error">{error}</p>
      {/if}
      <div class="ui-actions">
        <button type="button" class="button-quiet" onclick={cancel}>Annuler</button>
        <button type="submit" class="button-primary" disabled={busy || secret.trim() === ""} data-testid="sudo-confirm">
          {busy ? "Vérification…" : "Confirmer"}
        </button>
      </div>
    </form>
  </div>
</div>

<style>
  .sudo-layer {
    z-index: calc(var(--z-modal) + 80);
  }
  .sudo {
    width: min(420px, 100%);
  }
</style>
