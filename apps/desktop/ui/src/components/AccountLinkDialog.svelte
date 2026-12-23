<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SERVED_ORIGIN, getBaseUrl } from "../lib/api";
  import { confirmReset, verifyEmail } from "../lib/accountApi";
  import type { AccountLink } from "../lib/accountLink";
  import { PASSWORD_MAX_CHARS, PASSWORD_MIN_CHARS, issueMessage, passwordIssue } from "../lib/authForm";
  import { focusTrap } from "../lib/a11y";
  import { describe, app } from "../lib/store";
  import { loadAccount } from "../lib/lateActions";
  import Icon from "./StartIcon.svelte";

  type Props = { link: AccountLink; onclose: () => void };

  let { link, onclose }: Props = $props();

  let busy = $state(false);
  let done = $state(false);
  let error = $state<string | null>(null);
  let password = $state("");
  let repeat = $state("");
  let first = $state<HTMLElement | null>(null);

  const server = SERVED_ORIGIN ?? getBaseUrl();
  const valid = $derived(link.token !== "");
  const problem = $derived.by(() => {
    if (password === "") {
      return null;
    }
    const issue = passwordIssue(password, "");
    if (issue !== null) {
      return issueMessage(issue);
    }
    return repeat !== "" && repeat !== password ? "Les deux mots de passe ne correspondent pas." : null;
  });

  onMount(() => {
    void tick().then(() => first?.focus());
  });

  async function act(task: () => Promise<void>): Promise<void> {
    if (busy || !valid) {
      return;
    }
    busy = true;
    error = null;
    try {
      await task();
      done = true;
    } catch (failure) {
      error = describe(failure);
    } finally {
      busy = false;
    }
  }

  function verify(): void {
    void act(async () => {
      await verifyEmail(server, link.token);
      if ($app.user !== null) {
        await loadAccount();
      }
    });
  }

  function reset(event: SubmitEvent): void {
    event.preventDefault();
    if (problem !== null || password === "" || repeat !== password) {
      return;
    }
    void act(async () => {
      await confirmReset(server, link.token, password);
      password = "";
      repeat = "";
    });
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape" && !busy) {
      event.preventDefault();
      event.stopImmediatePropagation();
      onclose();
    }
  }
</script>

<svelte:window onkeydowncapture={onKey} />

<div class="ui-overlay link-layer" data-rcord-protected={link.kind === "reset" ? "password-reset" : undefined}>
  <button type="button" class="ui-backdrop" aria-label="Fermer" tabindex="-1" onclick={onclose}></button>
  <div
    class="ui-dialog link"
    role="dialog"
    aria-modal="true"
    aria-labelledby="account-link-title"
    data-testid="account-link"
    data-kind={link.kind}
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name={link.kind === "verify" ? "check" : "lock"} size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="account-link-title">
          {link.kind === "verify" ? "Confirmer votre adresse e-mail" : "Choisir un nouveau mot de passe"}
        </h2>
      </div>
    </header>
    <div class="ui-dialog-body">
      {#if !valid}
        <p class="ui-alert danger" role="alert" data-testid="account-link-invalid">
          Ce lien est incomplet. Ouvrez-le directement depuis l'e-mail reçu, ou demandez-en un nouveau.
        </p>
        <div class="ui-actions">
          <button type="button" class="button-primary" bind:this={first} onclick={onclose}>Fermer</button>
        </div>
      {:else if done}
        <p class="ui-alert success" role="status" data-testid="account-link-done">
          {#if link.kind === "verify"}
            Adresse e-mail confirmée. Elle pourra servir à réinitialiser votre mot de passe.
          {:else}
            Mot de passe modifié. Toutes vos sessions ont été fermées : connectez-vous avec le nouveau mot de passe.
            Votre double authentification et vos passkeys restent actives.
          {/if}
        </p>
        <div class="ui-actions">
          <button type="button" class="button-primary" bind:this={first} onclick={onclose} data-testid="account-link-close">
            {link.kind === "verify" ? "Continuer" : "Se connecter"}
          </button>
        </div>
      {:else if link.kind === "verify"}
        <p class="ui-hint">Confirmez que cette adresse vous appartient. Le lien ne sert qu'une fois et expire au bout de 30 minutes.</p>
        {#if error}
          <p class="ui-alert danger" role="alert" data-testid="account-link-error">{error}</p>
        {/if}
        <div class="ui-actions">
          <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
          <button
            type="button"
            class="button-primary"
            disabled={busy}
            bind:this={first}
            onclick={verify}
            data-testid="account-link-verify"
          >
            {busy ? "Confirmation…" : "Confirmer mon adresse"}
          </button>
        </div>
      {:else}
        <form class="reset" onsubmit={reset}>
          <p class="ui-alert warning">
            <Icon name="alert" size={16} />
            <span>
              Vos clés de chiffrement de bout en bout ne sont pas liées à ce mot de passe : sans sauvegarde de vos clés,
              les conversations secrètes passées resteront illisibles sur un nouvel appareil.
            </span>
          </p>
          <input type="text" name="username" autocomplete="username" value="" readonly hidden />
          <label class="ui-form-label">
            Nouveau mot de passe ({PASSWORD_MIN_CHARS} à {PASSWORD_MAX_CHARS} caractères)
            <input
              class="ui-field"
              type="password"
              name="new-password"
              autocomplete="new-password"
              maxlength={PASSWORD_MAX_CHARS}
              bind:value={password}
              bind:this={first}
              data-testid="account-link-password"
            />
          </label>
          <label class="ui-form-label">
            Confirmer le mot de passe
            <input
              class="ui-field"
              type="password"
              name="repeat-password"
              autocomplete="new-password"
              maxlength={PASSWORD_MAX_CHARS}
              bind:value={repeat}
              data-testid="account-link-repeat"
            />
          </label>
          {#if problem !== null}
            <p class="ui-alert warning" data-testid="account-link-problem">{problem}</p>
          {/if}
          {#if error}
            <p class="ui-alert danger" role="alert" data-testid="account-link-error">{error}</p>
          {/if}
          <p class="ui-hint">Toutes vos sessions seront fermées. Le lien expire 20 minutes après son envoi.</p>
          <div class="ui-actions">
            <button type="button" class="button-quiet" onclick={onclose}>Annuler</button>
            <button
              type="submit"
              class="button-primary"
              disabled={busy || password === "" || repeat !== password || problem !== null}
              data-testid="account-link-submit"
            >
              {busy ? "Modification…" : "Changer le mot de passe"}
            </button>
          </div>
        </form>
      {/if}
    </div>
  </div>
</div>

<style>
  .link-layer {
    z-index: calc(var(--z-modal) + 60);
  }
  .link {
    width: min(460px, 100%);
  }
  .reset {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
</style>
