<script lang="ts">
  import { focusTrap } from "../lib/a11y";
  import { onDestroy, onMount } from "svelte";
  import type { GuildPatch, Id, InviteInfo } from "../lib/api";
  import { displayName } from "../lib/format";
  import { BAN_MEMBERS, MANAGE_GUILD, VIEW_AUDIT_LOG, grants } from "../lib/permissions";
  import {
    app,
    canModerateGuild,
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
  import GuildReports from "./GuildReports.svelte";

  type Props = { onclose: () => void };

  type Tab = "general" | "bans" | "audit" | "reports";

  type Lifetime = { label: string; seconds: number };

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
  let iconUrl = $state("");
  let busy = $state(false);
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
    const listed: Array<{ id: Tab; label: string }> = [{ id: "general", label: "Général" }];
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
  const dirty = $derived(
    guild !== null && (name.trim() !== guild.name || iconUrl.trim() !== (guild.icon_url ?? "")),
  );

  onMount(() => {
    name = guild?.name ?? "";
    iconUrl = guild?.icon_url ?? "";
    void refreshInvites();
  });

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
    const trimmedIcon = iconUrl.trim();
    if (trimmedIcon !== (guild.icon_url ?? "")) {
      patch.icon_url = trimmedIcon === "" ? null : trimmedIcon;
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

<div class="overlay">
  <button
    type="button"
    class="backdrop"
    aria-label="Fermer les paramètres du serveur"
    onclick={onclose}
  ></button>
  <div
    class="panel"
    role="dialog"
    aria-modal="true"
    aria-labelledby="guild-settings-title"
    data-testid="guild-settings-panel"
    use:focusTrap
  >
    <header>
      <h2 id="guild-settings-title">Serveur{guild ? ` — ${guild.name}` : ""}</h2>
      <button type="button" class="ghost" onclick={onclose}>Fermer</button>
    </header>

    {#if tabs.length > 1}
      <div class="tabs" role="tablist" aria-label="Sections des paramètres du serveur">
        {#each tabs as entry (entry.id)}
          <button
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

    <div class="body">
      {#if shownTab === "bans"}
        <GuildBans />
      {:else if shownTab === "audit"}
        <AuditLog />
      {:else if shownTab === "reports"}
        <GuildReports />
      {:else}
      {#if notice}
        <p class="saved" role="status">{notice}</p>
      {/if}

      <form onsubmit={saveGeneral}>
        <fieldset disabled={!canManage || busy}>
          <legend>Général</legend>
          {#if !canManage}
            <p class="hint">
              Lecture seule : la permission « Gérer le serveur » est nécessaire pour modifier le
              serveur.
            </p>
          {/if}
          <label>
            Nom du serveur
            <input type="text" bind:value={name} maxlength="64" required />
          </label>
          <label>
            Adresse de l'icône
            <input
              type="url"
              bind:value={iconUrl}
              maxlength="512"
              placeholder="https://exemple.org/icone.png"
            />
          </label>
          <div class="actions">
            <button type="submit" disabled={!dirty || name.trim() === ""}>Enregistrer</button>
          </div>
        </fieldset>
      </form>

      <fieldset>
        <legend>Invitations</legend>
        <form class="inline" onsubmit={createInvite}>
          <label>
            Utilisations maximales
            <input
              type="number"
              bind:value={maxUses}
              min="1"
              max={USES_MAX}
              placeholder="Illimitées"
            />
          </label>
          <label>
            Expiration
            <select bind:value={lifetime}>
              {#each LIFETIMES as option (option.seconds)}
                <option value={option.seconds}>{option.label}</option>
              {/each}
            </select>
          </label>
          <button type="submit" disabled={busy}>Créer une invitation</button>
        </form>
        {#if createdCode}
          <p class="code" role="status">Nouveau code : <code>{createdCode}</code></p>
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
                  class="danger"
                  disabled={busy}
                  aria-label={`Révoquer l'invitation ${invite.code}`}
                  onclick={() => void revoke(invite)}
                >
                  Révoquer
                </button>
              {/if}
            </li>
          {:else}
            <li class="empty">
              {invitesLoaded ? "Aucune invitation active." : "Chargement des invitations…"}
            </li>
          {/each}
        </ul>
        {#if !canManage}
          <p class="hint">Seules vos propres invitations sont listées.</p>
        {/if}
      </fieldset>

      {#if owner}
        <fieldset disabled={busy}>
          <legend>Propriété</legend>
          <label>
            Nouveau propriétaire
            <select bind:value={successorId} onchange={() => (confirmingTransfer = false)}>
              <option value="">Choisir un membre</option>
              {#each candidates as member (member.id)}
                <option value={member.id}>{displayName(member)} (@{member.username})</option>
              {/each}
            </select>
          </label>
          {#if confirmingTransfer}
            <p class="warning" role="alert">
              Vous perdrez tous vos droits de propriétaire sur ce serveur.
            </p>
          {/if}
          <div class="actions">
            <button
              type="button"
              class="danger"
              disabled={successorId === ""}
              onclick={() => void transfer()}
            >
              {confirmingTransfer ? "Confirmer le transfert" : "Transférer la propriété"}
            </button>
          </div>
        </fieldset>

        <form onsubmit={destroy}>
          <fieldset disabled={busy}>
            <legend>Supprimer le serveur</legend>
            <p class="warning">
              Les salons, les messages, les rôles et les invitations seront supprimés
              définitivement.
            </p>
            <label>
              Saisissez le nom du serveur pour confirmer
              <input type="text" bind:value={deletionName} maxlength="64" autocomplete="off" />
            </label>
            <div class="actions">
              <button
                type="submit"
                class="danger"
                disabled={guild === null || deletionName.trim() !== guild.name}
              >
                Supprimer définitivement
              </button>
            </div>
          </fieldset>
        </form>
      {:else}
        <fieldset disabled={busy}>
          <legend>Quitter le serveur</legend>
          <p class="hint">
            Vos rôles sur ce serveur seront retirés. Il faudra une invitation pour revenir.
          </p>
          <div class="actions">
            <button type="button" class="danger" onclick={() => void leave()}>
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
  .overlay {
    position: fixed;
    inset: 0;
    z-index: 30;
    display: flex;
    align-items: center;
    justify-content: center;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: var(--overlay);
    cursor: default;
  }
  .panel {
    position: relative;
    display: flex;
    flex-direction: column;
    width: min(620px, calc(100vw - 32px));
    max-height: calc(100vh - 48px);
    border-radius: 10px;
    background: var(--bg-primary);
    box-shadow: 0 16px 48px var(--shadow-high);
  }
  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    padding: 14px 18px;
    border-bottom: 1px solid var(--border-subtle);
  }
  h2 {
    margin: 0;
    overflow: hidden;
    font-size: 1.0625rem;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .body {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    overflow-y: auto;
  }
  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 8px 16px 0;
    border-bottom: 1px solid var(--border-subtle);
  }
  .tabs button {
    padding: 8px 12px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--text-muted);
    font-size: 0.8125rem;
    cursor: pointer;
  }
  .tabs button.active {
    border-bottom-color: var(--accent);
    color: var(--text-strong);
  }
  fieldset {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin: 0;
    padding: 12px;
    border: 1px solid var(--border-subtle);
    border-radius: 8px;
  }
  legend {
    padding: 0 6px;
    color: var(--text-muted);
    font-size: 0.75rem;
    text-transform: uppercase;
  }
  label {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 4px;
    color: var(--text-muted);
    font-size: 0.75rem;
  }
  input,
  select {
    padding: 8px;
    border: 0;
    border-radius: 6px;
    background: var(--bg-tertiary);
    color: var(--text-strong);
  }
  form.inline {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 8px;
  }
  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
  button[type="submit"],
  .actions button,
  .invites button,
  .ghost {
    padding: 8px 14px;
    border: 0;
    border-radius: 6px;
    background: var(--accent);
    color: var(--text-on-accent);
    cursor: pointer;
  }
  .ghost {
    flex: none;
    background: var(--button-secondary-bg);
  }
  button.danger {
    background: var(--danger);
  }
  button:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .invites {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .invites li {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    padding: 8px;
    border-radius: 6px;
    background: var(--bg-secondary);
  }
  .invites li.empty {
    background: transparent;
    color: var(--text-faint);
    font-size: 0.8125rem;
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
  small,
  .hint {
    margin: 0;
    color: var(--text-faint);
    font-size: 0.75rem;
  }
  .code {
    margin: 0;
    font-size: 0.8125rem;
  }
  .warning {
    margin: 0;
    color: var(--text-warning);
    font-size: 0.8125rem;
  }
  .saved {
    margin: 0;
    color: var(--text-success);
    font-size: 0.8125rem;
  }
</style>
