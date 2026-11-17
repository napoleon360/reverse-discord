<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { onDestroy, onMount } from "svelte";
  import type { GuildArtwork, GuildPatch, Id, InviteInfo } from "../lib/api";
  import { avatarSource, displayName } from "../lib/format";
  import { BAN_MEMBERS, MANAGE_GUILD, VIEW_AUDIT_LOG, grants } from "../lib/permissions";
  import {
    app,
    canModerateGuild,
    changeGuildArtwork,
    closeGuildModeration,
    fetchInvites,
    findUser,
    guildPermissions,
    isGuildOwner,
    leaveGuild,
    makeInvite,
    removeGuild,
    revokeGuildInvite,
    saveGuild,
    transferOwnership,
  } from "../lib/store";
  import AuditLog from "./AuditLog.svelte";
  import GuildBans from "./GuildBans.svelte";
  import GuildProfileSettings from "./GuildProfileSettings.svelte";
  import GuildReports from "./GuildReports.svelte";
  import Icon from "./Icon.svelte";

  type Props = { onclose: () => void };

  type Tab = "general" | "profile" | "emojis" | "bans" | "audit" | "reports";

  type Lifetime = { label: string; seconds: number };

  const IMAGE_TYPES = "image/png,image/jpeg,image/gif,image/webp";
  const NEVER = 0;
  const USES_MAX = 10_000;
  const LIFETIMES: readonly Lifetime[] = [
    { label: "Jamais", seconds: NEVER },
    { label: "30 minutes", seconds: 1_800 },
    { label: "1 heure", seconds: 3_600 },
    { label: "1 jour", seconds: 86_400 },
    { label: "7 jours", seconds: 604_800 },
  ];

  let { onclose }: Props = $props();

  const openedFor = $app.activeGuildId;

  let name = $state("");
  let busy = $state(false);
  let artworkError = $state<string | null>(null);
  let notice = $state<string | null>(null);
  let invites = $state<InviteInfo[]>([]);
  let invitesLoaded = $state(false);
  let maxUses = $state<number | null>(null);
  let lifetime = $state(NEVER);
  let createdCode = $state<string | null>(null);
  let successorId = $state("");
  let confirmingTransfer = $state(false);
  let confirmingLeave = $state(false);
  let deletionName = $state("");
  let tab = $state<Tab>("general");

  const guild = $derived($app.guilds.find((entry) => entry.id === openedFor) ?? null);
  const canManage = $derived(grants(guildPermissions($app), MANAGE_GUILD));
  const tabs = $derived.by((): Array<{ id: Tab; label: string }> => {
    const granted = guildPermissions($app);
    const listed: Array<{ id: Tab; label: string }> = [
      { id: "general", label: "Général" },
      { id: "profile", label: "Mon profil" },
      { id: "emojis", label: "Emojis" },
    ];
    if (grants(granted, BAN_MEMBERS)) {
      listed.push({ id: "bans", label: "Bannissements" });
    }
    if (grants(granted, VIEW_AUDIT_LOG)) {
      listed.push({ id: "audit", label: "Journal d'audit" });
    }
    if (canModerateGuild($app)) {
      listed.push({ id: "reports", label: "Signalements" });
    }
    return listed;
  });
  const shownTab = $derived(tabs.some((entry) => entry.id === tab) ? tab : "general");
  const owner = $derived(isGuildOwner($app));
  const candidates = $derived($app.members.filter((member) => member.id !== $app.user?.id));
  const dirty = $derived(guild !== null && name.trim() !== guild.name);
  const icon = $derived(avatarSource(guild?.icon_url));
  const banner = $derived(avatarSource(guild?.banner_url));

  onMount(() => {
    name = guild?.name ?? "";
    void refreshInvites();
  });

  async function pickArtwork(event: Event, kind: GuildArtwork): Promise<void> {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null || busy || guild === null) {
      return;
    }
    busy = true;
    artworkError = null;
    const outcome = await changeGuildArtwork(guild.id, kind, file);
    busy = false;
    artworkError = outcome.ok ? null : outcome.error;
  }

  async function dropArtwork(kind: GuildArtwork): Promise<void> {
    if (busy || guild === null) {
      return;
    }
    busy = true;
    artworkError = null;
    const outcome = await changeGuildArtwork(guild.id, kind, null);
    busy = false;
    artworkError = outcome.ok ? null : outcome.error;
  }

  $effect(() => {
    if ($app.activeGuildId !== openedFor || $app.mode !== "guild") {
      onclose();
    }
  });

  onDestroy(closeGuildModeration);

  function inviterName(userId: Id): string {
    return displayName(findUser($app, userId), userId);
  }

  function expiry(invite: InviteInfo): string {
    if (invite.expires_at === null) {
      return "n'expire pas";
    }
    return `expire le ${new Date(invite.expires_at * 1000).toLocaleString("fr-FR")}`;
  }

  function usage(invite: InviteInfo): string {
    const limit = invite.max_uses === null ? "illimitées" : String(invite.max_uses);
    return `${invite.uses} utilisation${invite.uses > 1 ? "s" : ""} sur ${limit}`;
  }

  function canRevoke(invite: InviteInfo): boolean {
    return canManage || invite.inviter_id === $app.user?.id;
  }

  async function refreshInvites(): Promise<void> {
    const listed = await fetchInvites();
    if (listed !== null) {
      invites = listed;
      invitesLoaded = true;
    }
  }

  async function saveGeneral(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    const trimmedName = name.trim();
    if (busy || guild === null || trimmedName === "" || !dirty) {
      return;
    }
    const patch: GuildPatch = {};
    if (trimmedName !== guild.name) {
      patch.name = trimmedName;
    }
    busy = true;
    const saved = await saveGuild(patch);
    busy = false;
    notice = saved ? "Serveur enregistré." : null;
  }

  async function createInvite(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy) {
      return;
    }
    const uses = maxUses === null || !Number.isFinite(maxUses) ? null : Math.trunc(maxUses);
    busy = true;
    const code = await makeInvite({
      maxUses: uses !== null && uses >= 1 && uses <= USES_MAX ? uses : undefined,
      ttlSecs: lifetime === NEVER ? undefined : lifetime,
    });
    busy = false;
    createdCode = code;
    if (code !== null) {
      await refreshInvites();
    }
  }

  async function revoke(invite: InviteInfo): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    const revoked = await revokeGuildInvite(invite.code);
    busy = false;
    if (revoked) {
      invites = invites.filter((entry) => entry.code !== invite.code);
      if (createdCode === invite.code) {
        createdCode = null;
      }
    }
  }

  async function transfer(): Promise<void> {
    if (busy || successorId === "") {
      return;
    }
    if (!confirmingTransfer) {
      confirmingTransfer = true;
      return;
    }
    busy = true;
    const transferred = await transferOwnership(successorId);
    busy = false;
    confirmingTransfer = false;
    if (transferred) {
      successorId = "";
      notice = "Propriété transférée.";
    }
  }

  async function leave(): Promise<void> {
    if (busy) {
      return;
    }
    if (!confirmingLeave) {
      confirmingLeave = true;
      return;
    }
    busy = true;
    const left = await leaveGuild();
    busy = false;
    confirmingLeave = false;
    if (left) {
      onclose();
    }
  }

  async function destroy(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (busy || guild === null || deletionName.trim() !== guild.name) {
      return;
    }
    busy = true;
    const removed = await removeGuild();
    busy = false;
    if (removed) {
      onclose();
    }
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === "Escape") {
      onclose();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="ui-overlay">
  <button
    type="button"
    class="ui-backdrop"
    aria-label="Fermer les paramètres du serveur"
    onclick={onclose}
  ></button>
  <div
    class="ui-dialog panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="guild-settings-title"
    data-testid="guild-settings-panel"
    use:focusTrap
  >
    <header class="ui-dialog-head">
      <span class="ui-dialog-mark" aria-hidden="true"><Icon name="settings" size={20} /></span>
      <div class="ui-dialog-titles">
        <h2 class="ui-dialog-title" id="guild-settings-title">Serveur{guild ? ` — ${guild.name}` : ""}</h2>
      </div>
      <button type="button" class="icon-button" title="Fermer" aria-label="Fermer" onclick={onclose}>
        <Icon name="close" size={18} />
      </button>
    </header>

    {#if tabs.length > 1}
      <div class="ui-tabs" role="tablist" aria-label="Sections des paramètres du serveur">
        {#each tabs as entry (entry.id)}
          <button
            class="ui-tab"
            type="button"
            role="tab"
            class:active={shownTab === entry.id}
            aria-selected={shownTab === entry.id}
            data-testid={`guild-tab-${entry.id}`}
            onclick={() => (tab = entry.id)}
          >
            {entry.label}
          </button>
        {/each}
      </div>
    {/if}

    <div class="ui-dialog-body">
      {#if shownTab === "bans"}
        <GuildBans />
      {:else if shownTab === "audit"}
        <AuditLog />
      {:else if shownTab === "reports"}
        <GuildReports />
      {:else if shownTab === "emojis" && guild}
        {#await import("./GuildEmojis.svelte")}
          <p class="ui-hint">Chargement…</p>
        {:then loaded}
          {@const GuildEmojis = loaded.default}
          <GuildEmojis guildId={guild.id} {canManage} />
        {/await}
      {:else if shownTab === "profile" && guild}
        <GuildProfileSettings guildId={guild.id} />
      {:else}
      {#if notice}
        <p class="ui-alert success" role="status">{notice}</p>
      {/if}

      <form onsubmit={saveGeneral}>
        <fieldset class="ui-section" disabled={!canManage || busy}>
          <legend>Général</legend>
          {#if !canManage}
            <p class="ui-hint">
              Lecture seule : la permission « Gérer le serveur » est nécessaire pour modifier le
              serveur.
            </p>
          {/if}
          <label class="ui-form-label">
            Nom du serveur
            <input class="ui-field" type="text" bind:value={name} maxlength="64" required />
          </label>
          <div class="ui-actions">
            <button class="button-primary" type="submit" disabled={!dirty || name.trim() === ""}>Enregistrer</button>
          </div>
        </fieldset>
      </form>

      <fieldset class="ui-section" disabled={!canManage || busy}>
        <legend>Icône et bannière</legend>
        <div class="artwork">
          <div class="artwork-item">
            <span class="artwork-icon">
              {#if icon}
                <img src={icon} alt="Icône actuelle" data-testid="guild-icon-preview" />
              {:else}
                <Icon name="image" size={22} />
              {/if}
            </span>
            <div class="ui-actions">
              <label class="button-primary file">
                <Icon name="upload" size={16} />
                Icône
                <input
                  type="file"
                  accept={IMAGE_TYPES}
                  data-testid="guild-icon-input"
                  onchange={(event) => void pickArtwork(event, "icon")}
                />
              </label>
              {#if icon}
                <button type="button" class="button-quiet" onclick={() => void dropArtwork("icon")}>Retirer</button>
              {/if}
            </div>
          </div>
          <div class="artwork-item">
            <span
              class="artwork-banner"
              style:background-image={banner === null ? undefined : `url("${banner}")`}
              data-testid="guild-banner-preview"
            ></span>
            <div class="ui-actions">
              <label class="button-primary file">
                <Icon name="upload" size={16} />
                Bannière
                <input
                  type="file"
                  accept={IMAGE_TYPES}
                  data-testid="guild-banner-input"
                  onchange={(event) => void pickArtwork(event, "banner")}
                />
              </label>
              {#if banner}
                <button type="button" class="button-quiet" onclick={() => void dropArtwork("banner")}>Retirer</button>
              {/if}
            </div>
          </div>
        </div>
        <p class="ui-hint">
          PNG, JPEG, WebP ou GIF animé. Icône recadrée au carré (256 × 256, 8 Mio), bannière de
          960 × 540 au plus (10 Mio).
        </p>
        {#if artworkError}
          <p class="ui-alert danger" role="alert">{artworkError}</p>
        {/if}
      </fieldset>

      <fieldset class="ui-section">
        <legend>Invitations</legend>
        <form class="inline" onsubmit={createInvite}>
          <label class="ui-form-label">
            Utilisations maximales
            <input
              class="ui-field"
              type="number"
              bind:value={maxUses}
              min="1"
              max={USES_MAX}
              placeholder="Illimitées"
            />
          </label>
          <label class="ui-form-label">
            Expiration
            <select class="ui-field" bind:value={lifetime}>
              {#each LIFETIMES as option (option.seconds)}
                <option value={option.seconds}>{option.label}</option>
              {/each}
            </select>
          </label>
          <button class="button-primary" type="submit" disabled={busy}>Créer une invitation</button>
        </form>
        {#if createdCode}
          <p class="ui-alert success code" role="status"><Icon name="link" size={16} /><span>Nouveau code : <code>{createdCode}</code></span></p>
        {/if}
        <ul class="invites">
          {#each invites as invite (invite.code)}
            <li>
              <span class="invite-text">
                <code>{invite.code}</code>
                <small>
                  par {inviterName(invite.inviter_id)} · {usage(invite)} · {expiry(invite)}
                </small>
              </span>
              {#if canRevoke(invite)}
                <button
                  type="button"
                  class="button-danger"
                  disabled={busy}
                  aria-label={`Révoquer l'invitation ${invite.code}`}
                  onclick={() => void revoke(invite)}
                >
                  Révoquer
                </button>
              {/if}
            </li>
          {:else}
            <li class="ui-empty">
              {invitesLoaded ? "Aucune invitation active." : "Chargement des invitations…"}
            </li>
          {/each}
        </ul>
        {#if !canManage}
          <p class="ui-hint">Seules vos propres invitations sont listées.</p>
        {/if}
      </fieldset>

      {#if owner}
        <fieldset class="ui-section" disabled={busy}>
          <legend>Propriété</legend>
          <label class="ui-form-label">
            Nouveau propriétaire
            <select class="ui-field" bind:value={successorId} onchange={() => (confirmingTransfer = false)}>
              <option value="">Choisir un membre</option>
              {#each candidates as member (member.id)}
                <option value={member.id}>{displayName(member)} (@{member.username})</option>
              {/each}
            </select>
          </label>
          {#if confirmingTransfer}
            <p class="ui-alert warning" role="alert">
              Vous perdrez tous vos droits de propriétaire sur ce serveur.
            </p>
          {/if}
          <div class="ui-actions">
            <button
              type="button"
              class="button-danger"
              disabled={successorId === ""}
              onclick={() => void transfer()}
            >
              {confirmingTransfer ? "Confirmer le transfert" : "Transférer la propriété"}
            </button>
          </div>
        </fieldset>

        <form onsubmit={destroy}>
          <fieldset class="ui-section" disabled={busy}>
            <legend>Supprimer le serveur</legend>
            <p class="ui-alert warning">
              Les salons, les messages, les rôles et les invitations seront supprimés
              définitivement.
            </p>
            <label class="ui-form-label">
              Saisissez le nom du serveur pour confirmer
              <input class="ui-field" type="text" bind:value={deletionName} maxlength="64" autocomplete="off" />
            </label>
            <div class="ui-actions">
              <button
                type="submit"
                class="button-danger"
                disabled={guild === null || deletionName.trim() !== guild.name}
              >
                Supprimer définitivement
              </button>
            </div>
          </fieldset>
        </form>
      {:else}
        <fieldset class="ui-section" disabled={busy}>
          <legend>Quitter le serveur</legend>
          <p class="ui-hint">
            Vos rôles sur ce serveur seront retirés. Il faudra une invitation pour revenir.
          </p>
          <div class="ui-actions">
            <button type="button" class="button-danger" onclick={() => void leave()}>
              {confirmingLeave ? "Confirmer le départ" : "Quitter le serveur"}
            </button>
          </div>
        </fieldset>
      {/if}
      {/if}
    </div>
  </div>
</div>

<style>
  .panel {
    width: min(680px, 100%);
  }
  .artwork {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }
  .artwork-item {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }
  .artwork-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 72px;
    height: 72px;
    overflow: hidden;
    border-radius: var(--radius-xl);
    background-color: var(--bg-secondary);
    color: var(--text-faint);
  }
  .artwork-icon img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .artwork-banner {
    width: 240px;
    height: 72px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--bg-secondary);
    background-position: center;
    background-size: cover;
  }
  .file {
    position: relative;
    overflow: hidden;
  }
  .file input {
    position: absolute;
    inset: 0;
    opacity: 0;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--focus-ring);
    outline-offset: 2px;
  }
  form.inline {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px;
  }
  .invites {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .invite-text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  code {
    word-break: break-all;
  }
  small {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .invites li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border-subtle);
    border-radius: var(--radius-lg);
    background-color: var(--surface-inset);
  }
  .invites code,
  .code code {
    color: var(--text-strong);
    font-family: var(--font-mono);
    font-size: 0.875rem;
    font-weight: 700;
  }
  form.inline > label {
    flex: 1 1 160px;
  }
</style>
