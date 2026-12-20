<script lang="ts">
  import { onMount } from "svelte";
  import { ApiError, getBaseUrl } from "../../lib/api";
  import {
    CooldownError,
    changeUsername,
    finishRegistration,
    listPasskeys,
    removeEmail,
    removePasskey,
    resendEmail,
    setEmail,
    startRegistration,
  } from "../../lib/accountApi";
  import type { PasskeyInfo } from "../../lib/accountApi";
  import { forgetRememberedDevice } from "../../lib/accountActions";
  import { usernameIssue } from "../../lib/authForm";
  import { applyOwnUser } from "../../lib/deferredActions";
  import { formatDate } from "../../lib/format";
  import { createPasskey, passkeyFailure, passkeysUsable } from "../../lib/passkeys";
  import { app, describe } from "../../lib/store";
  import { deviceSlot, loadAccount, recallDevices, rememberDevice } from "../../lib/lateActions";
  import Icon from "../Icon.svelte";

  const PASSKEY_LIMIT = 10;
  const LABEL_MAX = 64;

  const account = $derived($app.account);
  const instance = $derived($app.instance);
  const now = $derived(Math.floor(Date.now() / 1000));
  const cooldownDays = $derived(instance?.username_cooldown_days ?? 7);
  const nextChange = $derived(
    typeof account?.username_available_at === "number" && account.username_available_at > now
      ? account.username_available_at
      : null,
  );
  const emailEnabled = $derived(instance?.email_enabled === true);
  const usable = $derived(passkeysUsable(instance, getBaseUrl()));

  let username = $state("");
  let nameBusy = $state(false);
  let nameError = $state<string | null>(null);
  let nameNotice = $state<string | null>(null);

  let email = $state("");
  let emailBusy = $state(false);
  let emailError = $state<string | null>(null);
  let emailNotice = $state<string | null>(null);
  let confirmingRemoval = $state(false);

  let passkeys = $state<PasskeyInfo[]>([]);
  let passkeysLoaded = $state(false);
  let passkeyLabel = $state("");
  let passkeyBusy = $state(false);
  let passkeyError = $state<string | null>(null);
  let passkeyNotice = $state<string | null>(null);
  let removingPasskey = $state<string | null>(null);

  const nameProblem = $derived(username.trim() === "" ? null : usernameIssue(username, "register"));

  onMount(() => {
    if (usable || (account?.passkey_count ?? 0) > 0) {
      void refreshPasskeys();
    }
  });

  function failure(cause: unknown): string {
    if (cause instanceof ApiError && cause.code === null && /taken/i.test(cause.message)) {
      return "Ce nom d'utilisateur est déjà pris.";
    }
    if (cause instanceof ApiError && cause.code === null && /reserved/i.test(cause.message)) {
      return "Ce nom est réservé : choisissez-en un autre.";
    }
    return passkeyFailure(cause) ?? describe(cause);
  }

  function moveDevice(previous: string, next: string): void {
    const server = getBaseUrl();
    const slot = deviceSlot(server, previous);
    const token = recallDevices()[slot];
    if (token !== undefined) {
      forgetRememberedDevice(slot);
      rememberDevice(server, next, token);
    }
  }

  async function submitUsername(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const next = username.trim();
    const previous = $app.user?.username ?? "";
    if (nameBusy || next === "" || nameProblem !== null) {
      return;
    }
    if (next === previous) {
      nameError = "C'est déjà votre nom d'utilisateur.";
      return;
    }
    nameBusy = true;
    nameError = null;
    nameNotice = null;
    try {
      const changed = await changeUsername(next);
      applyOwnUser(changed.user);
      moveDevice(previous, changed.user.username);
      username = "";
      nameNotice = `Nom d'utilisateur modifié. Prochain changement possible le ${formatDate(changed.next_change_at)}.`;
      await loadAccount();
    } catch (cause) {
      nameError =
        cause instanceof CooldownError
          ? `Vous avez déjà changé de nom récemment : prochain changement possible le ${formatDate(cause.nextChangeAt)}.`
          : failure(cause);
    } finally {
      nameBusy = false;
    }
  }

  async function emailAction(task: () => Promise<string>): Promise<void> {
    if (emailBusy) {
      return;
    }
    emailBusy = true;
    emailError = null;
    emailNotice = null;
    try {
      emailNotice = await task();
      await loadAccount();
    } catch (cause) {
      emailError = failure(cause);
    } finally {
      emailBusy = false;
    }
  }

  function submitEmail(event: SubmitEvent): void {
    event.preventDefault();
    const value = email.trim();
    if (value === "") {
      return;
    }
    void emailAction(async () => {
      await setEmail(value);
      email = "";
      return "Si cette adresse peut être utilisée, un lien de confirmation vient d'y être envoyé. Il reste valable 30 minutes.";
    });
  }

  function resend(): void {
    void emailAction(async () => {
      await resendEmail();
      return "Un nouveau lien de confirmation a été envoyé.";
    });
  }

  function remove(): void {
    void emailAction(async () => {
      await removeEmail();
      confirmingRemoval = false;
      return "Adresse e-mail retirée.";
    });
  }

  async function refreshPasskeys(): Promise<void> {
    try {
      passkeys = await listPasskeys();
      passkeysLoaded = true;
    } catch (cause) {
      passkeyError = failure(cause);
    }
  }

  async function passkeyAction(task: () => Promise<string>): Promise<void> {
    if (passkeyBusy) {
      return;
    }
    passkeyBusy = true;
    passkeyError = null;
    passkeyNotice = null;
    try {
      const message = await task();
      await refreshPasskeys();
      passkeyNotice = message;
      await loadAccount();
    } catch (cause) {
      passkeyError = failure(cause);
    } finally {
      passkeyBusy = false;
    }
  }

  function addPasskey(event: SubmitEvent): void {
    event.preventDefault();
    const label = passkeyLabel.trim() === "" ? "Passkey" : passkeyLabel.trim();
    void passkeyAction(async () => {
      const ceremony = await startRegistration();
      const credential = await createPasskey(ceremony, getBaseUrl());
      await finishRegistration(label, credential);
      passkeyLabel = "";
      return `Passkey « ${label} » ajoutée.`;
    });
  }

  function deletePasskey(passkey: PasskeyInfo): void {
    void passkeyAction(async () => {
      await removePasskey(passkey.id);
      removingPasskey = null;
      return `Passkey « ${passkey.label} » supprimée.`;
    });
  }
</script>

<form id="settings-anchor-username" onsubmit={submitUsername}>
  <fieldset class="ui-section first" disabled={nameBusy}>
    <legend>Nom d'utilisateur</legend>
    <p class="current">
      Nom actuel : <strong data-testid="identity-username-current">{$app.user?.username ?? ""}</strong>
    </p>
    <label class="ui-form-label">
      Nouveau nom d'utilisateur
      <input
        class="ui-field"
        type="text"
        name="new-username"
        autocomplete="off"
        spellcheck="false"
        maxlength="32"
        bind:value={username}
        disabled={nextChange !== null}
        aria-describedby="identity-username-hint"
        data-testid="identity-username-input"
      />
    </label>
    <p class="ui-hint" id="identity-username-hint">
      {#if nextChange !== null}
        <span data-testid="identity-username-next">Prochain changement possible le {formatDate(nextChange)}.</span>
      {:else}
        Un changement tous les {cooldownDays} jours au plus. Vos amis et vos serveurs voient le nouveau nom aussitôt.
      {/if}
    </p>
    {#if nameProblem !== null}
      <p class="ui-alert warning" data-testid="identity-username-problem">{nameProblem}</p>
    {/if}
    {#if nameError}
      <p class="ui-alert danger" role="alert" data-testid="identity-username-error">{nameError}</p>
    {/if}
    {#if nameNotice}
      <p class="ui-alert success" role="status" data-testid="identity-username-notice">{nameNotice}</p>
    {/if}
    <div class="ui-actions">
      <button
        type="submit"
        class="button-primary"
        disabled={nextChange !== null || username.trim() === "" || nameProblem !== null}
        data-testid="identity-username-submit"
      >
        {nameBusy ? "Modification…" : "Changer de nom"}
      </button>
    </div>
  </fieldset>
</form>

<form id="settings-anchor-email" onsubmit={submitEmail}>
  <fieldset class="ui-section" disabled={emailBusy}>
    <legend>Adresse e-mail</legend>
    {#if account?.email}
      <p class="current" data-testid="email-status">
        <span data-rcord-sensitive="personal">{account.email}</span>
        <span class="badge" class:verified={account.email_verified}>
          {account.email_verified ? "Vérifiée" : "Non vérifiée"}
        </span>
      </p>
    {:else}
      <p class="ui-hint" data-testid="email-status">Aucune adresse e-mail n'est associée à votre compte.</p>
    {/if}
    {#if account?.pending_email}
      <p class="ui-alert" data-testid="email-pending">
        <span>
          En attente de confirmation : <span data-rcord-sensitive="personal">{account.pending_email}</span>.
          {#if account.email}L'adresse actuelle reste active jusqu'à la confirmation.{/if}
        </span>
      </p>
    {/if}
    {#if emailEnabled}
      <label class="ui-form-label">
        {account?.email ? "Nouvelle adresse e-mail" : "Adresse e-mail"}
        <input
          class="ui-field"
          type="email"
          name="email"
          autocomplete="email"
          maxlength="254"
          bind:value={email}
          data-testid="email-input"
        />
      </label>
      <p class="ui-hint">
        Elle sert uniquement à réinitialiser votre mot de passe et n'est jamais montrée aux autres membres.
      </p>
    {:else}
      <p class="ui-hint" data-testid="email-disabled">
        L'hébergeur de cette instance n'a pas configuré l'envoi d'e-mails : la réinitialisation du mot de passe par
        e-mail n'est pas disponible.
      </p>
    {/if}
    {#if emailError}
      <p class="ui-alert danger" role="alert" data-testid="email-error">{emailError}</p>
    {/if}
    {#if emailNotice}
      <p class="ui-alert success" role="status" data-testid="email-notice">{emailNotice}</p>
    {/if}
    <div class="ui-actions">
      {#if emailEnabled}
        <button type="submit" class="button-primary" disabled={email.trim() === ""} data-testid="email-submit">
          {emailBusy ? "Envoi…" : "Envoyer le lien de confirmation"}
        </button>
        {#if account?.pending_email}
          <button type="button" class="button-secondary" onclick={resend} data-testid="email-resend">
            Renvoyer le lien
          </button>
        {/if}
      {/if}
      {#if account?.email || account?.pending_email}
        {#if confirmingRemoval}
          <button type="button" class="button-danger" onclick={remove} data-testid="email-remove-confirm">
            Oui, retirer l'adresse
          </button>
          <button type="button" class="button-quiet" onclick={() => (confirmingRemoval = false)}>Annuler</button>
        {:else}
          <button
            type="button"
            class="button-secondary"
            onclick={() => (confirmingRemoval = true)}
            data-testid="email-remove"
          >
            Retirer l'adresse
          </button>
        {/if}
      {/if}
    </div>
  </fieldset>
</form>

<form id="settings-anchor-passkeys" onsubmit={addPasskey} data-rcord-protected="passkeys">
  <fieldset class="ui-section" disabled={passkeyBusy}>
    <legend>Passkeys</legend>
    <p class="ui-hint">
      Une passkey vous connecte sans mot de passe grâce au verrouillage de votre appareil (Windows Hello, empreinte,
      clé de sécurité). Elle ne remplace pas votre double authentification.
    </p>
    {#if passkeysLoaded && passkeys.length > 0}
      <ul class="keys" data-testid="passkeys-list">
        {#each passkeys as passkey (passkey.id)}
          <li class="key" data-testid="passkey-item">
            <span class="key-icon" aria-hidden="true"><Icon name="key" size={18} /></span>
            <div class="key-info">
              <p class="key-label" data-testid="passkey-label">{passkey.label}</p>
              <p class="meta">Ajoutée le {formatDate(passkey.created_at)}</p>
              <p class="meta">
                {passkey.last_used_at === null ? "Jamais utilisée" : `Dernière utilisation le ${formatDate(passkey.last_used_at)}`}
              </p>
            </div>
            {#if removingPasskey === passkey.id}
              <div class="key-actions">
                <button
                  type="button"
                  class="button-danger"
                  onclick={() => deletePasskey(passkey)}
                  data-testid="passkey-remove-confirm"
                >
                  Supprimer
                </button>
                <button type="button" class="button-quiet" onclick={() => (removingPasskey = null)}>Annuler</button>
              </div>
            {:else}
              <button
                type="button"
                class="button-secondary"
                aria-label={`Supprimer la passkey ${passkey.label}`}
                onclick={() => (removingPasskey = passkey.id)}
                data-testid="passkey-remove"
              >
                <Icon name="trash" size={16} />
              </button>
            {/if}
          </li>
        {/each}
      </ul>
    {:else if passkeysLoaded}
      <p class="ui-hint" data-testid="passkeys-empty">Aucune passkey enregistrée.</p>
    {/if}
    {#if usable}
      {#if passkeys.length < PASSKEY_LIMIT}
        <label class="ui-form-label">
          Nom de la passkey
          <input
            class="ui-field"
            type="text"
            name="passkey-label"
            autocomplete="off"
            maxlength={LABEL_MAX}
            placeholder="Passkey"
            bind:value={passkeyLabel}
            data-testid="passkey-name"
          />
        </label>
      {:else}
        <p class="ui-alert warning" data-testid="passkeys-limit">
          Vous avez atteint la limite de {PASSKEY_LIMIT} passkeys : supprimez-en une pour en ajouter une autre.
        </p>
      {/if}
    {:else}
      <p class="ui-alert" data-testid="passkeys-unavailable">
        {instance?.passkeys_enabled === true
          ? "Les passkeys ne sont pas disponibles depuis cette adresse ou ce navigateur. Ouvrez rcord à l'adresse publique de l'instance, en HTTPS."
          : "L'hébergeur de cette instance n'a pas activé les passkeys (adresse publique RCORD_PUBLIC_URL non configurée)."}
      </p>
    {/if}
    {#if passkeyError}
      <p class="ui-alert danger" role="alert" data-testid="passkeys-error">{passkeyError}</p>
    {/if}
    {#if passkeyNotice}
      <p class="ui-alert success" role="status" data-testid="passkeys-notice">{passkeyNotice}</p>
    {/if}
    {#if usable && passkeys.length < PASSKEY_LIMIT}
      <div class="ui-actions">
        <button type="submit" class="button-primary" data-testid="passkey-add">
          <Icon name="plus" size={16} />
          {passkeyBusy ? "En attente de l'appareil…" : "Ajouter une passkey"}
        </button>
      </div>
    {/if}
  </fieldset>
</form>

<style>
  form {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }
  fieldset:disabled {
    opacity: 0.75;
  }
  .current {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: 0;
    color: var(--text-normal);
    overflow-wrap: anywhere;
  }
  .badge {
    padding: 1px 8px;
    border-radius: var(--radius-md);
    background-color: var(--bg-selected);
    color: var(--text-strong);
    font-size: 0.75rem;
    font-weight: 600;
  }
  .badge.verified {
    background-color: var(--bg-accent-soft);
    color: var(--text-accent);
  }
  .keys {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .key {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
    transition: border-color var(--transition);
  }
  .key:hover {
    border-color: var(--border-strong);
  }
  .key-icon {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 2.25rem;
    height: 2.25rem;
    border-radius: var(--radius-md);
    background-color: var(--bg-selected);
    color: var(--text-strong);
  }
  .key-info {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 1px;
    min-width: 0;
  }
  .key-label {
    margin: 0;
    overflow: hidden;
    color: var(--text-strong);
    font-weight: 600;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    margin: 0;
    color: var(--text-muted);
    font-size: 0.8125rem;
    font-variant-numeric: tabular-nums;
  }
  .key-actions {
    display: flex;
    flex: none;
    gap: 6px;
  }
  @media (max-width: 767px) {
    .key {
      flex-wrap: wrap;
    }
  }
</style>
