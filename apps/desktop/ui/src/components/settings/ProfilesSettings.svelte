<script lang="ts">
  import { formatField } from "../../lib/formatAction";
  import { untrack } from "svelte";
  import { BANNER_MAX_BYTES } from "../../lib/apiAll";
  import { accentColor, avatarSource, displayName, formatBytes, initials } from "../../lib/format";
  import { app } from "../../lib/store";
  import { AVATAR_MAX_BYTES } from "../../lib/lateActions";
  import { changeAvatar, changeBanner, saveProfile } from "../../lib/sharedActions";
  import { clearAvatar } from "../../lib/accountActions";
  import { animatedAvatarUrl } from "../../lib/avatarPick";
  import { animates, motion } from "../../lib/avatarMotion";
  import { pushToast } from "../../lib/toasts";
  import type { CropResult, CropTarget } from "../../lib/crop";
  import GuildProfileSettings from "../GuildProfileSettings.svelte";
  import Icon from "../Icon.svelte";
  import RcordSelect from "../RcordSelect.svelte";

  const IMAGE_TYPES = "image/png,image/jpeg,image/gif,image/webp";
  const NAME_MAX = 32;
  const BIO_MAX = 190;
  const STATUS_MAX = 128;

  let avatarBusy = $state(false);
  let avatarError = $state<string | null>(null);
  let bannerError = $state<string | null>(null);
  let displayDraft = $state(untrack(() => $app.user?.display_name ?? ""));
  let bioDraft = $state(untrack(() => $app.user?.bio ?? ""));
  let statusDraft = $state(untrack(() => $app.user?.custom_status ?? ""));
  let profileBusy = $state(false);
  let profileNotice = $state<string | null>(null);
  let guildId = $state(untrack(() => $app.activeGuildId ?? $app.guilds[0]?.id ?? ""));
  let cropping = $state<{ target: CropTarget; file: File } | null>(null);

  const user = $derived($app.user);
  const name = $derived(displayName(user));
  const stillPicture = $derived(avatarSource(user?.avatar_url));
  const stillBanner = $derived(avatarSource(user?.banner_url));
  const picture = $derived(animates($motion, true) ? (animatedAvatarUrl(stillPicture) ?? stillPicture) : stillPicture);
  const bannerPicture = $derived(animates($motion, true) ? (animatedAvatarUrl(stillBanner) ?? stillBanner) : stillBanner);
  const dirty = $derived(
    displayDraft.trim() !== (user?.display_name ?? "") ||
      bioDraft.trim() !== (user?.bio ?? "") ||
      statusDraft.trim() !== (user?.custom_status ?? ""),
  );

  async function saveGlobal(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (profileBusy || !dirty) {
      return;
    }
    profileBusy = true;
    profileNotice = null;
    const saved = await saveProfile({
      display_name: displayDraft.trim() === "" ? null : displayDraft.trim(),
      bio: bioDraft.trim() === "" ? null : bioDraft.trim(),
      custom_status: statusDraft.trim() === "" ? null : statusDraft.trim(),
    });
    profileBusy = false;
    profileNotice = saved ? "Profil enregistré" : null;
    if (saved) {
      pushToast({ title: "Profil enregistré", body: "Vos amis voient déjà les changements.", tone: "info", action: null }, 2_500);
    }
  }

  function pick(event: Event, target: CropTarget): void {
    const input = event.currentTarget as HTMLInputElement;
    const file = input.files?.[0] ?? null;
    input.value = "";
    if (file === null || avatarBusy) {
      return;
    }
    const limit = target === "avatar" ? AVATAR_MAX_BYTES : BANNER_MAX_BYTES;
    if (file.size > limit) {
      const message = `Image trop volumineuse : ${formatBytes(limit)} au plus.`;
      if (target === "avatar") {
        avatarError = message;
      } else {
        bannerError = message;
      }
      return;
    }
    avatarError = null;
    bannerError = null;
    cropping = { target, file };
  }

  async function applyCrop(target: CropTarget, result: CropResult): Promise<void> {
    cropping = null;
    avatarBusy = true;
    if (target === "avatar") {
      const outcome = await changeAvatar(result.file, result.fields);
      avatarError = outcome.ok ? null : outcome.error;
    } else {
      const outcome = await changeBanner(result.file, result.fields);
      bannerError = outcome.ok ? null : outcome.error;
    }
    avatarBusy = false;
  }

  async function dropAvatar(): Promise<void> {
    if (avatarBusy) {
      return;
    }
    avatarBusy = true;
    avatarError = null;
    const outcome = await clearAvatar();
    avatarBusy = false;
    avatarError = outcome.ok ? null : outcome.error;
  }

  async function dropBanner(): Promise<void> {
    if (avatarBusy) {
      return;
    }
    avatarBusy = true;
    bannerError = null;
    const outcome = await changeBanner(null);
    avatarBusy = false;
    bannerError = outcome.ok ? null : outcome.error;
  }
</script>

<div class="pane" data-testid="settings-panel-profiles">
  <form id="settings-anchor-profile-global" onsubmit={saveGlobal}>
    <fieldset class="ui-section first" disabled={profileBusy}>
      <legend>Profil global</legend>
      <label class="ui-form-label">
        Nom d'affichage
        <input
          class="ui-field"
          type="text"
          maxlength={NAME_MAX}
          placeholder={user?.username ?? ""}
          bind:value={displayDraft}
          data-testid="profile-display-name"
        />
      </label>
      <label class="ui-form-label">
        Statut personnalisé
        <input
          class="ui-field"
          type="text"
          maxlength={STATUS_MAX}
          bind:value={statusDraft}
          data-testid="profile-custom-status"
        />
      </label>
      <label class="ui-form-label">
        À propos de moi ({[...bioDraft].length}/{BIO_MAX})
        <textarea use:formatField={{ bio: true }} class="ui-field" rows="3" maxlength={BIO_MAX} bind:value={bioDraft} data-testid="profile-bio"></textarea>
      </label>
      <div class="ui-actions">
        <button type="submit" class="button-primary" disabled={!dirty} data-testid="profile-save">
          {profileBusy ? "Enregistrement…" : "Enregistrer le profil"}
        </button>
        {#if profileNotice}
          <span class="ui-hint" role="status">{profileNotice}</span>
        {/if}
      </div>
    </fieldset>
  </form>

  <fieldset class="ui-section" id="settings-anchor-avatar" disabled={avatarBusy}>
    <legend>Avatar</legend>
    <div class="avatar-row">
      <span class="avatar" style:background={picture === null && user ? accentColor(user.id) : undefined}>
        {#if picture}
          <img src={picture} alt="Avatar actuel" data-testid="avatar-preview" />
        {:else}
          <span data-testid="avatar-placeholder">{initials(name)}</span>
        {/if}
      </span>
      <div class="avatar-side">
        <div class="ui-actions">
          <label class="button-primary file">
            <Icon name="upload" size={16} />
            {avatarBusy ? "Envoi…" : "Choisir une image"}
            <input type="file" accept={IMAGE_TYPES} data-testid="avatar-input" onchange={(event) => pick(event, "avatar")} />
          </label>
          {#if picture}
            <button type="button" class="button-secondary" data-testid="avatar-remove" onclick={() => void dropAvatar()}>
              Retirer l'avatar
            </button>
          {/if}
        </div>
        <p class="ui-hint">
          PNG, JPEG, GIF (animé) ou WebP, {formatBytes(AVATAR_MAX_BYTES)} au maximum. Vous recadrez l'image avant l'envoi :
          512 × 512 pour une image fixe, 256 × 256 pour une animation.
        </p>
      </div>
    </div>
    {#if avatarError}
      <p class="ui-alert danger" role="alert" data-testid="avatar-error">{avatarError}</p>
    {/if}
  </fieldset>

  <fieldset class="ui-section" id="settings-anchor-banner" disabled={avatarBusy}>
    <legend>Bannière</legend>
    <span
      class="banner-preview"
      style:background-image={bannerPicture === null ? undefined : `url("${bannerPicture}")`}
      data-testid="banner-preview"
    ></span>
    <div class="ui-actions">
      <label class="button-primary file">
        <Icon name="upload" size={16} />
        {avatarBusy ? "Envoi…" : "Choisir une bannière"}
        <input type="file" accept={IMAGE_TYPES} data-testid="banner-upload" onchange={(event) => pick(event, "banner")} />
      </label>
      {#if bannerPicture}
        <button type="button" class="button-secondary" data-testid="banner-remove" onclick={() => void dropBanner()}>
          Retirer la bannière
        </button>
      {/if}
    </div>
    <p class="ui-hint">
      PNG, JPEG, WebP ou GIF animé, {formatBytes(BANNER_MAX_BYTES)} au maximum, recadrée au format 5:2 (960 × 384).
    </p>
    {#if bannerError}
      <p class="ui-alert danger" role="alert">{bannerError}</p>
    {/if}
  </fieldset>

  {#await import("./ProfileDetailsSettings.svelte")}
    <p class="ui-hint" aria-busy="true">Chargement de la personnalisation…</p>
  {:then loaded}
    <loaded.default />
  {:catch}
    <p class="ui-alert danger" role="alert" data-testid="profile-details-offline">
      La personnalisation n'a pas pu être chargée : vérifiez la connexion au serveur, puis réessayez.
    </p>
  {/await}

  {#if cropping !== null}
    {@const job = cropping}
    {#await import("../AvatarCropModal.svelte") then loaded}
      <loaded.default
        file={job.file}
        target={job.target}
        decoration={$app.user?.cosmetics?.avatar_decoration ?? null}
        onconfirm={(result) => void applyCrop(job.target, result)}
        oncancel={() => (cropping = null)}
      />
    {:catch}
      <p class="ui-alert danger" role="alert">
        L'éditeur de recadrage n'a pas pu être chargé : vérifiez la connexion au serveur, puis réessayez.
      </p>
    {/await}
  {/if}

  <fieldset class="ui-section" id="settings-anchor-profile-guild">
    <legend>Profil par serveur</legend>
    {#if $app.guilds.length === 0}
      <p class="ui-hint">Rejoignez un serveur pour y choisir un surnom, un avatar et une biographie propres.</p>
    {:else}
      <label class="ui-form-label">
        Serveur
        <RcordSelect
          testid="profile-guild-select"
          bind:value={guildId}
          options={$app.guilds.map((guild) => ({ value: guild.id as string, label: guild.name }))}
        />
      </label>
      {#key guildId}
        {#if guildId !== ""}
          <GuildProfileSettings {guildId} />
        {/if}
      {/key}
    {/if}
  </fieldset>
</div>

<style>
  .pane {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
  }
  textarea.ui-field {
    resize: vertical;
    font-family: inherit;
  }
  .avatar-row {
    display: flex;
    align-items: center;
    gap: 16px;
  }
  .avatar {
    display: flex;
    flex: none;
    align-items: center;
    justify-content: center;
    width: 80px;
    height: 80px;
    overflow: hidden;
    border-radius: 50%;
    color: var(--rcord-text-on-accent);
    font-size: 1.625rem;
    font-weight: 700;
    box-shadow:
      0 0 0 3px var(--rcord-surface-raised),
      0 0 0 5px var(--rcord-brand);
  }
  .avatar img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }
  .avatar-side {
    display: flex;
    flex-direction: column;
    gap: 8px;
    min-width: 0;
  }
  .file {
    position: relative;
    overflow: hidden;
  }
  .file input {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    padding: 0;
    opacity: 0;
    cursor: pointer;
  }
  .file:focus-within {
    outline: 2px solid var(--rcord-focus-ring);
    outline-offset: 2px;
  }
  fieldset:disabled {
    opacity: 0.7;
  }
  .banner-preview {
    display: block;
    width: 100%;
    max-width: 480px;
    aspect-ratio: 16 / 5;
    border: 1px solid var(--rcord-border-subtle);
    border-radius: var(--rcord-radius-lg);
    background-color: var(--rcord-bg-secondary);
    background-position: center;
    background-size: cover;
  }
</style>
