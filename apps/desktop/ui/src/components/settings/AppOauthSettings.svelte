<script lang="ts">
  import { onMount } from "svelte";
  import { getBaseUrl } from "../../lib/api";
  import type { Id } from "../../lib/api";
  import { toggledBit } from "../../lib/botKit";
  import { REDIRECTS_MAX, REDIRECT_CHARS, SCOPES, authorizeLink, neededScopes, redirectProblem, signsIn } from "../../lib/oauth";
  import type { AppOauthSettings, OauthScope } from "../../lib/oauth";
  import { oauthSettings, resetOauthSecret, saveOauthSettings } from "../../lib/oauthApi";
  import { PERMISSION_FLAGS } from "../../lib/permissionFlags";
  import type { SelectOption } from "../../lib/selectModel";
  import RcordSelect from "../RcordSelect.svelte";
  import RcordSwitch from "../RcordSwitch.svelte";

  type Props = { applicationId: Id; name: string };

  let { applicationId, name }: Props = $props();

  let settings = $state<AppOauthSettings | null>(null);
  let addresses = $state<string[]>([]);
  let publicClient = $state(false);
  let secret = $state<string | null>(null);
  let secretCopied = $state(false);
  let confirming = $state(false);
  let failure = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let busy = $state(false);
  let scopes = $state<OauthScope[]>(["identify"]);
  let permissions = $state(0);
  let target = $state("");
  let linkCopied = $state(false);

  const written = $derived(addresses.map((address) => address.trim()).filter((address) => address !== ""));
  const problems = $derived(addresses.map((address) => (address.trim() === "" ? null : redirectProblem(address.trim()))));
  const dirty = $derived(
    settings !== null &&
      (publicClient !== settings.public_client || written.join("\n") !== settings.redirect_uris.join("\n")),
  );
  const targets = $derived<SelectOption<string>[]>(
    (settings?.redirect_uris ?? []).map((address) => ({ value: address, label: address })),
  );
  const returning = $derived(targets.some((entry) => entry.value === target) ? target : (targets[0]?.value ?? ""));
  const origin = $derived(getBaseUrl() === "" ? window.location.origin : getBaseUrl());
  const needsAddress = $derived(signsIn(scopes) && returning === "");
  const link = $derived(
    scopes.length === 0 || needsAddress
      ? ""
      : authorizeLink(origin, {
          clientId: applicationId,
          redirectUri: returning,
          scopes,
          permissions,
          publicClient: settings?.public_client === true,
        }),
  );

  function show(next: AppOauthSettings): void {
    settings = next;
    addresses = next.redirect_uris.length === 0 ? [""] : [...next.redirect_uris];
    publicClient = next.public_client;
  }

  async function read(): Promise<void> {
    const answer = await oauthSettings(applicationId);
    if (answer.ok) {
      show(answer.value);
    } else {
      failure = answer.error;
    }
  }

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || settings === null || !dirty || problems.some((problem) => problem !== null)) {
      return;
    }
    busy = true;
    failure = null;
    notice = null;
    const saved = await saveOauthSettings(settings, written, publicClient);
    if (saved.ok) {
      show(saved.value);
      if (saved.value.public_client) {
        secret = null;
      }
      notice = "Réglages de connexion enregistrés.";
    } else {
      const held = settings.version;
      const answer = await oauthSettings(applicationId);
      if (answer.ok && answer.value.version !== held) {
        show(answer.value);
      }
      failure = saved.error;
    }
    busy = false;
  }

  async function reset(): Promise<void> {
    if (busy || settings === null) {
      return;
    }
    busy = true;
    failure = null;
    notice = null;
    const answer = await resetOauthSecret(settings);
    confirming = false;
    if (answer.ok) {
      secret = answer.value.client_secret;
      secretCopied = false;
      settings = answer.value.settings;
    } else {
      failure = answer.error;
      await read();
    }
    busy = false;
  }

  async function copy(text: string): Promise<boolean> {
    try {
      await navigator.clipboard.writeText(text);
      return true;
    } catch {
      return false;
    }
  }

  function toggleScope(scope: OauthScope, on: boolean): void {
    const kept = on ? [...scopes, scope] : scopes.filter((entry) => entry !== scope);
    const stays = on
      ? kept
      : kept.filter(
          (entry) =>
            !(scope === "identify" && signsIn([entry])) && !(scope === "bot" && entry === "applications.commands"),
        );
    scopes = neededScopes(stays);
    linkCopied = false;
  }

  onMount(() => {
    void read();
  });
</script>

<div class="pane" data-testid="portal-oauth">
  <p class="ui-hint">
    Permet à un site ou à un logiciel de proposer « Se connecter avec rcord ». Chaque personne voit la demande et l'accepte
    elle-même. rcord ne vous dit rien des personnes qui acceptent, refusent ou retirent leur accord.
  </p>
  {#if failure !== null}
    <p class="ui-alert danger" role="alert" data-testid="portal-oauth-error">{failure}</p>
  {/if}
  {#if notice !== null}
    <p class="ui-alert success" role="status" data-testid="portal-oauth-notice">{notice}</p>
  {/if}
  {#if settings === null}
    {#if failure === null}
      <p class="ui-hint" role="status">Chargement…</p>
    {:else}
      <button type="button" class="button-ghost ui-compact" onclick={() => { failure = null; void read(); }}>Réessayer</button>
    {/if}
  {:else}
    <form class="pane" onsubmit={(event) => void save(event)}>
      <fieldset class="ui-section" disabled={busy}>
        <legend>Client</legend>
        <p class="ui-hint">Identifiant client : <code data-testid="portal-oauth-client">{applicationId}</code></p>
        <RcordSwitch
          bind:checked={publicClient}
          label="Application sans serveur"
          hint="Page web seule, application mobile ou de bureau : elle ne peut pas garder un secret et doit utiliser PKCE."
          testid="portal-oauth-public"
        />
      </fieldset>
      <fieldset class="ui-section" disabled={busy}>
        <legend>Adresses de retour</legend>
        <p class="ui-hint">
          rcord ne renvoie que vers ces adresses, comparées lettre par lettre. Pour http://127.0.0.1, seul le port est libre.
        </p>
        {#each addresses as _, index (index)}
          <div class="address">
            <input
              type="url"
              class="ui-field"
              maxlength={REDIRECT_CHARS}
              placeholder="https://site.example/retour"
              aria-label={`Adresse de retour ${index + 1}`}
              aria-invalid={problems[index] !== null}
              aria-describedby={problems[index] === null ? undefined : `portal-oauth-problem-${index}`}
              data-testid={`portal-oauth-address-${index}`}
              bind:value={addresses[index]}
            />
            <button
              type="button"
              class="button-quiet ui-compact"
              aria-label={`Retirer l'adresse ${index + 1}`}
              onclick={() => (addresses = addresses.filter((_kept, place) => place !== index))}
            >
              Retirer
            </button>
          </div>
          {#if problems[index] !== null}
            <p class="ui-hint warning" id={`portal-oauth-problem-${index}`} role="status" data-testid="portal-oauth-problem">{problems[index]}</p>
          {/if}
        {/each}
        <div class="actions">
          <button
            type="button"
            class="button-ghost ui-compact"
            disabled={addresses.length >= REDIRECTS_MAX}
            onclick={() => (addresses = [...addresses, ""])}
            data-testid="portal-oauth-add"
          >
            Ajouter une adresse
          </button>
          <span class="ui-hint">{written.length} sur {REDIRECTS_MAX}</span>
        </div>
      </fieldset>
      <div class="actions">
        <button
          type="submit"
          class="button-primary"
          disabled={busy || !dirty || problems.some((problem) => problem !== null)}
          data-testid="portal-oauth-save"
        >
          Enregistrer
        </button>
      </div>
    </form>

    {#if !settings.public_client}
      <section class="ui-section" aria-label="Secret client">
        <h3 class="ui-section-title">Secret client</h3>
        {#if secret !== null}
          <div class="reveal" data-rcord-protected="oauth-secret" data-testid="portal-oauth-secret">
            <p class="ui-hint">
              Copiez ce secret maintenant : il ne sera plus jamais affiché (seule son empreinte est gardée par le serveur). Gardez-le
              sur votre serveur, jamais dans une page web.
            </p>
            <code data-testid="portal-oauth-secret-value" data-rcord-sensitive="personal">{secret}</code>
            <button type="button" class="button-ghost ui-compact" onclick={async () => (secretCopied = await copy(secret ?? ""))} data-testid="portal-oauth-secret-copy">
              {secretCopied ? "Copié" : "Copier le secret"}
            </button>
          </div>
        {:else}
          <p class="ui-hint" data-testid="portal-oauth-secret-state">
            {settings.has_secret ? "Un secret existe. Il ne peut plus être affiché, seulement remplacé." : "Aucun secret pour l'instant."}
          </p>
        {/if}
        {#if confirming}
          <div class="confirm" role="alertdialog" aria-labelledby="portal-oauth-reset-title" data-testid="portal-oauth-confirm">
            <p class="ui-alert warning" id="portal-oauth-reset-title">
              {settings.has_secret
                ? `Remplacer le secret de ${name} ? L'ancien cesse aussitôt de fonctionner : le site ne pourra plus connecter personne avant d'avoir le nouveau.`
                : `Créer le secret de ${name} ? Il ne sera montré qu'une fois.`}
            </p>
            <span class="actions">
              <button type="button" class={settings.has_secret ? "button-danger" : "button-primary"} disabled={busy} onclick={() => void reset()} data-testid="portal-oauth-reset-confirm">
                {settings.has_secret ? "Remplacer le secret" : "Créer le secret"}
              </button>
              <button type="button" class="button-quiet" disabled={busy} onclick={() => (confirming = false)}>Annuler</button>
            </span>
          </div>
        {:else}
          <div class="actions">
            <button type="button" class="button-ghost ui-compact" disabled={busy || dirty} onclick={() => (confirming = true)} data-testid="portal-oauth-reset">
              {settings.has_secret ? "Remplacer le secret" : "Créer le secret"}
            </button>
            {#if dirty}<span class="ui-hint">Enregistrez d'abord vos modifications.</span>{/if}
          </div>
        {/if}
      </section>
    {/if}

    <section class="ui-section" aria-label="Lien d'autorisation" data-testid="portal-oauth-generator">
      <h3 class="ui-section-title">Lien d'autorisation</h3>
      <p class="ui-hint">Cochez ce que votre application demandera : rcord compose le lien à ouvrir.</p>
      <div class="scopes">
        {#each SCOPES as scope (scope.id)}
          <label class="scope">
            <input
              type="checkbox"
              checked={scopes.includes(scope.id)}
              data-testid={`portal-oauth-scope-${scope.id}`}
              onchange={(event) => toggleScope(scope.id, event.currentTarget.checked)}
            />
            <span><strong>{scope.label}</strong> <code>{scope.id}</code><span class="ui-hint">{scope.hint}</span></span>
          </label>
        {/each}
      </div>
      {#if scopes.includes("bot")}
        <p class="ui-label" id="portal-oauth-permissions">Permissions demandées pour le robot</p>
        <div class="permissions" role="group" aria-labelledby="portal-oauth-permissions">
          {#each PERMISSION_FLAGS as flag (flag.key)}
            <label class="permission" title={flag.hint}>
              <input
                type="checkbox"
                checked={(permissions & flag.bit) !== 0}
                onchange={(event) => (permissions = toggledBit(permissions, flag.bit, event.currentTarget.checked))}
              />
              {flag.label}
            </label>
          {/each}
        </div>
      {/if}
      {#if signsIn(scopes) && targets.length > 0}
        <RcordSelect value={returning} options={targets} label="Adresse de retour" testid="portal-oauth-target" block onchange={(value: string) => (target = value)} />
      {/if}
      {#if needsAddress}
        <p class="ui-empty" data-testid="portal-oauth-no-address">Enregistrez d'abord une adresse de retour.</p>
      {:else if link === ""}
        <p class="ui-empty">Cochez au moins un droit.</p>
      {:else}
        <label class="field">
          <span class="ui-label">Lien</span>
          <input type="text" class="ui-field" readonly value={link} data-testid="portal-oauth-link" />
        </label>
        {#if signsIn(scopes)}
          <p class="ui-hint">
            Votre site remplace les mots en majuscules à chaque connexion : une valeur <code>state</code> aléatoire qu'il vérifie au
            retour{settings.public_client ? ", et le défi PKCE" : ""}.
          </p>
        {/if}
        <div class="actions">
          <button type="button" class="button-primary" onclick={async () => (linkCopied = await copy(link))} data-testid="portal-oauth-link-copy">
            {linkCopied ? "Lien copié" : "Copier le lien"}
          </button>
        </div>
      {/if}
    </section>
  {/if}
</div>

<style>
  .pane,
  .confirm,
  .scopes,
  .field {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }
  .field {
    gap: 4px;
  }
  .address,
  .actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .address .ui-field {
    flex: 1 1 220px;
    min-width: 0;
  }
  .warning {
    color: var(--rcord-text-warning);
  }
  .reveal {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-md);
  }
  .reveal code {
    overflow-wrap: anywhere;
    white-space: normal;
  }
  .scope,
  .permission {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    color: var(--text-normal);
    font-size: 0.875rem;
  }
  .scope .ui-hint {
    display: block;
  }
  .permissions {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(200px, 1fr));
    gap: 6px 12px;
  }
  @media (max-width: 768px) {
    .scope,
    .permission {
      min-height: 44px;
    }
  }
</style>
