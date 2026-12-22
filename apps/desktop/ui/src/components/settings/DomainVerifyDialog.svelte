<script lang="ts">
  import { focusTrap } from "../../lib/a11y";
  import { ApiError, request } from "../../lib/api";
  import {
    DOMAIN_MAX,
    connectionError,
    normalizedDomain,
    readChallenge,
    readUserConnection,
  } from "../../lib/connections";
  import type { DomainChallenge, UserConnection } from "../../lib/connections";
  import { escapeLayer } from "../../lib/escapeStack";
  import ConnectionMark from "../ConnectionMark.svelte";
  import Icon from "../Icon.svelte";

  type Props = {
    onclose: () => void;
    onverified: (connection: UserConnection) => void;
  };

  let { onclose, onverified }: Props = $props();

  let domain = $state("");
  let challenge = $state<DomainChallenge | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);
  let copied = $state<string | null>(null);
  let field = $state<HTMLInputElement | null>(null);

  const typed = $derived(normalizedDomain(domain));

  function close(): void {
    if (!busy) {
      onclose();
    }
  }

  function failureOf(caught: unknown): string {
    return caught instanceof ApiError ? connectionError(caught.code, caught.status) : connectionError(null, 0);
  }

  async function ask(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy) {
      return;
    }
    if (typed === null) {
      error = connectionError(40092, 400);
      return;
    }
    busy = true;
    error = null;
    try {
      const raw = await request<unknown>("POST", "/users/@me/connections/domain/challenge", { domain: typed });
      challenge = readChallenge(raw);
      if (challenge === null) {
        error = connectionError(null, 0);
      }
    } catch (caught) {
      error = failureOf(caught);
    } finally {
      busy = false;
    }
  }

  async function verify(): Promise<void> {
    if (challenge === null || busy) {
      return;
    }
    busy = true;
    error = null;
    try {
      const raw = await request<unknown>("POST", "/users/@me/connections/domain/verify", {
        domain: challenge.domain,
        method: "any",
      });
      const connection = readUserConnection(raw);
      if (connection === null) {
        error = connectionError(null, 0);
        return;
      }
      busy = false;
      onverified(connection);
    } catch (caught) {
      error = failureOf(caught);
    } finally {
      busy = false;
    }
  }

  async function copy(label: string, value: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(value);
      copied = label;
    } catch {
      copied = null;
      error = "Copie impossible : sélectionnez la valeur et copiez-la à la main.";
    }
  }

  function restart(): void {
    challenge = null;
    error = null;
    copied = null;
  }
</script>

<div class="ui-overlay top">
  <button type="button" class="ui-backdrop" tabindex="-1" aria-label="Fermer la vérification de domaine" onclick={close}></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="domain-dialog-title"
    aria-describedby="domain-dialog-text"
    data-testid="domain-dialog"
    use:focusTrap={{ initial: () => field }}
    use:escapeLayer={close}
  >
    <div class="body">
      <div class="heading">
        <ConnectionMark provider="domain" size={20} />
        <h2 class="ui-dialog-title" id="domain-dialog-title">Vérifier un domaine</h2>
      </div>
      <p class="text" id="domain-dialog-text">
        Prouvez que vous contrôlez un nom de domaine : rcord vous donne un jeton unique à publier dans un
        enregistrement DNS TXT ou dans un fichier https, puis le vérifie lui-même.
      </p>
      {#if challenge === null}
        <form class="ask" onsubmit={(event) => void ask(event)}>
          <label class="ui-stack" for="domain-dialog-input">
            <span class="label">Nom de domaine</span>
            <input
              id="domain-dialog-input"
              class="ui-field"
              type="text"
              inputmode="url"
              autocomplete="off"
              spellcheck="false"
              maxlength={DOMAIN_MAX}
              placeholder="exemple.fr"
              aria-invalid={error !== null}
              bind:value={domain}
              bind:this={field}
              data-testid="domain-input"
            />
          </label>
          <button type="submit" class="button-primary" disabled={busy || domain.trim() === ""} data-testid="domain-ask">
            {busy ? "Préparation…" : "Obtenir le jeton"}
          </button>
        </form>
      {:else}
        <div class="steps" data-rcord-protected="domain-token" data-testid="domain-challenge">
          <p class="text">
            Publiez <strong>une</strong> des deux preuves ci-dessous pour <strong>{challenge.domain}</strong>, puis
            cliquez sur Vérifier. Gardez-la en place : l'actualisation la relira.
          </p>
          <section class="method" aria-labelledby="domain-dns-title">
            <h3 id="domain-dns-title">Option 1 · Enregistrement DNS TXT</h3>
            <dl>
              <dt>Nom</dt>
              <dd>
                <code data-testid="domain-record-name">{challenge.record_name}</code>
                <button type="button" class="copy" aria-label="Copier le nom de l'enregistrement" onclick={() => void copy("name", challenge?.record_name ?? "")}>
                  <Icon name={copied === "name" ? "check" : "copy"} size={14} />
                </button>
              </dd>
              <dt>Valeur</dt>
              <dd>
                <code data-testid="domain-record-value">{challenge.record_value}</code>
                <button
                  type="button"
                  class="copy"
                  aria-label="Copier la valeur de l'enregistrement"
                  data-testid="domain-copy-value"
                  onclick={() => void copy("value", challenge?.record_value ?? "")}
                >
                  <Icon name={copied === "value" ? "check" : "copy"} size={14} />
                </button>
              </dd>
            </dl>
          </section>
          <section class="method" aria-labelledby="domain-http-title">
            <h3 id="domain-http-title">Option 2 · Fichier https</h3>
            <p class="text">Servez ce texte (une ligne) à l'adresse suivante, en https sur le port 443 :</p>
            <dl>
              <dt>Adresse</dt>
              <dd><code data-testid="domain-well-known">{challenge.well_known_url}</code></dd>
              <dt>Contenu</dt>
              <dd>
                <code>{challenge.record_value}</code>
                <button type="button" class="copy" aria-label="Copier le contenu du fichier" onclick={() => void copy("file", challenge?.record_value ?? "")}>
                  <Icon name={copied === "file" ? "check" : "copy"} size={14} />
                </button>
              </dd>
            </dl>
          </section>
          {#if copied}
            <p class="hint" role="status">Copié dans le presse-papiers.</p>
          {/if}
        </div>
      {/if}
      {#if error}
        <p class="ui-alert danger" role="alert" data-testid="domain-error">{error}</p>
      {/if}
    </div>
    <div class="ui-dialog-foot">
      {#if challenge !== null}
        <button type="button" class="button-quiet" disabled={busy} onclick={restart}>Autre domaine</button>
      {/if}
      <button type="button" class="button-quiet" disabled={busy} onclick={close}>Annuler</button>
      {#if challenge !== null}
        <button type="button" class="button-primary" disabled={busy} data-testid="domain-verify" onclick={() => void verify()}>
          {busy ? "Vérification…" : "Vérifier"}
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  .top {
    z-index: calc(var(--z-modal) + 30);
  }
  .panel {
    width: min(560px, 100%);
    max-height: min(90vh, 720px);
    overflow-y: auto;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px 20px 12px;
  }
  .heading {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .text {
    margin: 0;
    color: var(--text-normal);
    font-size: 0.875rem;
    line-height: 1.5;
  }
  .ask {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px;
  }
  .ask label {
    flex: 1;
    min-width: 200px;
  }
  .label {
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
    font-weight: 700;
    text-transform: uppercase;
  }
  .steps {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .method {
    padding: 12px;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-md);
    background-color: var(--rcord-bg-secondary);
  }
  h3 {
    margin: 0 0 8px;
    color: var(--rcord-text-strong);
    font-size: 0.875rem;
  }
  dl {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 6px 10px;
    align-items: center;
    margin: 8px 0 0;
  }
  dt {
    color: var(--rcord-text-muted);
    font-size: 0.75rem;
    font-weight: 700;
  }
  dd {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    margin: 0;
  }
  code {
    flex: 1;
    min-width: 0;
    padding: 4px 6px;
    border-radius: 4px;
    background-color: var(--rcord-bg-tertiary);
    color: var(--rcord-text-strong);
    font-size: 0.8125rem;
    overflow-wrap: anywhere;
    user-select: all;
  }
  .copy {
    display: inline-flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border: 0;
    border-radius: 6px;
    background: none;
    color: var(--rcord-text-muted);
    cursor: pointer;
  }
  .copy:hover,
  .copy:focus-visible {
    background-color: var(--rcord-bg-hover);
    color: var(--rcord-text-strong);
  }
  .hint {
    margin: 0;
    color: var(--rcord-text-muted);
    font-size: 0.8125rem;
  }
  @media (max-width: 767px) {
    .copy {
      width: 44px;
      height: 44px;
    }
  }
</style>
