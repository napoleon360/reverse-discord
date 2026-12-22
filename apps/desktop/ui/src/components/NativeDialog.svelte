<script lang="ts">
  import { onDestroy } from "svelte";
  import { focusTrap } from "../lib/a11y";
  import { scrollFocus } from "../lib/scrollFocus";
  import type { NativeDialog } from "../lib/nativeDialog";
  import Icon from "./Icon.svelte";

  type Props = { dialog: NativeDialog; onclose: () => void };

  let { dialog, onclose }: Props = $props();

  const COPIED_MS = 2_000;

  let copied = $state(false);
  let failed = $state<string | null>(null);
  let busy = $state(false);
  let copyTimer: ReturnType<typeof setTimeout> | null = null;

  const title = $derived(dialog.kind === "password" ? "Mot de passe généré" : "Diagnostic du client");

  onDestroy(() => {
    if (copyTimer !== null) {
      clearTimeout(copyTimer);
    }
  });

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      event.preventDefault();
      onclose();
    }
  }

  async function copy(text: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(text);
      failed = null;
      copied = true;
      if (copyTimer !== null) {
        clearTimeout(copyTimer);
      }
      copyTimer = setTimeout(() => (copied = false), COPIED_MS);
    } catch {
      copied = false;
      failed = "Copie impossible depuis cette fenêtre : sélectionnez le texte puis copiez-le au clavier.";
    }
  }

  async function again(): Promise<void> {
    busy = true;
    failed = null;
    copied = false;
    try {
      const kit = await import("../lib/nativeRun");
      if (dialog.kind === "password") {
        kit.openPassword(dialog.length, dialog.symbols);
      } else {
        await kit.openDiagnostics(dialog.private);
      }
    } catch {
      failed = "Module indisponible hors ligne : reconnectez-vous puis réessayez.";
    } finally {
      busy = false;
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay" data-rcord-protected={dialog.kind === "password" ? "generated-password" : undefined}>
  <button type="button" class="ui-backdrop" aria-label={`Fermer : ${title}`} onclick={onclose}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="native-dialog-title"
    aria-describedby="native-dialog-hint"
    data-testid={dialog.kind === "password" ? "native-password-dialog" : "native-diagnostics-dialog"}
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true">
        <Icon name={dialog.kind === "password" ? "key" : "activity"} size={20} />
      </span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="native-dialog-title">{title}</h2>
        <p class="ui-dialog-subtitle">Commande intégrée à rcord</p>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>
    <div class="ui-dialog-body" use:scrollFocus={`Contenu : ${title}`}>
      {#if dialog.kind === "password"}
        <output class="secret" data-testid="native-password-value" aria-label="Mot de passe généré">{dialog.secret}</output>
        <p class="ui-hint" id="native-dialog-hint">
          {dialog.length} caractères{dialog.symbols ? ", lettres, chiffres et symboles" : ", lettres et chiffres"}. Généré sur cet appareil par le
          générateur cryptographique du navigateur : jamais envoyé, jamais enregistré.
        </p>
      {:else}
        <dl class="fields" data-testid="native-diagnostics-fields">
          {#each dialog.fields as field (field.label)}
            <div class="field">
              <dt>{field.label}</dt>
              <dd>{field.value}</dd>
            </div>
          {/each}
        </dl>
        <p class="ui-hint" id="native-dialog-hint">
          Le rapport copié masque jetons, adresses e-mail, cookies, identifiants et adresses IP.{dialog.private
            ? " Il ne contient rien de cette conversation."
            : ""}
        </p>
      {/if}
      {#if failed !== null}
        <p class="failed" role="alert" data-testid="native-dialog-error">{failed}</p>
      {/if}
    </div>
    <footer class="ui-dialog-foot">
      <button type="button" class="button-quiet" data-testid="native-dialog-again" disabled={busy} onclick={() => void again()}>
        <Icon name="refresh" size={16} />
        {dialog.kind === "password" ? "Un autre" : "Mesurer à nouveau"}
      </button>
      <button
        type="button"
        class="button-primary"
        data-testid="native-dialog-copy"
        onclick={() => void copy(dialog.kind === "password" ? dialog.secret : dialog.report)}
      >
        <Icon name={copied ? "check" : "copy"} size={16} />
        <span aria-live="polite">{copied ? "Copié" : dialog.kind === "password" ? "Copier" : "Copier le rapport anonymisé"}</span>
      </button>
    </footer>
  </div>
</div>

<style>
  .panel {
    width: min(520px, 100%);
  }
  .secret {
    display: block;
    margin: 0 0 12px;
    padding: 12px;
    border: 1px solid var(--rcord-border-muted);
    border-radius: 6px;
    background-color: var(--rcord-bg-input);
    color: var(--rcord-text-strong);
    font-family: var(--rcord-font-mono);
    font-size: 1rem;
    line-height: 1.5;
    overflow-wrap: anywhere;
    user-select: all;
  }
  .ui-dialog-body:focus-visible {
    outline: 2px solid var(--rcord-focus-ring, var(--rcord-accent));
    outline-offset: -2px;
  }
  .fields {
    display: grid;
    gap: 2px;
    margin: 0;
  }
  .field {
    display: grid;
    grid-template-columns: minmax(120px, 38%) minmax(0, 1fr);
    gap: 12px;
    padding: 6px 8px;
    border-radius: 4px;
  }
  .field:nth-child(odd) {
    background-color: var(--rcord-bg-secondary-alt);
  }
  dt {
    min-width: 0;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
    font-weight: 600;
  }
  dd {
    min-width: 0;
    margin: 0;
    color: var(--rcord-text-normal);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .failed {
    margin: 0;
    color: var(--rcord-text-warning);
    font-size: 0.8125rem;
  }
  .ui-dialog-foot button {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  @media (max-width: 767px) {
    .field {
      grid-template-columns: minmax(0, 1fr);
      gap: 2px;
    }
  }
</style>
