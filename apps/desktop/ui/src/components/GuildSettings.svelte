<script lang="ts">
  import { onDestroy, onMount, untrack } from "svelte";
  import type { GuildArtwork, GuildPatch, Id, InviteInfo } from "../lib/apiAll";
  import { avatarPicture, displayName } from "../lib/format";
  import { motion } from "../lib/avatarMotion";
  import type { IconName } from "../lib/icons";
  import { BAN_MEMBERS, KICK_MEMBERS, MANAGE_GUILD, MANAGE_WEBHOOKS, VIEW_AUDIT_LOG, grants, grantsAny } from "../lib/permissions";
  import { dropSettingsDrafts } from "../lib/settingsDrafts";
  import { guildGroups } from "../lib/settingsTree";
  import type { GuildNavGroup, GuildSection } from "../lib/settingsTree";
  import { app, findUser, guildPermissions, isGuildOwner, leaveGuild } from "../lib/store";
  import { canModerateGuild, changeGuildArtwork, closeGuildModeration, fetchInvites, makeInvite, removeGuild, revokeGuildInvite, saveGuild, transferOwnership } from "../lib/guildActions";
  import AuditLog from "./AuditLog.svelte";
  import GuildBans from "./GuildBans.svelte";
  import GuildProfileSettings from "./GuildProfileSettings.svelte";
  import GuildReports from "./GuildReports.svelte";
  import Icon from "./Icon.svelte";
  import SettingsShell from "./SettingsShell.svelte";
  import RcordSelect from "./RcordSelect.svelte";

  type Section = GuildSection;

  type Props = { onclose: () => void; initialSection?: Section };

  type Lifetime = { label: string; seconds: number };

  type NavEntry = { id: Section; label: string; icon: IconName; danger?: boolean };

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

  const loadRoles = () => import("./RoleManager.svelte");
  const loadEmojis = () => import("./GuildEmojis.svelte");
  const loadStickers = () => import("./GuildStickers.svelte");
  const loadSounds = () => import("./Soundboard.svelte");
  const loadSafety = () => import("./guild/GuildSafety.svelte");
  const loadMembers = () => import("./guild/GuildMembers.svelte");
  const loadIntegrations = () => import("./guild/GuildIntegrations.svelte");
  const loadAutomations = () => import("./guild/GuildAutomations.svelte");
  const loadExport = () => import("./guild/GuildExport.svelte");
  const loadActivities = () => import("./guild/GuildActivities.svelte");
  const loadScreening = () => import("./guild/GuildScreening.svelte");
  const loadOnboarding = () => import("./guild/GuildOnboarding.svelte");
  const loadAccess = () => import("./guild/GuildAccess.svelte");
  const loadApplications = () => import("./guild/GuildApplications.svelte");
  const loadGuide = () => import("./guild/GuildGuideEditor.svelte");
  const loadBoosts = () => import("./guild/GuildBoosts.svelte");
  const loadPublicWeb = () => import("./guild/GuildPublicWeb.svelte");
  const loadInsights = () => import("./guild/GuildInsights.svelte");

  let { onclose, initialSection = "overview" }: Props = $props();

  const openedFor = $app.activeGuildId;

  let name = $state("");
  let busy = $state(false);
  let exporting = $state(false);
  let exportNotice = $state<string | null>(null);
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
  let section = $state<Section>(untrack(() => initialSection));

  const guild = $derived($app.guilds.find((entry) => entry.id === openedFor) ?? null);
  const canManage = $derived(grants(guildPermissions($app), MANAGE_GUILD));
  const AI_READS = "Vérification : une IA lit-elle des messages de ce serveur ?";

  $effect(() => {
    if ($app.rolePreview !== null) {
      onclose();
    }
  });

  async function exportStructure(): Promise<void> {
    if (guild === null) {
      return;
    }
    exporting = true;
    exportNotice = null;
    try {
      const tools = await import("../lib/serverTools");
      exportNotice = `Modèle enregistré : ${await tools.downloadTemplate(guild.id, guild.name)}`;
    } catch (error) {
      exportNotice = error instanceof Error ? error.message : "L'export du modèle a échoué.";
    } finally {
      exporting = false;
    }
  }
  const owner = $derived(isGuildOwner($app));
  const groups = $derived.by((): GuildNavGroup[] => {
    const granted = guildPermissions($app);
    return guildGroups(guild?.name ?? "", {
      manage: grants(granted, MANAGE_GUILD),
      ban: grants(granted, BAN_MEMBERS),
      kick: grants(granted, KICK_MEMBERS),
      audit: grants(granted, VIEW_AUDIT_LOG),
      moderate: canModerateGuild($app),
      webhooks: grantsAny(granted, MANAGE_WEBHOOKS | MANAGE_GUILD),
      follows: grants(granted, MANAGE_WEBHOOKS),
    });
  });
  const closing = $derived<NavEntry>(
    owner
      ? { id: "delete", label: "Supprimer le serveur", icon: "trash", danger: true }
      : { id: "delete", label: "Quitter le serveur", icon: "logout", danger: true },
  );
  const entries = $derived([...groups.flatMap((group) => group.entries), closing]);
  const shown = $derived(entries.some((entry) => entry.id === section) ? section : "overview");
  const title = $derived(entries.find((entry) => entry.id === shown)?.label ?? "Vue d'ensemble");
  const candidates = $derived($app.members.filter((member) => member.id !== $app.user?.id));
  const dirty = $derived(guild !== null && name.trim() !== guild.name);
  const icon = $derived(avatarPicture(guild?.icon_url, { motion: $motion, always: true }));
  const banner = $derived(avatarPicture(guild?.banner_url, { motion: $motion, always: true }));

  onMount(() => {
    dropSettingsDrafts();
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

  onDestroy(() => {
    closeGuildModeration();
    dropSettingsDrafts();
  });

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
</script>

{#snippet navItem(entry: NavEntry)}
  <button
    type="button"
    class="settings-item"
    class:active={shown === entry.id}
    class:danger={entry.danger === true}
    aria-current={shown === entry.id ? "page" : undefined}
    data-testid={`guild-tab-${entry.id}`}
    onclick={() => (section = entry.id)}
  >
    <Icon name={entry.icon} size={16} />
    <span>{entry.label}</span>
  </button>
{/snippet}

<SettingsShell
  {title}
  label={`Paramètres du serveur${guild ? ` ${guild.name}` : ""}`}
  testid="guild-settings-panel"
  section={shown}
  wide={shown === "roles"}
  landing={initialSection === "overview"}
  {onclose}
>
  {#snippet sidebar()}
    {#each groups as group, index (group.title)}
      {#if index > 0}
        <hr class="settings-separator" />
      {/if}
      <p class="settings-group">{group.title}</p>
      {#each group.entries as entry (entry.id)}
        {@render navItem(entry)}
      {/each}
    {/each}
    <hr class="settings-separator" />
    {@render navItem(closing)}
  {/snippet}

  {#if shown === "roles"}
    {#await loadRoles()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      {@const RoleManager = loaded.default}
      <RoleManager embedded />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "emojis" && guild}
    {#await loadEmojis()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      {@const GuildEmojis = loaded.default}
      <GuildEmojis guildId={guild.id} {canManage} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "stickers" && guild}
    {#await loadStickers()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      {@const GuildStickers = loaded.default}
      <GuildStickers guildId={guild.id} {canManage} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "soundboard" && guild}
    {#await loadSounds()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      {@const Soundboard = loaded.default}
      <Soundboard guildId={guild.id} manage />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "identity" && guild}
    {#await import("./guild/GuildIdentity.svelte")}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} {canManage} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "invites"}
    <fieldset class="ui-section first" data-testid="guild-invites">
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
          <RcordSelect
            testid="guild-invite-lifetime"
            bind:value={lifetime}
            options={LIFETIMES.map((option) => ({ value: option.seconds, label: option.label }))}
          />
        </label>
        <button class="button-primary" type="submit" disabled={busy}>Créer une invitation</button>
      </form>
      {#if createdCode}
        <p class="ui-alert success code" role="status">
          <Icon name="link" size={16} /><span>Nouveau code : <code data-rcord-sensitive="invite">{createdCode}</code></span>
        </p>
      {/if}
      <ul class="invites">
        {#each invites as invite (invite.code)}
          <li>
            <span class="invite-text">
              <code data-rcord-sensitive="invite">{invite.code}</code>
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
  {:else if shown === "safety" && guild}
    {#await loadSafety()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} onsection={(next: Section) => (section = next)} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "members" && guild}
    {#await loadMembers()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "rules" && guild}
    {#await loadScreening()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "onboarding" && guild}
    {#await loadOnboarding()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "access" && guild}
    {#await loadAccess()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} onsection={(next: Section) => (section = next)} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "applications" && guild}
    {#await loadApplications()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "guide" && guild}
    {#await loadGuide()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "boosts" && guild}
    {#await loadBoosts()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "public-web" && guild}
    {#await loadPublicWeb()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "insights" && guild}
    {#await loadInsights()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "integrations" && guild}
    {#await loadIntegrations()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "automations" && guild}
    {#await loadAutomations()}
      <p class="ui-hint">Chargement des automatisations…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "activities" && guild}
    {#await loadActivities()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "export" && guild}
    {#await loadExport()}
      <p class="ui-hint">Chargement…</p>
    {:then loaded}
      <loaded.default guildId={guild.id} />
    {:catch}
      <p class="ui-alert danger" role="alert">Cette section n'a pas pu être chargée.</p>
    {/await}
  {:else if shown === "bans"}
    <GuildBans />
  {:else if shown === "audit"}
    <AuditLog />
  {:else if shown === "reports"}
    <GuildReports />
  {:else if shown === "profile" && guild}
    <GuildProfileSettings guildId={guild.id} />
  {:else if shown === "delete"}
    {#if owner}
      <form onsubmit={destroy}>
        <fieldset class="ui-section first" disabled={busy} data-testid="guild-delete">
          <legend>Supprimer le serveur</legend>
          <p class="ui-alert warning">
            Les salons, les messages, les rôles et les invitations seront supprimés définitivement.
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
      <fieldset class="ui-section first" disabled={busy} data-testid="guild-leave">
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
  {:else}
    {#if notice}
      <p class="ui-alert success" role="status">{notice}</p>
    {/if}

    <form onsubmit={saveGeneral}>
      <fieldset class="ui-section first" disabled={!canManage || busy} data-testid="guild-overview">
        <legend>Général</legend>
        {#if !canManage}
          <p class="ui-hint">
            Lecture seule : la permission « Gérer le serveur » est nécessaire pour modifier le serveur.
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

    {#if openedFor !== null}
      {#await import("./guild/InsightsNotice.svelte") then loaded}
        <loaded.default guildId={openedFor} />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Impossible de savoir hors ligne si ce serveur compte son activité : reconnectez-vous puis réessayez.</p>
      {/await}
      {#await import("./guild/AiNotice.svelte")}
        <p class="ui-hint" role="status">{AI_READS}</p>
      {:then loaded}
        <loaded.default guildId={openedFor} waiting={AI_READS} />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Impossible de savoir hors ligne si une IA lit des messages de ce serveur : reconnectez-vous puis réessayez.</p>
      {/await}
    {/if}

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

    {#if canManage && guild !== null}
      {#await import("./GuildSummaries.svelte") then loaded}
        <loaded.default guildId={guild.id} />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Réglage des résumés indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    {/if}

    {#if canManage && guild !== null}
      <fieldset class="ui-section" data-testid="guild-template-export">
        <legend>Modèle du serveur</legend>
        <p class="ui-hint">
          Exporte la structure du serveur (nom, description, catégories, salons, rôles et permissions, règles AutoMod
          et automatisations) dans un fichier JSON réutilisable. Les messages, les membres, les bannissements, les
          webhooks et les clés n'y figurent jamais.
        </p>
        <div class="ui-actions">
          <button
            type="button"
            class="button-primary"
            disabled={exporting}
            data-testid="guild-template-download"
            onclick={() => void exportStructure()}
          >
            <Icon name="download" size={16} />
            Exporter le modèle JSON
          </button>
        </div>
        {#if exportNotice !== null}
          <p class="ui-hint" role="status" data-testid="guild-template-notice">{exportNotice}</p>
        {/if}
      </fieldset>
    {/if}

    {#if canManage && openedFor !== null}
      {#await import("./guild/GuildDiscovery.svelte") then loaded}
        <loaded.default guildId={openedFor} disabled={busy} />
      {:catch}
        <p class="ui-hint lazy-offline" role="status" data-testid="lazy-offline">Réglages de Découvrir indisponible hors ligne : reconnectez-vous puis réessayez.</p>
      {/await}
    {/if}

    {#if owner}
      <fieldset class="ui-section" disabled={busy}>
        <legend>Propriété</legend>
        <label class="ui-form-label">
          Nouveau propriétaire
          <RcordSelect
            testid="guild-transfer-successor"
            bind:value={successorId}
            options={[
              { value: "", label: "Choisir un membre" },
              ...candidates.map((member) => ({
                value: member.id as string,
                label: `${displayName(member)} (@${member.username})`,
              })),
            ]}
            onchange={() => (confirmingTransfer = false)}
          />
        </label>
        {#if confirmingTransfer}
          <p class="ui-alert warning" role="alert">
            Vous perdrez tous vos droits de propriétaire sur ce serveur.
          </p>
        {/if}
        <div class="ui-actions">
          <button type="button" class="button-danger" disabled={successorId === ""} onclick={() => void transfer()}>
            {confirmingTransfer ? "Confirmer le transfert" : "Transférer la propriété"}
          </button>
        </div>
      </fieldset>
    {/if}
  {/if}
</SettingsShell>

<style>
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
  .file:has(input:disabled) {
    opacity: 0.5;
    cursor: not-allowed;
  }
  .file:has(input:disabled) input {
    cursor: not-allowed;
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
